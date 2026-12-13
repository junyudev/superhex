//! A dictation's transcript on every OS: the local engine's, or the speech
//! service the recording chose — VoiceBuddy Cloud (GPT standing in when it
//! can't finish) or GPT with Buddy rules. macOS's dictation worker
//! (`parakeet`) and the Windows and Linux listeners wait on the same
//! [`Transcript`], so a service's text, a Buddy edit, a rule proposal and a
//! failed dictation's recovery read alike everywhere.
use super::backend::{DictationBackend, FailureReason};
use super::gpt::buddy::Answer;
use super::live_text::{Line, Phase, Publisher};
use super::modes::output::OutputTarget;
use super::voice_buddy::{self as cloud, Pending, RetryClip};
use crate::transcription::engine::{
    Partial, PendingTranscript, Source, Transcribed, TranscriptionEngine,
};

/// Where a transcript's text comes from.
pub(crate) enum Transcript {
    Local {
        pending: PendingTranscript,
        /// The person chose a service that can't run, so dictation fell back
        /// to the local model: a failure says how to set one up.
        unconfigured: bool,
    },
    Remote {
        pending: Option<Pending>,
        clip: RetryClip,
    },
    /// GPT hears the whole clip; its live line travels with the job.
    Gpt {
        clip: RetryClip,
        publisher: Publisher,
        buddy: bool,
    },
    /// Words already heard, pasted as they are (a failed dictation's Paste
    /// heard text).
    Heard(String),
    /// The chosen service isn't set up and no local model can take over; the
    /// clip waits on the failed-dictation capsule until one can.
    Unavailable(RetryClip),
}

/// What a waiting transcript asks of the job it belongs to.
pub(crate) trait Job {
    /// The dictation was cancelled: stop waiting and drop the text.
    fn cancelled(&self) -> bool;
    /// The service request now running, which a cancel stops; `None` once it
    /// has ended.
    fn running(&self, cancel: Option<::voice_buddy::Canceller>);
}

/// A job nothing cancels once it is submitted (Windows and Linux).
#[cfg(not(target_os = "macos"))]
pub(crate) struct Uncancelled;

#[cfg(not(target_os = "macos"))]
impl Job for Uncancelled {
    fn cancelled(&self) -> bool {
        false
    }
    fn running(&self, _: Option<::voice_buddy::Canceller>) {}
}

impl Transcript {
    /// The text the service `clip.backend` names writes, finishing the live
    /// session the capture opened (`stream`) or sending the whole clip.
    /// Buddy hears only what a person dictated to paste or print
    /// (`from_capture`), or an explicit enhancement.
    pub(crate) fn service(
        mut clip: RetryClip,
        stream: Option<cloud::Capture>,
        from_capture: bool,
    ) -> Self {
        if clip.backend == DictationBackend::VoiceBuddy {
            let pending = stream
                .map(|capture| capture.finish(&clip.samples))
                .or_else(Pending::whole);
            return Self::Remote { pending, clip };
        }
        // VoiceBuddy Cloud's live words stay up while GPT writes, and are
        // the words heard if GPT can't finish.
        let (heard, publisher) = stream.map_or_else(
            || (String::new(), Publisher::new()),
            cloud::Capture::into_preview,
        );
        show_polishing(&publisher, &heard, clip.enhanced);
        if clip.fallback_heard.is_empty() {
            clip.fallback_heard = heard;
        }
        Self::Gpt {
            buddy: clip.enhanced
                || from_capture && matches!(clip.target, OutputTarget::Paste | OutputTarget::Print),
            clip,
            publisher,
        }
    }

