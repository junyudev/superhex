//! GPT's service tier and what its dictations cost: a card in GPT's options
//! and a fact in a History entry.
use rune::{El, text};

use super::Ui;
use super::controls::{Paint, card, described_row, segmented};
use crate::desktop::i18n::{tr, tr_named};
use crate::dictation::backend::GptServiceTier;
#[cfg(target_os = "macos")]
use crate::dictation::gpt::usage::{self, Totals};

/// Follows the usage ledger while GPT's options are open, so a dictation
/// made meanwhile counts. Scenes set their own figures and never read it.
pub(super) fn poll(ui: &mut Ui) -> bool {
    #[cfg(target_os = "macos")]
    {
        if !ui.live() || !super::gpt::options_open(ui) {
            return false;
        }
        let now = crate::desktop::events::now_ms();
        let model = &ui.settings.gpt.model;
        let spent = Some([usage::totals(model, 1, now), usage::totals(model, 7, now)]);
        if spent == ui.gpt.usage {
            return false;
        }
        ui.gpt.usage = spent;
        true
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = ui;
        false
    }
}

/// The service tier, then today's and the last seven days' tokens on this model.
pub(super) fn card_for(ui: &Ui, p: Paint) -> El {
    #[allow(unused_mut)]
    let mut rows = vec![tier_row(ui, p)];
    #[cfg(target_os = "macos")]
    if let Some([today, week]) = ui.gpt.usage {
        rows.push(totals_row(p, "gpt-usage-today", tr("Today"), today));
        rows.push(totals_row(p, "gpt-usage-week", tr("Last 7 days"), week));
    }
    card(p, "gpt-service", rows)
}

fn tier_row(ui: &Ui, p: Paint) -> El {
    let tiers = GptServiceTier::ALL;
    let selected = tiers
        .iter()
        .position(|tier| *tier == ui.settings.gpt.service_tier)
        .unwrap_or_default();
    described_row(
        p,
        "gpt-service-tier",
        tr("Service tier"),
        Some((
            tr("Fast answers about twice as quickly and uses more of your ChatGPT plan.").into(),
            p.muted(),
        )),
        segmented(
            p,
            "gpt-service-tier-choice",
            &[tr("Fast"), tr("Standard")],
            selected,
            move |ui, index| {
                ui.update(|settings| settings.gpt.service_tier = tiers[index]);
            },
        ),
    )
}

#[cfg(target_os = "macos")]
fn totals_row(p: Paint, key: &str, title: &str, totals: Totals) -> El {
    let tokens = compact(totals.tokens);
    let summary = if totals.requests == 1 {
        tr_named("{tokens} tokens · 1 dictation", &[("tokens", &tokens)])
    } else {
        tr_named(
            "{tokens} tokens · {count} dictations",
            &[("tokens", &tokens), ("count", &totals.requests.to_string())],
        )
    };
    described_row(
        p,
        key,
        title,
        None,
        text(summary)
            .key("value")
            .font(p.description())
            .color(p.muted()),
    )
}

/// A History entry's GPT request: its tokens and the tier it asked for.
pub(super) fn history_fact(ui: &Ui, id: u64) -> Option<(&'static str, String, Option<String>)> {
    #[cfg(target_os = "macos")]
    {
        // Fixture entries never show the person's own usage.
        if !ui.live() {
            return None;
        }
        let usage = usage::for_entry(id)?;
        let tier = tr(if usage.fast { "Fast" } else { "Standard" });
        Some((
            tr("GPT usage"),
            tr_named(
                "{tokens} tokens · {tier}",
                &[("tokens", &grouped(usage.total())), ("tier", tier)],
            ),
            Some(tr_named(
                "{input} input ({cached} cached) · {output} output ({reasoning} reasoning)",
                &[
                    ("input", &grouped(usage.input)),
                    ("cached", &grouped(usage.cached)),
                    ("output", &grouped(usage.output)),
                    ("reasoning", &grouped(usage.reasoning)),
                ],
            )),
        ))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (ui, id);
        None
    }
}

/// 1234 reads `1,234`.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Short counts for totals: `9,876`, `12.3K`, `4.56M`.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn compact(value: u64) -> String {
    match value {
        0..10_000 => grouped(value),
        10_000..1_000_000 => format!("{:.1}K", value as f64 / 1_000.0),
        _ => format!("{:.2}M", value as f64 / 1_000_000.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_counts_read_at_a_glance() {
        assert_eq!(grouped(148), "148");
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(compact(9_876), "9,876");
        assert_eq!(compact(12_345), "12.3K");
        assert_eq!(compact(4_560_000), "4.56M");
    }
}
