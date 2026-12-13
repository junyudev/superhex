//! One transcription request to the Codex service: the clip as Ogg Opus in a
//! Responses API request, its answer streamed back as server-sent events.
//! The request runs on its own thread, so cancellation and the deadline
//! return at once; an abandoned request finishes or times out by itself.
use std::io::{BufRead, BufReader};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::Failed;
use super::account::Credentials;
use crate::dictation::backend::FailureReason;

const URL: &str = "https://chatgpt.com/backend-api/codex/responses";
/// The streamed answer: a transcript plus the service's event framing.
const MAX_RESPONSE_BYTES: u64 = 8 * 1024 * 1024;
/// How much of an error body is read for the log.
const MAX_ERROR_BYTES: u64 = 16 * 1024;

pub(super) struct Request {
    pub model: String,
    pub instructions: String,
    pub samples_16k: Vec<f32>,
    pub structured: bool,
    pub tier: crate::dictation::backend::GptServiceTier,
}

/// The finished transcript and what it cost, when the service said.
#[derive(Debug)]
pub(super) struct Reply {
    pub text: String,
    pub usage: Option<super::usage::Usage>,
}

enum Message {
    Text(String),
    Done(Result<Reply, Failed>),
}

/// Sends `request` and waits for its transcript, calling `on_text` with the
/// text so far as it streams in.
pub(super) fn send(
    credentials: Credentials,
    request: Request,
    deadline: Duration,
    cancelled: impl Fn() -> bool,
    mut on_text: impl FnMut(&str),
) -> Result<Reply, Failed> {
    let structured = request.structured;
    let started = Instant::now();
    let (sender, receiver) = mpsc::channel();
    std::thread::Builder::new()
        .name("gpt-dictation".into())
        .spawn(move || {
            let streamed = sender.clone();
            let result = exchange(&credentials, &request, deadline, |text| {
                let words = if structured {
                    super::buddy::preview(text)
                } else {
                    Some(text.to_owned())
                };
                if let Some(words) = words {
                    let _ = streamed.send(Message::Text(words));
                }
            });
            let _ = sender.send(Message::Done(result));
        })
        .map_err(|_| failed(FailureReason::Service, String::new()))?;
    let mut heard = String::new();
    loop {
        if cancelled() {
            return Err(failed(FailureReason::Service, heard));
        }
        let Some(left) = deadline.checked_sub(started.elapsed()) else {
            return Err(failed(FailureReason::TimedOut, heard));
        };
        match receiver.recv_timeout(left.min(Duration::from_millis(50))) {
            Ok(Message::Text(text)) => {
                on_text(&text);
                // Only a completed Buddy response can be pasted, never a
                // partial edit via the retry capsule’s “Paste heard text”.
                if !structured {
                    heard = text;
                }
            }
            Ok(Message::Done(result)) => {
                return result.map_err(|mut failure| {
                    if failure.heard.is_empty() {
                        failure.heard = heard;
                    }
                    failure
                });
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err(failed(FailureReason::Service, heard));
            }
        }
    }
}

fn failed(reason: FailureReason, heard: String) -> Failed {
    Failed { reason, heard }
}