    /// Waits for the text. A service's failure holds the clip on the
    /// failed-dictation capsule and answers why, never with the words heard.
    pub(crate) fn wait(self, job: &dyn Job) -> Result<Transcribed, String> {
        match self {
            Self::Local {
                pending,
                unconfigured,
            } => pending.wait().map_err(|error| {
                if unconfigured {
                    return cloud::failure_message(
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
                source: Source::VoiceBuddy,
                finish_ms: 0,
            }),
            Self::Remote { pending, mut clip } => {
                let Some(pending) = pending else {
                    return Err(failed_clip(clip, FailureReason::NotSetUp, String::new()));
                };
                let cancel = pending.canceller();
                job.running(Some(cancel.clone()));
                let result = pending.wait(&clip.samples, &cancel, || job.cancelled());
                job.running(None);
                if job.cancelled() {
                    return Err("dictation was cancelled".into());
                }
                result.map_err(|failed| {
                    clip.gpt_tried = failed.gpt_tried;
                    let reason = cloud::failure_reason(&failed.failed.failure);
                    failed_clip(clip, reason, failed.failed.heard)
                })
            }
            Self::Gpt {
                clip,
                publisher,
                buddy,
            } => {
                let started = std::time::Instant::now();
                let result = super::gpt::transcribe(
                    &clip.samples,
                    buddy,
                    || job.cancelled(),
                    |text| show_polishing(&publisher, text, clip.enhanced),
                );
                drop(publisher);
                if job.cancelled() {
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

/// GPT's answer as text: a dictation, a Buddy edit (pasted as it is), or
/// nothing to paste once a rule proposal or a notice is showing.
fn finish_gpt(answer: Answer) -> (Source, String) {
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

/// Holds a failed clip for recovery when its text was meant to be inserted,
/// and answers the failure's message.
pub(crate) fn failed_clip(mut clip: RetryClip, reason: FailureReason, heard: String) -> String {
    let heard = if heard.is_empty() || (clip.enhanced && !clip.fallback_heard.is_empty()) {
        std::mem::take(&mut clip.fallback_heard)
    } else {
        heard
    };
    clip.fallback_heard = String::new();
    let message = cloud::failure_message(clip.backend, reason);
    if clip.target.inserts() {
        cloud::hold(clip, reason, heard);
    }
    message.into()
}

/// GPT's words as they stream, on the line the job carries.
pub(crate) fn show_polishing(publisher: &Publisher, text: &str, enhanced: bool) {
    publisher.show_line(Line {
        partial: Partial {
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

/// A service the person chose can't run, and dictation fell back to local.
pub(crate) fn cloud_unavailable() -> bool {
    cloud::chosen_backend() != DictationBackend::Local
        && cloud::current_backend() == DictationBackend::Local
}

/// The chosen service can't run and no local model is ready to stand in.
pub(crate) fn needs_setup(engine: Option<&TranscriptionEngine>) -> bool {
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

/// A dictation's job on Windows and Linux: its transcript, where the text
/// lands, the language it is processed in, its audio's length, and the audio
/// for History while Labs › Keep recordings is on.
#[cfg(not(target_os = "macos"))]
pub(crate) struct Submitted {
    pub transcript: Transcript,
    pub target: OutputTarget,
    pub language: String,
    pub audio_ms: u64,
    pub recording: Option<crate::history::Recording>,
}

/// The language the local model was asked for, which processing follows.
#[cfg(not(target_os = "macos"))]
fn language(engine: &TranscriptionEngine) -> String {
    engine
        .held_selection()
        .unwrap_or_else(|| crate::app_settings::transcription_selection().1)
        .language
}

/// What a finished capture becomes on Windows and Linux: the service the
/// recording chose at its intentional hold (its live session finishing), else
/// the local engine's transcript.
#[cfg(not(target_os = "macos"))]
pub(crate) fn submit(
    mut clip: super::DictationClip,
    target: OutputTarget,
    engine: &TranscriptionEngine,
) -> color_eyre::Result<Submitted> {
    let audio_ms = clip.duration_ms();
    let backend = clip
        .capture_backend()
        .unwrap_or_else(cloud::current_backend);
    let remote_stream = clip.take_voice_buddy();
    let mut stream = clip.take_stream();
    let pause_chunks = clip.take_pause_chunks();
    let samples = clip.into_transcription_samples();
    let language = language(engine);
    let recording = crate::history::Recording::keep(&samples);
    let transcript = match backend {
        DictationBackend::Local if needs_setup(Some(engine)) => {
            Transcript::Unavailable(RetryClip::new(
                samples,
                audio_ms,
                target,
                String::new(),
                cloud::chosen_backend(),
            ))
        }
        DictationBackend::Local => {
            if let Some(stream) = &mut stream {
                stream.set_punctuates_downstream(super::cleanup::will_punctuate(
                    target.processes(),
                    &language,
                ));
            }
            Transcript::Local {
                pending: engine.finish(stream, pause_chunks, samples)?,
                unconfigured: cloud_unavailable(),
            }
        }
        service => Transcript::service(
            RetryClip::new(samples, audio_ms, target, String::new(), service),
            remote_stream,
            true,
        ),
    };
    Ok(Submitted {
        transcript,
        target,
        language,
        audio_ms,
        recording,
    })
}

/// A failed dictation's recovery the capsule asked for, once the caller can
/// take a job (`ready`): the same clip again (with GPT or the local model when
/// asked), or the words already heard, pasted as they are. Windows and Linux
/// take it on their listener between dictations.
#[cfg(not(target_os = "macos"))]
pub(crate) fn retry(engine: &TranscriptionEngine, ready: bool) -> Option<Submitted> {
    use super::backend::FailedAction;
    let retry = cloud::take_retry(ready)?;
    let clip = retry.clip;
    let audio_ms = clip.audio_ms;
    let backend = match retry.action {
        FailedAction::RetryLocal => DictationBackend::Local,
        FailedAction::RetryGpt => DictationBackend::Gpt,
        _ => clip.backend,
    };
    let (transcript, target) = if retry.action == FailedAction::PasteHeard {
        let target = if clip.target.is_rescued_copy_only() {
            OutputTarget::RawCopyOnlyPaste
        } else {
            OutputTarget::RawPaste
        };
        (Transcript::Heard(retry.heard), target)
    } else if backend == DictationBackend::Local {
        let pending = engine.finish(None, None, clip.samples.to_vec()).ok()?;
        let transcript = Transcript::Local {
            pending,
            unconfigured: false,
        };
        (transcript, clip.target)
    } else {
        let target = clip.target;
        let samples = clip.samples.to_vec();
        let enhanced = clip.enhanced && retry.action == FailedAction::Retry;
        let clip = RetryClip {
            enhanced,
            ..RetryClip::new(samples, audio_ms, target, clip.fallback_heard, backend)
        };
        (Transcript::service(clip, None, false), target)
    };
    cloud::act_on_failed(retry.id, FailedAction::Dismiss);
    Some(Submitted {
        transcript,
        target,
        language: language(engine),
        audio_ms,
        recording: None,
    })
}

/// Who answered a dictation on Windows and Linux, taken on the thread that
/// waited for its transcript right after the wait: the speech service and
/// what GPT's request cost.
/// The default is the local model's answer.
#[cfg(not(target_os = "macos"))]
#[derive(Default)]
pub(crate) struct Answered {
    service: Option<String>,
    gpt_usage: Option<super::gpt::usage::Usage>,
}

#[cfg(not(target_os = "macos"))]
impl Answered {
    pub(crate) fn take(source: Option<&Source>) -> Self {
        let service = source.and_then(|source| match source {
            Source::Gpt | Source::BuddyEdit => Some(super::gpt::name()),
            Source::VoiceBuddy => Some("VoiceBuddy Cloud".to_owned()),
            _ => None,
        });
        Self {
            service,
            gpt_usage: super::gpt::usage::take(),
        }
    }

    /// A speech service wrote the text, not the local model.
    pub(crate) fn by_service(&self) -> bool {
        self.service.is_some()
    }

    /// The speech model History names: the service's, else the local one.
    pub(crate) fn model(&self) -> Option<String> {
        self.service
            .clone()
            .or_else(crate::history::dictation_model)
    }

    /// Records GPT's tokens against the History entry the dictation wrote.
    pub(crate) fn record(self, entry: Option<u64>) {
        if let Some(usage) = self.gpt_usage {
            super::gpt::usage::record(
                usage,
                entry,
                &super::gpt::model(),
                crate::desktop::events::now_ms(),
            );
        }
    }
}
