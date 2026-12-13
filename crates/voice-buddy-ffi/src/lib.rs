//! C interface to the VoiceBuddy Cloud client for the iPhone app and keyboard.
//!
//! Every call blocks its thread until the service answers, so callers run it
//! off the main thread. Strings cross as NUL-terminated UTF-8; each returned
//! [`VBResult::text`] belongs to the caller, who releases it with
//! [`vb_string_free`]. Nothing here logs, reads the microphone or writes files.
//! The header is `include/VoiceBuddyFFI.h`.

use std::ffi::{CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use voice_buddy::{Canceller, Config, Failure, Options, Session};

/// What a call produced. `text` is the configuration, the transcript, the
/// words heard before a failure, or a message naming the problem.
#[repr(C)]
pub struct VBResult {
    pub status: VBStatus,
    /// The service's error code for `Rejected` and `Service`, otherwise 0.
    pub code: i64,
    pub text: *mut c_char,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VBStatus {
    Ok = 0,
    Connection = 1,
    TimedOut = 2,
    /// The service refused this identity; only a new one helps.
    Rejected = 3,
    Service = 4,
    Internal = 5,
    /// The configuration file can't be used.
    Invalid = 6,
}

/// The voice options a person can change. Deadlines keep the client's defaults.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VBOptions {
    pub polish: bool,
    pub traditional: bool,
    pub paragraph: bool,
    pub reduce_redundancy: bool,
}

/// Receives provisional text while a transcription runs, on its thread.
pub type VBUpdate =
    Option<extern "C" fn(context: *mut c_void, text: *const c_char, polishing: bool)>;

/// An opaque cancellation handle shared by the caller and one call.
pub struct VBCanceller(Canceller);

/// A recording streamed as it is heard, for its live words. Freeing it ends the session.
pub struct VBSession(Session);

/// Bytes owned by the caller until [`vb_bytes_free`]; empty on failure.
#[repr(C)]
pub struct VBBytes {
    pub data: *mut u8,
    pub length: usize,
}

impl From<Options> for VBOptions {
    fn from(o: Options) -> Self {
        Self {
            polish: o.polish,
            traditional: o.traditional,
            paragraph: o.paragraph,
            reduce_redundancy: o.reduce_redundancy,
        }
    }
}

impl VBOptions {
    fn apply(self, base: Options) -> Options {
        Options {
            polish: self.polish,
            traditional: self.traditional,
            paragraph: self.paragraph,
            reduce_redundancy: self.reduce_redundancy,
            ..base
        }
    }
}

fn owned(text: &str) -> *mut c_char {
    CString::new(text.replace('\0', "")).map_or(std::ptr::null_mut(), CString::into_raw)
}

fn ok(text: &str) -> VBResult {
    VBResult {
        status: VBStatus::Ok,
        code: 0,
        text: owned(text),
    }
}

fn failed(failure: &Failure, text: &str) -> VBResult {
    let (status, code) = match failure {
        Failure::Connection(_) => (VBStatus::Connection, 0),
        Failure::TimedOut => (VBStatus::TimedOut, 0),
        Failure::Rejected(code) => (VBStatus::Rejected, *code),
        Failure::Service(code) => (VBStatus::Service, *code),
        Failure::Internal(_) => (VBStatus::Internal, 0),
    };
    VBResult {
        status,
        code,
        text: owned(text),
    }
}

fn invalid(message: &str) -> VBResult {
    VBResult {
        status: VBStatus::Invalid,
        code: 0,
        text: owned(message),
    }
}

/// A panic never crosses into Swift; it becomes an internal failure.
fn guarded(call: impl FnOnce() -> VBResult) -> VBResult {
    catch_unwind(AssertUnwindSafe(call))
        .unwrap_or_else(|_| failed(&Failure::Internal("unexpected failure".into()), ""))
}

/// Reads a configuration passed as UTF-8 JSON bytes.
///
/// # Safety
/// `bytes` must point to `length` readable bytes, or be null with `length` 0.
unsafe fn config(bytes: *const u8, length: usize) -> Result<Config, VBResult> {
    if bytes.is_null() || length == 0 {
        return Err(invalid("the configuration is empty"));
    }
    let data = unsafe { std::slice::from_raw_parts(bytes, length) };
    Config::parse(data).map_err(|error| invalid(&error.to_string()))
}

fn canceller(cancel: *const VBCanceller) -> Option<&'static Canceller> {
    // SAFETY: the caller keeps the handle alive for the duration of the call.
    unsafe { cancel.as_ref() }.map(|c| &c.0)
}