fn exchange(
    credentials: &Credentials,
    request: &Request,
    deadline: Duration,
    on_text: impl FnMut(&str),
) -> Result<Reply, Failed> {
    let started = Instant::now();
    let audio = voice_buddy::ogg::encode(&request.samples_16k).map_err(|error| {
        tracing::warn!(%error, "could not encode the clip for GPT");
        failed(FailureReason::Service, String::new())
    })?;
    let audio_bytes = audio.len();
    let body = body(request, &audio);
    let agent = crate::net::agent(URL, |config| {
        config
            .http_status_as_error(false)
            .timeout_global(Some(deadline))
    });
    let invalid = |_| failed(FailureReason::Service, String::new());
    let http = ureq::http::Request::post(URL)
        .header(
            "Authorization",
            format!("Bearer {}", credentials.access_token),
        )
        .header("chatgpt-account-id", &credentials.account_id)
        .header("OpenAI-Beta", "responses=experimental")
        .header("originator", "voicebuddy")
        .header("Content-Type", "application/json")
        .header("Accept", "text/event-stream")
        .body(body)
        .map_err(invalid)?;
    let response = agent.run(http).map_err(|error| {
        tracing::warn!(reason = %crate::net::reason(&error), "GPT dictation request failed");
        failed(network_reason(&error), String::new())
    })?;
    let status = response.status().as_u16();
    if status != 200 {
        let detail = response
            .into_body()
            .into_with_config()
            .limit(MAX_ERROR_BYTES)
            .read_to_string()
            .unwrap_or_default();
        if request.structured {
            tracing::warn!(status, "Buddy dictation was refused");
        } else {
            tracing::warn!(status, detail = %error_detail(&detail), "GPT dictation was refused");
        }
        return Err(failed(status_reason(status), String::new()));
    }
    let reader = BufReader::new(
        response
            .into_body()
            .into_with_config()
            .limit(MAX_RESPONSE_BYTES)
            .reader(),
    );
    let fast = request.tier == crate::dictation::backend::GptServiceTier::Fast;
    let result = read_events(reader, fast, on_text);
    tracing::info!(
        audio_bytes,
        elapsed_ms = started.elapsed().as_millis() as u64,
        ok = result.is_ok(),
        "GPT dictation answered"
    );
    result
}

/// The Responses API request: the instructions, then the clip as the one
/// user message, in the data URL the API takes for audio. The Fast (priority)
/// tier answers sooner, which a dictation waiting to paste needs; Standard
/// asks for none. Nothing is stored on the service's side.
fn body(request: &Request, ogg: &[u8]) -> Vec<u8> {
    use base64::Engine;
    let audio = format!(
        "data:audio/ogg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(ogg)
    );
    let mut body = serde_json::json!({
        "model": request.model,
        "instructions": request.instructions,
        "input": [{
            "type": "message",
            "role": "user",
            "content": [{"type": "input_audio", "audio_url": audio}],
        }],
        "reasoning": {"effort": "low"},
        "service_tier": request.tier.request_value(),
        "stream": true,
        "store": false,
    });
    if request.structured {
        body["text"] = serde_json::json!({"format": super::buddy::format()});
    }
    serde_json::to_vec(&body).unwrap_or_default()
}

fn network_reason(error: &ureq::Error) -> FailureReason {
    match error {
        ureq::Error::Timeout(_) => FailureReason::TimedOut,
        _ => FailureReason::Connection,
    }
}

/// 401 and 403 mean the sign-in was refused: Codex must sign in again.
fn status_reason(status: u16) -> FailureReason {
    match status {
        401 | 403 => FailureReason::Rejected,
        _ => FailureReason::Service,
    }
}

