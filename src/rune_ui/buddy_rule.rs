//! A non-activating review beside the dictation HUD. No selection, typing,
//! or second model request is needed to confirm the exact proposed change.
use std::sync::OnceLock;
use std::time::Duration;

use rune::{Align, Anim, Cx, El, OverlayHandle, OverlaySpec, ScreenEdge, col, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use super::Ui;
use super::controls::{CAPSULE, METRICS, ModalWidth, Paint, PushSize};
use super::lists::remove_button;
use super::live_text::{self, Place};
use crate::desktop::i18n::{tr, tr_fill};
use crate::dictation::gpt::buddy::{Change, rules};

const WIDTH: f32 = ModalWidth::Medium.px();
const HEIGHT: f32 = 172.0;
const REPLACE_HEIGHT: f32 = 268.0;
static OVERLAY: OnceLock<(OverlayHandle<Review>, Place)> = OnceLock::new();

#[derive(Default)]
struct Review {
    change: Option<Change>,
}

pub(crate) fn install<S: 'static>(app: &mut rune::App<S>, place: Place) {
    let overlay = app.overlay(
        OverlaySpec::new("Buddy rules", (WIDTH, HEIGHT), view)
            .edge(ScreenEdge::Top)
            .align(Align::Center)
            .interactive(true),
        Review::default(),
    );
    let _ = OVERLAY.set((overlay, place));
}

pub(crate) fn show(change: Change) {
    let Some((overlay, place)) = OVERLAY.get() else {
        return;
    };
    if !crate::dictation::gpt::buddy_on() {
        return;
    }
    let height = if change.previous().is_some() && change.proposed().is_some() {
        REPLACE_HEIGHT
    } else {
        HEIGHT
    };
    overlay.update(move |review, tx| {
        review.change = Some(change);
        tx.instant();
        overlay.resize((WIDTH, height));
        overlay.set_placement(Some(super::dictation_failed::placement(
            place(),
            WIDTH,
            height,
        )));
        overlay.show();
    });
}

pub(crate) fn dismiss() {
    let Some((overlay, _)) = OVERLAY.get() else {
        return;
    };
    overlay.update(move |review, _| {
        if review.change.take().is_some() {
            overlay.hide();
        }
    });
}

fn finish(review: &mut Review, save: bool) {
    let Some(change) = review.change.take() else {
        return;
    };
    if let Some((overlay, _)) = OVERLAY.get() {
        overlay.hide();
    }
    if !save {
        return;
    }
    let message = match change.confirm() {
        Ok(()) if change.proposed().is_none() => "Rule removed",
        Ok(()) => "Rule saved",
        Err(message) => message,
    };
    live_text::show_notice(tr(message).to_owned(), Duration::from_secs(4));
}

fn view(review: &Review, cx: &mut Cx<Review>) -> El {
    let p = Paint::new(cx.system_dark(), cx.env().scale);
    let root = col()
        .key("buddy-review")
        .w_full()
        .h_full()
        .px(CAPSULE.window_inset)
        .py(CAPSULE.window_inset)
        .center_y()
        .hover_motion_within(Anim::INSTANT, Anim::INSTANT);
    let Some(change) = &review.change else {
        return root;
    };
    let (title, confirm, variant) = match (change.previous(), change.proposed()) {
        (_, None) => ("Forget this rule?", "Remove", ButtonVariant::Danger),
        (None, _) => ("Remember this rule?", "Save", ButtonVariant::Contrast),
        _ => ("Replace this rule?", "Replace", ButtonVariant::Contrast),
    };
    let panel = col()
        .key("review")
        .role("dialog")
        .label(tr(title))
        .w_full()
        .radius(CAPSULE.radius)
        .fill(p.k.c.bg_base)
        .border(p.hair, p.k.c.border_base)
        .px(CAPSULE.text_rail())
        .py(12.0)
        .gap(8.0)
        .child(
            text(tr(title))
                .key("title")
                .font(p.strong())
                .color(p.text()),
        )
        .children(change.previous().map(|rule| {
            text(rule.to_owned())
                .key("old")
                .wrap()
                .wrap_anywhere()
                .font(p.description())
                .color(if change.proposed().is_some() {
                    p.muted()
                } else {
                    p.text()
                })
        }))
        .children(change.proposed().map(|rule| {
            text(rule.to_owned())
                .key("new")
                .wrap()
                .wrap_anywhere()
                .font(p.description())
                .color(p.text())
        }))
        .child(
            row()
                .key("actions")
                .gap(8.0)
                .justify_end()
                .child(
                    Button::new(tr("Cancel"))
                        .variant(ButtonVariant::Neutral)
                        .on_press(|review: &mut Review| finish(review, false))
                        .build_push(p.k)
                        .key("cancel"),
                )
                .child(
                    Button::new(tr(confirm))
                        .variant(variant)
                        .on_press(|review: &mut Review| finish(review, true))
                        .build_push(p.k)
                        .key("confirm"),
                ),
        );
    root.child(panel)
}

