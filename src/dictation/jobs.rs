//! Dictation admission and transcription sources. Local-only callers never enter here.
use crate::dictation::backend::{DictationBackend, FailedAction, FailureReason};
use crate::dictation::voice_buddy::{self as remote, Pending, RetryClip};
use crate::parakeet::*;
use crate::transcription::engine::{PendingTranscript, Source, Transcribed};

struct Submission {
    samples: Vec<f32>,
    audio_ms: u64,
    target: TranscriptionTarget,
    context: ContextSnapshot,
    print: Option<crate::control::PrintReply>,
    backend: DictationBackend,
    stream: Option<crate::transcription::engine::LiveStream>,
    remote_stream: Option<remote::Capture>,
    heard: Option<String>,
    fallback_heard: String,
    /// A new capture's submission takes the app it started in (Labs › Return
    /// to app); recovery work never does.
    from_capture: bool,
    enhanced: bool,
    stop_phrase: Option<String>,
    released_at: Option<Instant>,
    pause_chunks: Option<crate::transcription::engine::PauseChunks>,
}

pub(super) enum Transcript {
    Local {
        pending: PendingTranscript,
        unconfigured: bool,
    },
    Remote {
        pending: Option<Pending>,
        clip: RetryClip,
    },
    /// GPT hears the whole clip; its live line travels with the job.
    Gpt {
        clip: RetryClip,
        publisher: crate::dictation::live_text::Publisher,
        buddy: bool,
    },
    Heard(String),
    Unavailable(RetryClip),
}

impl Transcript {
    pub(super) fn wait(self, control: &JobControl) -> Result<Transcribed, String> {
        match self {
            Self::Local {
                pending,
                unconfigured,
            } => pending.wait().map_err(|error| {
                if unconfigured {
                    return remote::failure_message(
                        DictationBackend::Local,
                        FailureReason::NotSetUp,
                    )
                    .into();
                }
                error
            }),
            Self::Unavailable(clip) => {
                Err(failed_clip(clip, FailureReason::NotSetUp, String::new()))
            }
            Self::Heard(text) => Ok(Transcribed {
                model: None,
                language: None,
                text,
                source: crate::transcription::engine::Source::VoiceBuddy,
                finish_ms: 0,
            }),
            Self::Remote { pending, mut clip } => {
                let Some(pending) = pending else {
                    return Err(failed_clip(clip, FailureReason::NotSetUp, String::new()));
                };
                let cancel = pending.canceller();
                control.set_remote(cancel.clone());
                let result = pending.wait(&clip.samples, &cancel, || control.is_cancelled());
                control
                    .remote
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take();
                if control.is_cancelled() {
                    return Err("dictation was cancelled".into());
                }
                result.map_err(|failed| {
                    clip.gpt_tried = failed.gpt_tried;
                    let reason = remote::failure_reason(&failed.failed.failure);
                    failed_clip(clip, reason, failed.failed.heard)
                })
            }
            Self::Gpt {
                clip,
                publisher,
                buddy,
            } => {
                let started = Instant::now();
                let result = crate::dictation::gpt::transcribe(
                    &clip.samples,
                    buddy,
                    || control.is_cancelled(),
                    |text| show_polishing(&publisher, text, clip.enhanced),
                );
                drop(publisher);
                if control.is_cancelled() {
                    return Err("dictation was cancelled".into());
                }
                result
                    .map(finish_gpt)
                    .map(|(source, text)| Transcribed {
                        model: None,
                        language: None,
                        text,
                        source,
                        finish_ms: started.elapsed().as_millis() as u64,
                    })
                    .map_err(|failed| failed_clip(clip, failed.reason, failed.heard))
            }
        }
    }
}