/// Validates a configuration file. On success `text` is the durable JSON to
/// store privately and `options` receives the voice options the file carried.
///
/// # Safety
/// `bytes` must point to `length` readable bytes; `options` must be writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_parse(
    bytes: *const u8,
    length: usize,
    options: *mut VBOptions,
) -> VBResult {
    guarded(|| match unsafe { config(bytes, length) } {
        Err(result) => result,
        Ok(config) => {
            if let Some(out) = unsafe { options.as_mut() } {
                *out = config.options().into();
            }
            ok(&String::from_utf8_lossy(&config.to_json()))
        }
    })
}

/// Creates and proves a new identity for this installation. On success
/// `text` is the durable JSON to store privately. Reads no hardware identifier.
///
/// # Safety
/// `cancel` must be null or a live handle from [`vb_canceller_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_register(cancel: *const VBCanceller) -> VBResult {
    guarded(|| match voice_buddy::register(canceller(cancel)) {
        Ok(config) => ok(&String::from_utf8_lossy(&config.to_json())),
        Err(failure) => failed(&failure, &failure.to_string()),
    })
}

/// Connects and completes the key exchange without sending audio.
///
/// # Safety
/// `bytes` must point to `length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_check(bytes: *const u8, length: usize) -> VBResult {
    guarded(|| match unsafe { config(bytes, length) } {
        Err(result) => result,
        Ok(config) => match voice_buddy::check(&config) {
            Ok(()) => ok(""),
            Err(failure) => failed(&failure, &failure.to_string()),
        },
    })
}

/// Sends a whole clip of 16 kHz mono samples and waits for the final text.
/// On failure `text` holds the words heard so far, which may be empty.
///
/// # Safety
/// `bytes` must point to `length` readable bytes, `samples` to `count`
/// floats, and `cancel` must be null or a live handle. `update` may be called
/// on this thread with a string valid only during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_transcribe(
    bytes: *const u8,
    length: usize,
    options: VBOptions,
    samples: *const f32,
    count: usize,
    cancel: *const VBCanceller,
    update: VBUpdate,
    context: *mut c_void,
) -> VBResult {
    guarded(|| {
        let config = match unsafe { config(bytes, length) } {
            Ok(config) => config,
            Err(result) => return result,
        };
        let samples: &[f32] = match (samples.is_null(), count) {
            (_, 0) => &[],
            (true, _) => return failed(&Failure::Internal("no audio".into()), ""),
            (false, n) => unsafe { std::slice::from_raw_parts(samples, n) },
        };
        let options = options.apply(config.options());
        let result =
            voice_buddy::transcribe(Arc::new(config), options, samples, canceller(cancel), |u| {
                let Some(update) = update else { return };
                let Ok(text) = CString::new(u.text.replace('\0', "")) else {
                    return;
                };
                update(context, text.as_ptr(), u.polishing);
            });
        match result {
            Ok(text) => ok(&text),
            Err(failed_session) => failed(&failed_session.failure, &failed_session.heard),
        }
    })
}

/// Starts streaming a recording with this configuration, or returns null when it
/// can't be used. Feeding never waits for the network.
///
/// # Safety
/// `bytes` must point to `length` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_session_start(
    bytes: *const u8,
    length: usize,
    options: VBOptions,
) -> *mut VBSession {
    let Ok(config) = (unsafe { config(bytes, length) }) else {
        return std::ptr::null_mut();
    };
    let options = options.apply(config.options());
    catch_unwind(AssertUnwindSafe(|| {
        Session::start(Arc::new(config), options)
    }))
    .map_or(std::ptr::null_mut(), |session| {
        Box::into_raw(Box::new(VBSession(session)))
    })
}

/// Feeds 16 kHz mono samples to a session.
///
/// # Safety
/// `session` must be live and `samples` must point to `count` floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_session_feed(
    session: *mut VBSession,
    samples: *const f32,
    count: usize,
) {
    let Some(session) = (unsafe { session.as_mut() }) else {
        return;
    };
    if samples.is_null() || count == 0 {
        return;
    }
    let samples = unsafe { std::slice::from_raw_parts(samples, count) };
    let _ = catch_unwind(AssertUnwindSafe(|| session.0.feed(samples)));
}

/// The words heard so far when they changed since the last call, else null.
/// Release the text with [`vb_string_free`].
///
/// # Safety
/// `session` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_session_take_text(session: *mut VBSession) -> *mut c_char {
    let Some(session) = (unsafe { session.as_mut() }) else {
        return std::ptr::null_mut();
    };
    catch_unwind(AssertUnwindSafe(|| session.0.take_update()))
        .ok()
        .flatten()
        .map_or(std::ptr::null_mut(), |update| owned(&update.text))
}