pub(super) fn poll(ui: &mut Ui) -> bool {
    if !ui.live() || !super::gpt::options_open(ui) || !ui.settings.gpt.buddy {
        return false;
    }
    let current = rules();
    if ui.gpt.rules.as_ref() == Some(&current) {
        return false;
    }
    ui.gpt.rules = Some(current);
    true
}

/// The saved rules as rows of the Buddy card in GPT's options, under its switch:
/// each removable at once, or the example and setup notes while there are none.
pub(super) fn rows(ui: &Ui, p: Paint) -> Vec<El> {
    let mut rows = Vec::new();
    if !super::gpt::in_effect(ui) {
        rows.push(note(
            p,
            "setup",
            tr("Choose GPT in General → Speech to use Buddy rules."),
            p.muted(),
        ));
    }
    let saved = match &ui.gpt.rules {
        Some(Ok(saved)) if !saved.is_empty() => saved,
        Some(Err(message)) => {
            rows.push(note(p, "error", tr(message), p.danger()));
            return rows;
        }
        _ => {
            rows.push(note(
                p,
                "example",
                tr("“Buddy, remember to write it in English when I end with ‘in English’.”"),
                p.muted(),
            ));
            return rows;
        }
    };
    rows.extend(saved.iter().enumerate().map(|(i, rule)| {
        row()
            .key(format!("buddy-rule-{i}"))
            .min_h(METRICS.row_h)
            .px(METRICS.row_px)
            .py(6.0)
            .gap(12.0)
            .center_y()
            .child(
                text(rule.clone())
                    .key("rule")
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap()
                    .wrap_anywhere()
                    .font(p.k.ty.ui)
                    .color(p.text()),
            )
            .child(
                remove_button(p, ControlSize::Small, move |ui| remove(ui, i))
                    .label(tr_fill("Remove rule {}", &(i + 1).to_string())),
            )
    }));
    rows
}

/// A line of the card that only informs: the example, setup, or an error.
fn note(p: Paint, key: &str, copy: &str, color: rune::Color) -> El {
    row()
        .key(key)
        .min_h(METRICS.row_h)
        .px(METRICS.row_px)
        .py(8.0)
        .center_y()
        .child(
            text(copy)
                .key("copy")
                .grow(1.0)
                .min_w(0.0)
                .wrap()
                .font(p.description())
                .color(color),
        )
}

/// A rule removed in the window: the click is the confirmation.
fn remove(ui: &mut Ui, index: usize) {
    let Some(Ok(saved)) = &ui.gpt.rules else {
        return;
    };
    if index >= saved.len() {
        return;
    }
    let removed = Change::remove(saved.clone(), index).confirm();
    ui.gpt.rules = Some(removed.and_then(|()| rules()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rune_ui::offscreen;

    fn runtime(dark: bool) -> rune::Runtime<Review> {
        let state = Review {
            change: Some(Change::remove(
                vec!["用「写成英文」收尾时，把前面的话翻成地道的英文，只保留译文。".to_owned()],
                0,
            )),
        };
        offscreen::runtime(
            state,
            view,
            (WIDTH, HEIGHT),
            rune::Env {
                system_dark: dark,
                scale: 2.0,
            },
            rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES),
        )
    }

    #[test]
    fn cancelling_a_removal_drops_the_proposal() {
        let mut rt = runtime(false);
        rt.frame(0.0);
        let (x, y) = rt.find("cancel").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert!(rt.state.change.is_none());
    }

    #[test]
    #[ignore = "set HEX_LIVE_TEXT_SNAPS to a folder to inspect the HUD"]
    fn snapshots() {
        let folder = std::path::PathBuf::from(std::env::var("HEX_LIVE_TEXT_SNAPS").unwrap());
        let gpu = rune::render::Gpu::try_new(rune::render::Gpu::instance(), None).unwrap();
        let (w, h) = ((WIDTH * 2.0) as u32, (HEIGHT * 2.0) as u32);
        for dark in [false, true] {
            let image = offscreen::draw(&gpu, &mut runtime(dark), w, h);
            let theme = if dark { "dark" } else { "light" };
            rune::render::write_png(&folder.join(format!("review-{theme}.png")), w, h, &image)
                .unwrap();
        }
    }
}