fn finish_gpt(answer: crate::dictation::gpt::buddy::Answer) -> (Source, String) {
    use crate::dictation::gpt::buddy::Answer;
    match answer {
        Answer::Dictation(text) => return (Source::Gpt, text),
        Answer::Edit(text) => return (Source::BuddyEdit, text),
        Answer::Review(change) => crate::rune_ui::buddy_rule::show(change),
        Answer::Notice(message) => crate::rune_ui::live_text::show_notice(
            crate::desktop::i18n::tr(message).to_owned(),
            std::time::Duration::from_secs(5),
        ),
    }
    (Source::Gpt, String::new())
}

fn failed_clip(mut clip: RetryClip, reason: FailureReason, heard: String) -> String {
    let heard = if heard.is_empty() || (clip.enhanced && !clip.fallback_heard.is_empty()) {
        std::mem::take(&mut clip.fallback_heard)
    } else {
        heard
    };
    clip.fallback_heard = String::new();
    let message = remote::failure_message(clip.backend, reason);
    if clip.target.inserts() {
        remote::hold(clip, reason, heard);
    }
    message.into()
}

/// GPT's words as they stream, on the line the job carries.
fn show_polishing(publisher: &crate::dictation::live_text::Publisher, text: &str, enhanced: bool) {
    use crate::dictation::live_text::{Line, Phase};
    publisher.show_line(Line {
        partial: crate::transcription::engine::Partial {
            stable: text.to_owned(),
            tentative: String::new(),
        },
        phase: if enhanced {
            Phase::Enhanced
        } else {
            Phase::Polishing
        },
    });
}

/// A cloud the person chose can't run, and dictation fell back to local.
fn cloud_unavailable() -> bool {
    remote::chosen_backend() != DictationBackend::Local
        && remote::current_backend() == DictationBackend::Local
}

fn needs_setup(engine: Option<&TranscriptionEngine>) -> bool {
    if !cloud_unavailable() {
        return false;
    }
    let selection = crate::app_settings::transcription_selection().1;
    if engine.is_some_and(|engine| engine.holds(&selection)) {
        return false;
    }
    !crate::transcription::models::validate(&selection)
        .is_ok_and(|model| crate::transcription::models::is_installed(&model, &selection.language))
}

impl JobControl {
    fn set_remote(&self, cancel: voice_buddy::Canceller) {
        let mut token = self.remote.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_cancelled() {
            cancel.cancel();
        }
        *token = Some(cancel);
    }
    pub(super) fn cancel_remote(&self) {
        if !self.remote_job {
            return;
        }
        self.cancelled.store(true, Ordering::Release);
        if let Some(cancel) = &*self.remote.lock().unwrap_or_else(|e| e.into_inner()) {
            cancel.cancel();
        }
    }
}

