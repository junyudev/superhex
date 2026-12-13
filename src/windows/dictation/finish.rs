//! Finishing a Windows capture: the clip goes to the dictation worker as the
//! job its output stage reads.

use super::*;

/// What a finished capture became.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Submitted {
    /// The clip went to the dictation worker.
    pub job: bool,
    /// The clip was discarded and every sample was exactly zero: the stream
    /// runs but delivers digital silence (#3228).
    pub digital_silence: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn submit_capture(
    capture: &mut DictationCapture,
    ended_at: CaptureInstant,
    tail: Duration,
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    events: &mut EventLog,
    pending: &mut usize,
    print: Option<PrintReply>,
    flavour: crate::dictation::DictationFlavour,
    by_shortcut: bool,
    context: crate::windows::context::PendingContext,
    stop_phrase: Option<String>,
    return_to: Option<crate::windows::paste::CaptureWindow>,
) -> Result<Submitted> {
    let mut submitted = Submitted::default();
    let no_speech = |print: Option<PrintReply>| {
        if let Some(print) = print {
            print.send(PrintedTranscript::NoSpeech);
        }
    };
    match capture.finish_with_tail(ended_at, tail) {
        Finish::Discard => {
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(clip) if clip.is_near_silent() => {
            submitted.digital_silence = clip.is_digital_silence();
            no_speech(print);
            events.dictation(DictationPhase::Discarded, "")?
        }
        Finish::Transcribe(clip) => {
            let job = ClipJob {
                print,
                flavour,
                by_shortcut,
                context,
                stop_phrase,
                return_to,
                salvaged: false,
            };
            match queue_clip(clip, job, engine, jobs, pending)? {
                Queued::Job => {
                    submitted.job = true;
                    events.dictation(DictationPhase::Transcribing, "")?;
                }
                Queued::Full => fail(events, "dictation queue is full")?,
            }
        }
    }
    Ok(submitted)
}

/// What a recording whose microphone stopped mid-dictation became.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Salvaged {
    /// The audio before the loss went to the dictation worker.
    Job,
    /// Nothing worth transcribing: too short or near-silent.
    Nothing,
    /// The clip was worth keeping but the queue was full; already reported.
    Rejected,
}

/// A shortcut dictation whose microphone stopped delivering keeps the audio
/// it heard before the loss (#3629), as on macOS: it is transcribed like any
/// dictation, kept in History, and copied instead of pasted, because whatever
/// disrupted the microphone may have taken focus.
#[allow(clippy::too_many_arguments)]
pub(super) fn salvage_capture(
    capture: &mut DictationCapture,
    through: CaptureInstant,
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    events: &mut EventLog,
    pending: &mut usize,
    flavour: crate::dictation::DictationFlavour,
    by_shortcut: bool,
    reads_page: bool,
    return_to: Option<crate::windows::paste::CaptureWindow>,
) -> Result<Salvaged> {
    let clip = match capture.finish_with_tail(through, Duration::ZERO) {
        Finish::Transcribe(clip) if !clip.is_near_silent() => clip,
        _ => return Ok(Salvaged::Nothing),
    };
    let job = ClipJob {
        print: None,
        flavour,
        by_shortcut,
        context: crate::windows::context::begin_capture(!flavour.raw() && reads_page),
        stop_phrase: None,
        return_to,
        salvaged: true,
    };
    match queue_clip(clip, job, engine, jobs, pending)? {
        Queued::Job => {
            events.salvaged_dictation()?;
            Ok(Salvaged::Job)
        }
        Queued::Full => {
            fail(events, "dictation queue is full")?;
            Ok(Salvaged::Rejected)
        }
    }
}

/// A finished clip's job fields besides its audio.
struct ClipJob {
    print: Option<PrintReply>,
    flavour: crate::dictation::DictationFlavour,
    by_shortcut: bool,
    context: crate::windows::context::PendingContext,
    stop_phrase: Option<String>,
    return_to: Option<crate::windows::paste::CaptureWindow>,
    salvaged: bool,
}

enum Queued {
    Job,
    Full,
}

fn queue_clip(
    clip: crate::dictation::DictationClip,
    job: ClipJob,
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    pending: &mut usize,
) -> Result<Queued> {
    use crate::dictation::modes::output::OutputTarget;
    let target = match OutputTarget::from_flavour(job.flavour, job.print.is_some()) {
        OutputTarget::Paste if job.salvaged => OutputTarget::CopyOnlyPaste,
        OutputTarget::RawPaste if job.salvaged => OutputTarget::RawCopyOnlyPaste,
        target => target,
    };
    let submitted = crate::dictation::remote::submit(clip, target, engine)?;
    let job = OutputJob::Dictation(Box::new(Job {
        context: job.context,
        transcript: submitted.transcript,
        target,
        audio_ms: submitted.audio_ms,
        language: submitted.language,
        recording: submitted.recording,
        print: job.print,
        flavour: job.flavour,
        by_shortcut: job.by_shortcut,
        stop_phrase: job.stop_phrase,
        return_to: job.return_to,
    }));
    send(job, jobs, pending)
}

/// A held recording's recovery the failed-dictation capsule asked for, queued
/// once nothing records or waits: it pastes into the app in front now.
pub(super) fn queue_retry(
    engine: &TranscriptionEngine,
    jobs: &SyncSender<OutputJob>,
    pending: &mut usize,
    idle: bool,
) -> Result<bool> {
    let Some(retry) = crate::dictation::remote::retry(engine, idle && *pending == 0) else {
        return Ok(false);
    };
    let raw = !retry.target.processes();
    let job = OutputJob::Dictation(Box::new(Job {
        context: crate::windows::context::begin_capture(false),
        transcript: retry.transcript,
        target: retry.target,
        audio_ms: retry.audio_ms,
        language: retry.language,
        recording: None,
        print: None,
        flavour: if raw {
            crate::dictation::DictationFlavour::Raw
        } else {
            crate::dictation::DictationFlavour::Normal
        },
        by_shortcut: false,
        stop_phrase: None,
        return_to: None,
    }));
    Ok(matches!(send(job, jobs, pending)?, Queued::Job))
}

fn send(job: OutputJob, jobs: &SyncSender<OutputJob>, pending: &mut usize) -> Result<Queued> {
    match jobs.try_send(job) {
        Ok(()) => {
            *pending += 1;
            Ok(Queued::Job)
        }
        Err(TrySendError::Full(_)) => Ok(Queued::Full),
        Err(TrySendError::Disconnected(_)) => Err(eyre!("Windows dictation worker is unavailable")),
    }
}