/// Whether the session has failed and will hear no more.
///
/// # Safety
/// `session` must be live.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_session_failed(session: *const VBSession) -> bool {
    unsafe { session.as_ref() }.is_some_and(|session| session.0.failure().is_some())
}

/// Ends a session without waiting for its final text.
///
/// # Safety
/// `session` must be null or a session not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_session_free(session: *mut VBSession) {
    if !session.is_null() {
        drop(unsafe { Box::from_raw(session) });
    }
}

/// 16 kHz mono samples as Ogg Opus at 24 kbps, the format GPT dictation uploads.
///
/// # Safety
/// `samples` must point to `count` floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_ogg_opus(samples: *const f32, count: usize) -> VBBytes {
    let empty = VBBytes {
        data: std::ptr::null_mut(),
        length: 0,
    };
    if samples.is_null() || count == 0 {
        return empty;
    }
    let samples = unsafe { std::slice::from_raw_parts(samples, count) };
    let Ok(Ok(encoded)) = catch_unwind(|| voice_buddy::ogg::encode(samples)) else {
        return empty;
    };
    let encoded = encoded.into_boxed_slice();
    let length = encoded.len();
    VBBytes {
        data: Box::into_raw(encoded).cast::<u8>(),
        length,
    }
}

/// Releases bytes from [`vb_ogg_opus`].
///
/// # Safety
/// `bytes` must come from this library and not be freed yet.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_bytes_free(bytes: VBBytes) {
    if !bytes.data.is_null() {
        drop(unsafe {
            Box::from_raw(std::ptr::slice_from_raw_parts_mut(bytes.data, bytes.length))
        });
    }
}

/// A new cancellation handle. Release it with [`vb_canceller_free`].
#[unsafe(no_mangle)]
pub extern "C" fn vb_canceller_new() -> *mut VBCanceller {
    Box::into_raw(Box::new(VBCanceller(Canceller::new())))
}

/// Cancels the call using this handle. Safe to call from any thread, repeatedly.
///
/// # Safety
/// `cancel` must be null or a live handle.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_canceller_cancel(cancel: *const VBCanceller) {
    if let Some(cancel) = canceller(cancel) {
        cancel.cancel();
    }
}

/// Releases a handle once no call uses it.
///
/// # Safety
/// `cancel` must be null or a handle not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_canceller_free(cancel: *mut VBCanceller) {
    if !cancel.is_null() {
        drop(unsafe { Box::from_raw(cancel) });
    }
}

/// Releases a string returned in a [`VBResult`].
///
/// # Safety
/// `text` must be null or a string from this library not yet freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vb_string_free(text: *mut c_char) {
    if !text.is_null() {
        drop(unsafe { CString::from_raw(text) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CStr;

    fn take(result: VBResult) -> (VBStatus, String) {
        let text = unsafe { CStr::from_ptr(result.text) }
            .to_string_lossy()
            .into_owned();
        unsafe { vb_string_free(result.text) };
        (result.status, text)
    }

    #[test]
    fn a_malformed_configuration_names_the_problem_without_connecting() {
        let bytes = br#"{"host": 7}"#;
        let (status, message) =
            take(unsafe { vb_parse(bytes.as_ptr(), bytes.len(), std::ptr::null_mut()) });
        assert_eq!(status, VBStatus::Invalid);
        assert!(!message.is_empty());
        let (status, _) = take(unsafe { vb_check(std::ptr::null(), 0) });
        assert_eq!(status, VBStatus::Invalid);
    }

    #[test]
    fn a_clip_encodes_as_ogg_opus_and_a_bad_configuration_streams_nothing() {
        let samples = vec![0.0f32; 16_000];
        let bytes = unsafe { vb_ogg_opus(samples.as_ptr(), samples.len()) };
        let ogg = unsafe { std::slice::from_raw_parts(bytes.data, bytes.length) };
        assert!(ogg.starts_with(b"OggS"));
        unsafe { vb_bytes_free(bytes) };
        let none = unsafe { vb_ogg_opus(std::ptr::null(), 0) };
        assert!(none.data.is_null());
        let options = VBOptions::from(Options::default());
        assert!(unsafe { vb_session_start(b"{}".as_ptr(), 2, options) }.is_null());
    }

    #[test]
    fn a_cancelled_registration_reports_without_waiting_for_the_network() {
        let cancel = vb_canceller_new();
        unsafe { vb_canceller_cancel(cancel) };
        let (status, _) = take(unsafe { vb_register(cancel) });
        assert_ne!(status, VBStatus::Ok);
        unsafe { vb_canceller_free(cancel) };
    }
}