impl DictationWorker {
    pub(super) fn submit(
        &self,
        mut clip: DictationClip,
        target: TranscriptionTarget,
        context: ContextSnapshot,
        print: Option<crate::control::PrintReply>,
        stop_phrase: Option<String>,
        released_at: Option<Instant>,
    ) -> Result<DictationJobId, &'static str> {
        let enhanced = clip.enhanced;
        let captured_backend = clip.capture_backend();
        let stream = clip.take_stream();
        let pause_chunks = clip.take_pause_chunks();
        let remote_stream = clip.take_voice_buddy();
        // The live session only supplied captions. Keep its publisher and
        // send the complete, boundary-correct clip to GPT exactly once.
        let backend = if enhanced {
            DictationBackend::Gpt
        } else if let Some(backend) = captured_backend {
            backend
        } else if remote_stream.is_some() {
            DictationBackend::VoiceBuddy
        } else if stream.is_some() {
            DictationBackend::Local
        } else {
            remote::current_backend()
        };
        let _capture = clip.take_capture_marker();
        let audio_ms = clip.duration_ms();
        let samples = clip.into_transcription_samples();
        self.submit_samples(Submission {
            samples,
            audio_ms,
            target,
            context,
            print,
            backend,
            stream,
            remote_stream,
            heard: None,
            fallback_heard: String::new(),
            from_capture: true,
            enhanced,
            stop_phrase,
            released_at,
            pause_chunks,
        })
    }

    fn submit_samples(&self, work: Submission) -> Result<DictationJobId, &'static str> {
        let Submission {
            samples,
            audio_ms,
            target,
            context,
            print,
            backend,
            stream,
            remote_stream,
            heard,
            fallback_heard,
            from_capture,
            enhanced,
            stop_phrase,
            released_at,
            pause_chunks,
        } = work;
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let job_id = DictationJobId(state.next_output_sequence()?);
        // Labs › Return to app: only a paste returns to an app; a printing
        // stop and the service never paste.
        let return_to = (from_capture
            && matches!(
                target,
                TranscriptionTarget::Paste | TranscriptionTarget::RawPaste
            ))
        .then(|| state.return_to.take())
        .flatten();
        let (Some(jobs), Some(output)) = (&self.inference_jobs, &self.output_jobs) else {
            return Err("dictation worker is unavailable");
        };
        let control = Arc::new(JobControl {
            print: Mutex::new(print),
            remote_job: backend != DictationBackend::Local,
            ..JobControl::default()
        });
        let submitted_at = Instant::now();
        let selection = crate::app_settings::transcription_selection().1;
        let language = selection.language.clone();
        let send_gate = (from_capture
            && matches!(target, TranscriptionTarget::Paste)
            && state.started_by_shortcut)
            .then(|| {
                let released_at = released_at.unwrap_or_else(Instant::now);
                crate::dictation::yolo_mode::SendGate::open_at(released_at)
            });
        let keep_recording = heard.is_none()
            && !matches!(target, TranscriptionTarget::Service)
            && crate::labs::keep_recordings();
        let retain_audio =
            backend == DictationBackend::Local && crate::dictation::diagnostics::enabled();
        let copied = (keep_recording || retain_audio).then(|| samples.clone());
        let prepare_ms = submitted_at.elapsed().as_millis();
        let transcript = if let Some(text) = heard {
            Transcript::Heard(text)
        } else if backend == DictationBackend::VoiceBuddy {
            let pending = remote_stream
                .map(|capture| capture.finish(&samples))
                .or_else(Pending::whole);
            if let Some(pending) = &pending {
                control.set_remote(pending.canceller());
            }
            Transcript::Remote {
                pending,
                clip: RetryClip::new(samples, audio_ms, target, fallback_heard, backend),
            }
        } else if backend == DictationBackend::Gpt {
            // VoiceBuddy Cloud's live words stay up while GPT writes, and are
            // the words heard if GPT can't finish.
            let (heard, publisher) = remote_stream.map_or_else(
                || (String::new(), crate::dictation::live_text::Publisher::new()),
                remote::Capture::into_preview,
            );
            show_polishing(&publisher, &heard, enhanced);
            let fallback_heard = if fallback_heard.is_empty() {
                heard
            } else {
                fallback_heard
            };
            Transcript::Gpt {
                buddy: enhanced
                    || from_capture
                        && matches!(
                            target,
                            TranscriptionTarget::Paste | TranscriptionTarget::Print
                        ),
                clip: RetryClip {
                    enhanced,
                    ..RetryClip::new(samples, audio_ms, target, fallback_heard, backend)
                },
                publisher,
            }
        } else if needs_setup(self.engine.as_deref()) {
            let chosen = remote::chosen_backend();
            Transcript::Unavailable(RetryClip::new(
                samples,
                audio_ms,
                target,
                fallback_heard,
                chosen,
            ))
        } else {
            let engine = self
                .engine
                .as_ref()
                .ok_or("dictation worker is unavailable")?;
            // Words on screen: keep the live stream when the model ignores
            // vocabulary, when a biased stream (Parakeet) compiled the capture's
            // exact screen terms at begin, or when a prompt model has none.
            let screen_terms = context.screen_terms.clone();
            let uses_terms = crate::dictation::vocabulary::uses_terms_for(selection.model);
            let streams_terms = crate::dictation::vocabulary::streams_terms_for(selection.model);
            let mut stream = stream
                .filter(|stream| stream.reusable_for(&screen_terms, uses_terms, streams_terms));
            if let Some(stream) = &mut stream {
                stream.set_punctuates_downstream(crate::dictation::cleanup::will_punctuate(
                    target.processes(),
                    &language,
                ));
            }
            // Pause chunks decoded during the hold heard the terms the window
            // read had found by then: they stand in for the clip's start when
            // those are this capture's terms.
            let pause_chunks = pause_chunks
                .filter(|chunks| chunks.reusable_for(&selection, &screen_terms, uses_terms));
            let offline = Box::new(move |model: &mut WarmTranscriber, samples: Vec<f32>| {
                let _busy = DictationInference::begin();
                let transcriber = model
                    .activate(&selection)
                    .map_err(|error| error.to_string())?;
                crate::dictation::vocabulary::for_capture(&screen_terms, || {
                    transcriber.transcribe_with_language(samples)
                })
                .map_err(|error| error.to_string())
            });
            let pending = engine
                .finish_with_chunks(stream, pause_chunks, samples, offline)
                .map_err(|_| "dictation worker is unavailable")?;
            Transcript::Local {
                pending,
                unconfigured: cloud_unavailable(),
            }
        };
        let recording = match copied {
            Some(audio) => {
                if retain_audio {
                    crate::dictation::diagnostics::persist_in_background(&audio);
                }
                keep_recording
                    .then(|| crate::history::Recording::keep_owned(audio))
                    .flatten()
            }
            None => None,
        };
        let ticket = OutputTicket::new(
            job_id.0,
            TicketKind::Dictation { job_id, target },
            self.state.clone(),
            output.clone(),
            self.event_sender.clone(),
        );
        match jobs.try_send(InferenceJob {
            ticket,
            job_id,
            control: control.clone(),
            _busy: control.remote_job.then(DictationInference::begin),
            submitted_at,
            transcript,
            audio_ms,
            prepare_ms,
            target,
            context,
            return_to,
            language,
            recording,
            send_gate,
            stop_phrase,
        }) {
            Ok(()) => {
                state.next_sequence += 1;
                state.jobs.insert(job_id, control);
                Ok(job_id)
            }
            Err(error) => {
                let message = match error {
                    TrySendError::Full(job) => {
                        job.ticket.disarm();
                        "dictation queue is full"
                    }
                    TrySendError::Disconnected(job) => {
                        job.ticket.disarm();
                        "dictation worker is unavailable"
                    }
                };
                Err(message)
            }
        }
    }

    /// The listener admits recovery work through the same bounded pipeline.
    /// A full queue leaves the original clip available for another attempt.
    /// The context is read only once a retry is taken.
    pub(crate) fn retry_failed(
        &self,
        context: impl FnOnce() -> ContextSnapshot,
    ) -> Option<DictationJobId> {
        let ready = self
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .next_output_sequence()
            .is_ok();
        let retry = remote::take_retry(ready)?;
        let context = context();
        let heard = (retry.action == FailedAction::PasteHeard).then_some(retry.heard);
        let clip = retry.clip;
        let target = if heard.is_some() && clip.target.is_rescued_copy_only() {
            TranscriptionTarget::RawCopyOnlyPaste
        } else if heard.is_some() {
            TranscriptionTarget::RawPaste
        } else {
            clip.target
        };
        let samples = if heard.is_some() {
            Vec::new()
        } else {
            clip.samples.to_vec()
        };
        let backend = match retry.action {
            FailedAction::RetryLocal => DictationBackend::Local,
            FailedAction::RetryGpt => DictationBackend::Gpt,
            _ => clip.backend,
        };
        let job_id = self
            .submit_samples(Submission {
                samples,
                audio_ms: clip.audio_ms,
                target,
                context,
                print: None,
                backend,
                stream: None,
                remote_stream: None,
                heard,
                fallback_heard: clip.fallback_heard,
                from_capture: false,
                enhanced: clip.enhanced && retry.action == FailedAction::Retry,
                stop_phrase: None,
                released_at: None,
                pause_chunks: None,
            })
            .ok()?;
        remote::act_on_failed(retry.id, FailedAction::Dismiss);
        Some(job_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_paste_targets_hold_failed_audio_and_the_error_never_contains_heard_words() {
        remote::clear_failed();
        for target in [
            TranscriptionTarget::Print,
            TranscriptionTarget::RawPrint,
            TranscriptionTarget::Service,
            TranscriptionTarget::Paste,
            TranscriptionTarget::RawPaste,
        ] {
            let clip = RetryClip {
                samples: vec![0.1; 160].into(),
                audio_ms: 10,
                target,
                fallback_heard: String::new(),
                backend: DictationBackend::VoiceBuddy,
                gpt_tried: false,
                enhanced: false,
            };
            let error = failed_clip(clip, FailureReason::TimedOut, "private heard words".into());
            assert!(!error.contains("private heard words"));
        }
        let held = remote::failed();
        assert_eq!(held.len(), 2);
        assert!(
            held.iter()
                .all(|entry| entry.reason == FailureReason::TimedOut && entry.audio_ms == 10)
        );
        assert_eq!(held[0].heard, "private heard words");
        assert!(remote::retry_newest());
        let retry = remote::take_retry(true).unwrap();
        assert_eq!(retry.id, held[1].id);
        assert_eq!(retry.action, FailedAction::Retry);
        assert_eq!(retry.clip.samples.len(), 160);
        remote::clear_failed();
        assert!(remote::failed().is_empty());
    }
    #[test]
    fn an_older_slow_voice_buddy_job_pastes_before_a_newer_finished_job() {
        use crate::dictation::live_text::{self, Phase};
        use std::time::Duration;
        let config = remote::tests::configuration();
        let (entered, waiting) = mpsc::sync_channel(1);
        let (release, released) = mpsc::sync_channel(1);
        let released = Mutex::new(released);
        live_text::watch(move |line| {
            if line.is_some_and(|line| {
                line.phase == Phase::Polishing && line.partial.stable == "older"
            }) {
                entered.send(()).unwrap();
                released.lock().unwrap().recv().unwrap();
            }
        });
        let job = |id, text: &str, updates| {
            let session = voice_buddy::Session::scripted(updates, Ok(text.into()));
            let capture =
                remote::Capture::new(session, config.clone(), voice_buddy::Options::default());
            InferenceJob {
                ticket: OutputTicket::for_test(id),
                stop_phrase: None,
                send_gate: None,
                job_id: DictationJobId(id),
                control: Arc::new(JobControl {
                    remote_job: true,
                    ..Default::default()
                }),
                submitted_at: Instant::now(),
                language: String::new(),
                return_to: None,
                transcript: Transcript::Remote {
                    pending: Some(capture.finish(&[])),
                    clip: RetryClip {
                        samples: Arc::from([]),
                        audio_ms: 0,
                        target: TranscriptionTarget::RawPaste,
                        fallback_heard: String::new(),
                        backend: DictationBackend::VoiceBuddy,
                        gpt_tried: false,
                        enhanced: false,
                    },
                },
                _busy: None,
                audio_ms: 0,
                prepare_ms: 0,
                target: TranscriptionTarget::RawPaste,
                context: ContextSnapshot::default(),
                recording: None,
            }
        };
        let (send, jobs) = mpsc::sync_channel(2);
        let (processor, _processing) = mpsc::sync_channel(2);
        let (output, results) = mpsc::sync_channel(2);
        let (events, _events) = mpsc::channel();
        send.send(job(
            0,
            "older final",
            vec![voice_buddy::Update {
                text: "older".into(),
                polishing: true,
            }],
        ))
        .unwrap();
        let worker =
            thread::spawn(move || run_inference_worker(jobs, &processor, &output, &events));
        waiting.recv_timeout(Duration::from_secs(5)).unwrap();
        send.send(job(1, "newer final", Vec::new())).unwrap();
        assert!(matches!(results.try_recv(), Err(mpsc::TryRecvError::Empty)));
        release.send(()).unwrap();
        drop(send);
        let mut pasted = Vec::new();
        let mut last = None;
        for id in [0, 1] {
            let output = results.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(output.sequence(), id);
            let event = finish_output(
                output,
                &mut |text, _| {
                    pasted.push(text.to_string());
                    Ok(text.to_owned())
                },
                &mut last,
                None,
                &mut PendingSend::default(),
            );
            assert!(matches!(
                event,
                WorkerEvent::Completed { result: Ok(_), .. }
            ));
        }
        worker.join().unwrap();
        assert_eq!(pasted, ["older final", "newer final"]);
        assert!(live_text::current().is_none());
    }
    fn test_worker() -> (DictationWorker, Receiver<InferenceJob>) {
        let (jobs, receiver) = mpsc::sync_channel(2);
        let (event_sender, events) = mpsc::channel();
        let worker = DictationWorker {
            engine: None,
            inference_jobs: Some(jobs),
            output_jobs: Some(mpsc::sync_channel(2).0),
            events,
            event_sender,
            state: Default::default(),
            inference_worker: None,
            processor_workers: Vec::new(),
            output_worker: None,
        };
        (worker, receiver)
    }

    #[test]
    fn enhanced_clip_keeps_cloud_words_for_recovery_and_retries_with_buddy() {
        remote::clear_failed();
        let (worker, receiver) = test_worker();
        let session = voice_buddy::Session::scripted(
            vec![voice_buddy::Update {
                text: "live preview".into(),
                polishing: false,
            }],
            Ok("must not paste".into()),
        );
        let mut capture = remote::Capture::new(
            session,
            remote::tests::configuration(),
            voice_buddy::Options::default(),
        );
        capture.report();
        let audio = vec![0.2; 6400];
        let mut recording =
            DictationClip::for_test(audio.clone()).with_voice_buddy_for_test(capture);
        recording.enhanced = true;
        worker
            .transcribe(
                recording,
                TranscriptionTarget::Paste,
                ContextSnapshot::default(),
                None,
            )
            .unwrap();
        let job = receiver.try_recv().unwrap();
        job.ticket.disarm();
        let Transcript::Gpt {
            clip, buddy: true, ..
        } = job.transcript
        else {
            panic!("the explicit gesture must send only one GPT job")
        };
        assert_eq!(&*clip.samples, &audio);
        assert!(receiver.try_recv().is_err());
        failed_clip(clip, FailureReason::TimedOut, "partial rewrite".into());
        assert_eq!(remote::failed()[0].heard, "live preview");
        assert!(remote::retry_newest());
        worker.retry_failed(ContextSnapshot::default).unwrap();
        let retry = receiver.try_recv().unwrap();
        retry.ticket.disarm();
        assert!(matches!(
            retry.transcript,
            Transcript::Gpt { buddy: true, .. }
        ));
        assert!(remote::failed().is_empty());
    }

    #[test]
    fn a_streamed_service_clip_submits_without_a_local_engine_and_reaches_output() {
        let (mut worker, receiver) = test_worker();
        let session = voice_buddy::Session::scripted(Vec::new(), Ok("final heard text".into()));
        let capture = remote::Capture::new(
            session,
            remote::tests::configuration(),
            voice_buddy::Options::default(),
        );
        let clip = DictationClip::for_test(vec![0.1; 320]).with_voice_buddy_for_test(capture);
        let id = worker
            .transcribe(
                clip,
                TranscriptionTarget::RawPaste,
                ContextSnapshot::default(),
                None,
            )
            .unwrap();
        assert!(
            dictation_busy(),
            "an admitted service job is busy before its waiter starts"
        );
        worker.inference_jobs.take();
        let (processor, _processing) = mpsc::sync_channel(2);
        let (output, results) = mpsc::sync_channel(2);
        run_inference_worker(receiver, &processor, &output, &worker.event_sender);
        assert!(
            !dictation_busy(),
            "the completed wait does not keep the engine busy through paste"
        );
        let mut pasted = Vec::new();
        let event = finish_output(
            results.recv().unwrap(),
            &mut |text, _| {
                pasted.push(text.to_string());
                Ok(text.to_owned())
            },
            &mut None,
            None,
            &mut PendingSend::default(),
        );
        assert!(
            matches!(event, WorkerEvent::Completed { job_id, result: Ok(_),  .. } if job_id == id)
        );
        assert_eq!(pasted, ["final heard text"]);
    }
    #[test]
    fn a_failed_automatic_retry_holds_one_clip_with_its_last_heard_text() {
        remote::clear_failed();
        let attempts = std::cell::Cell::new(0);
        let result = remote::retry_once(
            Err(voice_buddy::Failed {
                failure: voice_buddy::Failure::TimedOut,
                heard: "heard before disconnect".into(),
            }),
            || false,
            || {
                attempts.set(attempts.get() + 1);
                Err(voice_buddy::Failed {
                    failure: voice_buddy::Failure::Connection("offline".into()),
                    heard: String::new(),
                })
            },
        );
        let failed = result.unwrap_err();
        let clip = RetryClip {
            samples: vec![0.1; 320].into(),
            audio_ms: 20,
            target: TranscriptionTarget::Paste,
            fallback_heard: String::new(),
            backend: DictationBackend::VoiceBuddy,
            gpt_tried: false,
            enhanced: false,
        };
        failed_clip(clip, remote::failure_reason(&failed.failure), failed.heard);
        let held = remote::failed();
        assert_eq!(attempts.get(), 1);
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].reason, FailureReason::Connection);
        assert_eq!(held[0].heard, "heard before disconnect");
        remote::clear_failed();
    }

    #[test]
    fn job_cancellation_reaches_a_waiting_service_session_and_discards_its_late_final() {
        let pending = voice_buddy::Session::scripted(
            vec![voice_buddy::Update {
                text: "partial".into(),
                polishing: false,
            }],
            Ok("late final".into()),
        )
        .finish();
        let control = JobControl {
            remote_job: true,
            ..Default::default()
        };
        control.set_remote(pending.canceller());
        let result = pending.wait(|_| control.cancel_remote());
        assert!(control.is_cancelled());
        assert_eq!(
            result.unwrap_err().failure,
            voice_buddy::Failure::Internal("cancelled".into())
        );
    }
    #[test]
    fn a_manual_retry_that_hears_nothing_preserves_the_previous_hypothesis() {
        remote::clear_failed();
        let clip = RetryClip {
            samples: vec![0.1; 320].into(),
            audio_ms: 20,
            target: TranscriptionTarget::Paste,
            fallback_heard: "previously heard".into(),
            backend: DictationBackend::VoiceBuddy,
            gpt_tried: false,
            enhanced: false,
        };
        failed_clip(clip, FailureReason::NotSetUp, String::new());
        assert_eq!(remote::failed()[0].heard, "previously heard");
        remote::clear_failed();
    }
    #[test]
    fn missing_service_setup_without_a_runnable_local_model_is_a_recoverable_failure() {
        remote::clear_failed();
        let clip = RetryClip {
            samples: vec![0.1; 320].into(),
            audio_ms: 20,
            target: TranscriptionTarget::Paste,
            fallback_heard: String::new(),
            backend: DictationBackend::VoiceBuddy,
            gpt_tried: false,
            enhanced: false,
        };
        let result = Transcript::Unavailable(clip).wait(&JobControl::default());
        assert_eq!(
            result.unwrap_err(),
            remote::failure_message(DictationBackend::VoiceBuddy, FailureReason::NotSetUp)
        );
        assert_eq!(remote::failed()[0].reason, FailureReason::NotSetUp);
        remote::clear_failed();
    }
}