/// The service's own error message, never dictated text: an error body
/// carries only the reason.
fn error_detail(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|value| {
            let error = value.get("error").unwrap_or(&value);
            error
                .get("message")
                .or_else(|| error.get("detail"))
                .and_then(|message| message.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| body.chars().take(200).collect())
}

/// Reads the event stream until the response completes. Text deltas build the
/// transcript; a failed or incomplete response is a service failure.
fn read_events(
    reader: impl BufRead,
    fast: bool,
    mut on_text: impl FnMut(&str),
) -> Result<Reply, Failed> {
    let mut transcript = String::new();
    let mut done: Option<String> = None;
    for line in reader.lines() {
        let line = line.map_err(|_| failed(FailureReason::Connection, String::new()))?;
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        let Ok(event) = serde_json::from_str::<serde_json::Value>(data) else {
            continue;
        };
        match event["type"].as_str().unwrap_or_default() {
            "response.output_text.delta" => {
                transcript.push_str(event["delta"].as_str().unwrap_or_default());
                on_text(&transcript);
            }
            "response.output_text.done" => {
                done = event["text"].as_str().map(str::to_owned);
            }
            "response.completed" => {
                return Ok(Reply {
                    text: done.unwrap_or(transcript).trim().to_owned(),
                    usage: super::usage::Usage::parse(&event["response"]["usage"], fast),
                });
            }
            kind @ ("response.failed" | "response.incomplete" | "error") => {
                tracing::warn!(kind, "GPT dictation stopped");
                return Err(failed(FailureReason::Service, String::new()));
            }
            _ => {}
        }
    }
    Err(failed(FailureReason::Connection, String::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::Cursor;

    fn stream(events: &[serde_json::Value]) -> Cursor<Vec<u8>> {
        let text: String = events
            .iter()
            .map(|event| {
                format!(
                    "event: {}\ndata: {event}\n\n",
                    event["type"].as_str().unwrap()
                )
            })
            .collect();
        Cursor::new(text.into_bytes())
    }

    #[test]
    fn deltas_build_the_transcript_until_the_response_completes() {
        let mut seen = Vec::new();
        let result = read_events(
            stream(&[
                serde_json::json!({"type": "response.created"}),
                serde_json::json!({"type": "response.output_text.delta", "delta": "你好，"}),
                serde_json::json!({"type": "response.output_text.delta", "delta": "Codex。\n"}),
                serde_json::json!({"type": "response.completed", "response": {
                    "usage": {"input_tokens": 131, "output_tokens": 17}
                }}),
            ]),
            true,
            |text| seen.push(text.to_owned()),
        );
        let reply = result.unwrap();
        assert_eq!(reply.text, "你好，Codex。");
        assert_eq!(
            reply.usage.map(|usage| (usage.total(), usage.fast)),
            Some((148, true))
        );
        assert_eq!(seen, ["你好，", "你好，Codex。\n"]);
    }

    #[test]
    fn the_final_text_wins_over_the_deltas() {
        let result = read_events(
            stream(&[
                serde_json::json!({"type": "response.output_text.delta", "delta": "draft"}),
                serde_json::json!({"type": "response.output_text.done", "text": "final"}),
                serde_json::json!({"type": "response.completed", "response": {}}),
            ]),
            false,
            |_| {},
        );
        let reply = result.unwrap();
        assert_eq!(reply.text, "final");
        assert_eq!(reply.usage, None);
    }

    #[test]
    fn a_failed_or_cut_off_response_is_a_failure() {
        let failed = read_events(
            stream(&[serde_json::json!({
                "type": "response.failed",
                "response": {"error": {"message": "usage limit reached"}},
            })]),
            false,
            |_| {},
        );
        assert_eq!(failed.unwrap_err().reason, FailureReason::Service);
        let cut = read_events(
            stream(&[serde_json::json!({"type": "response.output_text.delta", "delta": "half"})]),
            false,
            |_| {},
        );
        assert_eq!(cut.unwrap_err().reason, FailureReason::Connection);
    }

    #[test]
    fn a_refused_sign_in_needs_codex_and_other_statuses_are_service_failures() {
        assert_eq!(status_reason(401), FailureReason::Rejected);
        assert_eq!(status_reason(403), FailureReason::Rejected);
        assert_eq!(status_reason(429), FailureReason::Service);
        assert_eq!(
            error_detail(r#"{"error":{"message":"Unsupported value"}}"#),
            "Unsupported value"
        );
        assert_eq!(error_detail(r#"{"detail":"Unauthorized"}"#), "Unauthorized");
    }

    #[test]
    fn the_request_carries_the_clip_as_ogg_at_its_tier_and_stores_nothing() {
        use crate::dictation::backend::GptServiceTier;
        let mut request = Request {
            model: "gpt-6.3-astra".into(),
            instructions: "Transcribe.".into(),
            samples_16k: vec![0.0; 1_600],
            structured: false,
            tier: GptServiceTier::Fast,
        };
        let ogg = voice_buddy::ogg::encode(&request.samples_16k).unwrap();
        let fast: serde_json::Value = serde_json::from_slice(&body(&request, &ogg)).unwrap();
        assert_eq!(fast["model"], "gpt-6.3-astra");
        assert_eq!(fast["service_tier"], "priority");
        assert_eq!(fast["store"], false);
        assert_eq!(fast["stream"], true);
        let audio = fast["input"][0]["content"][0]["audio_url"]
            .as_str()
            .unwrap();
        // "OggS", base64-encoded.
        assert!(audio.starts_with("data:audio/ogg;base64,T2dnUw"));
        request.tier = GptServiceTier::Standard;
        let standard: serde_json::Value = serde_json::from_slice(&body(&request, &ogg)).unwrap();
        assert_eq!(standard["service_tier"], "default");
    }
}
