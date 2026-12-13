//! What GPT dictation spends: each request's tokens and the service tier it
//! asked for, kept privately in `gpt-usage.json` beside History for 90 days.
//! No text, only counts. A History entry shows its own request; GPT's options
//! show today and the last seven days.
use std::cell::Cell;
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

const FILE: &str = "gpt-usage.json";
const KEEP_DAYS: i64 = 90;
const MAX_REQUESTS: usize = 20_000;

/// One request's tokens, as the Responses API reports them.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Usage {
    pub input: u64,
    pub cached: u64,
    pub output: u64,
    pub reasoning: u64,
    /// Asked for the priority tier. The service reports `default` either way,
    /// so this is what VoiceBuddy requested.
    pub fast: bool,
}

impl Usage {
    /// The `usage` of a completed response.
    pub(crate) fn parse(usage: &serde_json::Value, fast: bool) -> Option<Self> {
        let count = |value: &serde_json::Value| value.as_u64().unwrap_or_default();
        Some(Self {
            input: usage["input_tokens"].as_u64()?,
            output: usage["output_tokens"].as_u64()?,
            cached: count(&usage["input_tokens_details"]["cached_tokens"]),
            reasoning: count(&usage["output_tokens_details"]["reasoning_tokens"]),
            fast,
        })
    }

    pub(crate) fn total(&self) -> u64 {
        self.input + self.output
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Request {
    at_ms: u64,
    /// The local calendar day it was made on ([`crate::history::stats::local_day`]).
    day: i64,
    /// The History entry it wrote, if one was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    history: Option<u64>,
    model: String,
    #[serde(flatten)]
    usage: Usage,
}

#[derive(Default, Deserialize, Serialize)]
struct Ledger {
    requests: Vec<Request>,
}

/// Requests and tokens over a span of days.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct Totals {
    pub requests: u64,
    pub tokens: u64,
}

thread_local! {
    static ANSWERED: Cell<Option<Usage>> = const { Cell::new(None) };
}

/// GPT just answered on this thread: the dictation job that asked takes it
/// once its transcript is in ([`take`]).
pub(super) fn note(usage: Usage) {
    ANSWERED.set(Some(usage));
}

/// The usage of the GPT request this thread made for the job it is running.
pub(crate) fn take() -> Option<Usage> {
    ANSWERED.take()
}

fn ledger() -> MutexGuard<'static, Option<Ledger>> {
    static LEDGER: Mutex<Option<Ledger>> = Mutex::new(None);
    let mut ledger = LEDGER.lock().unwrap_or_else(|error| error.into_inner());
    if ledger.is_none() {
        *ledger = Some(load());
    }
    ledger
}

fn load() -> Ledger {
    crate::app_paths::support_dir()
        .ok()
        .and_then(|dir| std::fs::read(dir.join(FILE)).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Records a finished request, linked to the History entry it wrote.
pub(crate) fn record(usage: Usage, history: Option<u64>, model: &str, now_ms: u64) {
    let today = crate::history::stats::local_day(now_ms);
    let mut guard = ledger();
    let Some(ledger) = guard.as_mut() else {
        return;
    };
    ledger.requests.push(Request {
        at_ms: now_ms,
        day: today,
        history,
        model: model.to_owned(),
        usage,
    });
    ledger
        .requests
        .retain(|request| request.day > today - KEEP_DAYS);
    let excess = ledger.requests.len().saturating_sub(MAX_REQUESTS);
    ledger.requests.drain(..excess);
    let Ok(bytes) = serde_json::to_vec(ledger) else {
        return;
    };
    drop(guard);
    let Ok(dir) = crate::app_paths::support_dir() else {
        return;
    };
    if let Err(error) = crate::durable::write_private_unlinked(&dir.join(FILE), &bytes) {
        tracing::warn!(%error, "could not save GPT usage");
    }
}

/// The request that wrote a History entry.
pub(crate) fn for_entry(id: u64) -> Option<Usage> {
    ledger()
        .as_ref()?
        .requests
        .iter()
        .rev()
        .find(|request| request.history == Some(id))
        .map(|request| request.usage)
}

/// `model`'s requests and tokens over the last `days` local days, today included.
pub(crate) fn totals(model: &str, days: i64, now_ms: u64) -> Totals {
    let since = crate::history::stats::local_day(now_ms) - days + 1;
    let guard = ledger();
    let requests = guard
        .as_ref()
        .map_or(&[][..], |ledger| &ledger.requests[..]);
    requests
        .iter()
        .filter(|request| request.day >= since && request.model == model)
        .fold(Totals::default(), |totals, request| Totals {
            requests: totals.requests + 1,
            tokens: totals.tokens + request.usage.total(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_completed_response_reports_its_tokens() {
        let usage = serde_json::json!({
            "input_tokens": 131,
            "input_tokens_details": {"cached_tokens": 64},
            "output_tokens": 17,
            "output_tokens_details": {"reasoning_tokens": 3},
            "total_tokens": 148
        });
        let parsed = Usage::parse(&usage, true).unwrap();
        assert_eq!(
            parsed,
            Usage {
                input: 131,
                cached: 64,
                output: 17,
                reasoning: 3,
                fast: true
            }
        );
        assert_eq!(parsed.total(), 148);
        assert_eq!(Usage::parse(&serde_json::json!({}), false), None);
    }
}
