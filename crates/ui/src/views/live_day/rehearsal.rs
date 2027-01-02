//! The rehearsal (ADR-0479): the show as it will be, only recorded. Nothing
//! here can start a stream; one that starts elsewhere shows as on the air.

use std::sync::Arc;

use gpui::{div, prelude::*, AnyElement, Context, Div, FontWeight, Role, Window};
use openrecord_application::ports::live::LiveStatus;
use openrecord_application::ports::recorder::{Recorder, RecorderError, RecorderStatus};

use super::{bar, LiveDayView, Said, Tall};
use crate::components::{ButtonKind, StatusTone};
use crate::locale::{say, Key};
use crate::services::UiServices;
use crate::theme::Palette;
use crate::tokens::{font_size, px, spacing};
use crate::views::settings::{note, settings_panel};

/// Whether a recording runs, or is about to.
pub(super) fn records(recorder: &dyn Recorder) -> bool {
    matches!(
        recorder.status(),
        RecorderStatus::Starting | RecorderStatus::Recording { .. }
    )
}

impl LiveDayView {
    /// Whether the page shows a rehearsal: the stream comes first.
    pub(super) const fn rehearses(&self) -> bool {
        self.rehearsal
            && matches!(
                self.status,
                LiveStatus::Ready { .. } | LiveStatus::Unavailable { .. }
            )
    }

    /// What the recorder does, as last read. A rehearsal whose recording
    /// stopped by itself, on a full disk or from Production, is over.
    pub(super) fn take_recording(&mut self, records: bool, cx: &mut Context<'_, Self>) {
        if self.rehearsal && !self.busy && !records {
            self.rehearsal = false;
            self.said = Some(Said::Words(Key::LiveDayRehearsalStopped));
            cx.notify();
        }
    }

    fn rehearse(&mut self, cx: &mut Context<'_, Self>) {
        self.record(true, cx);
    }

    fn end_rehearsal(&mut self, cx: &mut Context<'_, Self>) {
        self.record(false, cx);
    }

    /// Start the recording of a rehearsal, or end it, off the interface's
    /// thread.
    fn record(&mut self, starts: bool, cx: &mut Context<'_, Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.said = None;
        let recorder = Arc::clone(&cx.global::<UiServices>().recorder);
        cx.spawn(async move |view, cx| {
            let done = cx.background_executor();
            let done = done.spawn(async move {
                let said = if starts {
                    recorder.start().err().map(failed)
                } else {
                    Some(recorder.stop().map_or_else(failed, |file| {
                        let name = file.path.file_name().unwrap_or_default();
                        Said::Kept(name.to_string_lossy().into_owned())
                    }))
                };
                (said, records(recorder.as_ref()))
            });
            let (said, records) = done.await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                // A recording that was running already is no rehearsal.
                view.rehearsal = records && (view.rehearsal || said.is_none());
                view.said = said;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The button that starts a rehearsal, under the one that goes live.
    pub(super) fn rehearse_bar(
        &self,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let press = Tall {
            id: "live-day-rehearse",
            label: Key::LiveDayRehearse,
            kind: ButtonKind::Secondary,
            disabled: self.busy,
        };
        let focus = &self.stops.rehearse;
        let press = Self::tall(&press, focus, palette, window, cx, Self::rehearse);
        div()
            .flex()
            .flex_col()
            .gap(px(spacing::S))
            .child(bar().child(press))
            .child(note(say(Key::LiveDayRehearseNote), palette))
    }

    /// What takes the place of the stream during a rehearsal: that it is
    /// one, in large letters, and the button that ends it.
    pub(super) fn rehearsal_panel(
        &self,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let press = Tall {
            id: "live-day-rehearsal-end",
            label: Key::LiveDayRehearsalEnd,
            kind: ButtonKind::Primary,
            disabled: self.busy,
        };
        let focus = &self.stops.rehearse;
        let press = Self::tall(&press, focus, palette, window, cx, Self::end_rehearsal);
        settings_panel(palette)
            .child(banner(palette))
            .child(note(say(Key::LiveDayRehearsalNote), palette))
            .child(bar().child(press))
    }
}

#[allow(clippy::needless_pass_by_value)] // given to `map`
fn failed(error: RecorderError) -> Said {
    tracing::info!(%error, "live tab: the rehearsal did not start or end");
    Said::Failed(error.to_string())
}

fn banner(palette: &Palette) -> AnyElement {
    let words = say(Key::LiveDayRehearsal);
    let color = StatusTone::Warning.color(palette);
    div()
        .id("live-day-rehearsal")
        .role(Role::Status)
        .aria_label(words)
        .debug_selector(|| "live-day-rehearsal".to_owned())
        .w_full()
        .flex()
        .justify_center()
        .py(px(spacing::M))
        .border_2()
        .border_color(color)
        .text_color(color)
        .text_size(px(font_size::TITLE * 2.0))
        .font_weight(FontWeight::BOLD)
        .child(words)
        .into_any_element()
}
