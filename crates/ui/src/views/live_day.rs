//! The Live tab (ADR-0477): what the day of a stream needs and nothing
//! else, in large buttons. Check, go live, take a break, end.
//!
//! It reads and drives what the Production tab does, so either can be used.
//! Ending asks first; a break does not, as every second of it counts.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    div, prelude::*, AnyElement, ClickEvent, Context, Div, FocusHandle, Render, Role, Task, Window,
};
use openrecord_application::ports::instant_delay::DelayedStop;
use openrecord_application::ports::live::upload::UploadWarning;
use openrecord_application::ports::live::{GoLive, LiveError, LiveStatus, NOT_DELAYED};
use openrecord_application::services::stream_break::{BreakDone, StreamBreak};

use self::rehearsal::records;
use super::automation::{found, Ready};
use super::marketplace::from_control_to_control;
use super::production::upload_warning_text;
use super::settings::{note, section_title, settings_panel};
use crate::components::{button, focus_ring, status_pill, ButtonKind, StatusTone};
use crate::locale::{self, say, say_with, service_words, text, Key, Language};
use crate::services::UiServices;
use crate::theme::{Appearance, Palette};
use crate::tokens::{font_size, px, radius, spacing};

mod rehearsal;

/// How often the stream's state is read while the tab is shown.
const POLL: Duration = Duration::from_millis(500);
/// Widest the page gets.
const PAGE: f32 = 760.0;
/// Height of its buttons: found without looking for them.
const TALL: f32 = 64.0;

/// A large button.
struct Tall {
    id: &'static str,
    label: Key,
    kind: ButtonKind,
    disabled: bool,
}

/// What the page says of the last press.
#[derive(Debug, Clone)]
enum Said {
    Words(Key),
    Upload(UploadWarning),
    /// A rehearsal was recorded, in the file of this name.
    Kept(String),
    /// A rehearsal did not start or end, for this reason.
    Failed(String),
}

/// How far the end of the stream is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    No,
    /// It is asked about.
    Asked,
    /// It was confirmed: a delay plays out.
    Plays,
}

/// The focus of each button, a Tab stop.
#[derive(Debug)]
struct Stops {
    check: FocusHandle,
    live: FocusHandle,
    keep: FocusHandle,
    pause: FocusHandle,
    rehearse: FocusHandle,
}

/// The Live tab.
#[derive(Debug)]
#[allow(clippy::struct_excessive_bools)] // each says one thing of the page
pub(super) struct LiveDayView {
    /// `None` where this build has no studio.
    pause: Option<Arc<StreamBreak>>,
    on_break: bool,
    status: LiveStatus,
    ready: Ready,
    said: Option<Said>,
    end: End,
    /// A start or an end runs.
    busy: bool,
    /// A break starts or ends.
    breaking: bool,
    /// What is recorded is a rehearsal begun here.
    rehearsal: bool,
    stops: Stops,
    /// Reads the stream's state while the tab is shown.
    follow: Option<Task<()>>,
}

impl LiveDayView {
    pub(super) fn new(cx: &mut Context<'_, Self>) -> Self {
        let pause = cx.try_global::<UiServices>().and_then(|services| {
            let studio = services.studio.shared(&services.scenes.service)?;
            let routing = services.audio.routing.clone();
            Some(Arc::new(StreamBreak::new(Arc::clone(studio), routing)))
        });
        let stop = || cx.focus_handle().tab_stop(true);
        Self {
            pause,
            on_break: false,
            status: LiveStatus::Ready { problem: None },
            ready: Ready::default(),
            said: None,
            end: End::No,
            busy: false,
            breaking: false,
            rehearsal: false,
            stops: Stops {
                check: stop(),
                live: stop(),
                keep: stop(),
                pause: stop(),
                rehearse: stop(),
            },
            follow: None,
        }
    }

    /// The tab was picked: follow the stream.
    pub(super) fn shown(&mut self, cx: &mut Context<'_, Self>) {
        let Some(services) = cx.try_global::<UiServices>() else {
            return;
        };
        let live = Arc::clone(&services.live);
        let recorder = Arc::clone(&services.recorder);
        self.follow = Some(cx.spawn(async move |view, cx| loop {
            // What is read before a rehearsal begins says nothing of it.
            let Ok(rehearsed) = view.update(cx, |view, _| view.rehearsal) else {
                return;
            };
            let (live, recorder) = (Arc::clone(&live), Arc::clone(&recorder));
            let read = cx.background_executor();
            let read = read.spawn(async move { (live.status(), records(recorder.as_ref())) });
            let (status, records) = read.await;
            let told = view.update(cx, |view, cx| {
                view.take_status(status, cx);
                view.take_recording(records || !rehearsed, cx);
            });
            if told.is_err() {
                return;
            }
            cx.background_executor().timer(POLL).await;
        }));
    }

    /// Another tab was picked.
    pub(super) fn leave(&mut self, cx: &mut Context<'_, Self>) {
        self.follow = None;
        self.keep_on(cx);
    }

    fn take_status(&mut self, status: LiveStatus, cx: &mut Context<'_, Self>) {
        if self.status != status {
            self.status = status;
            if !self.is_live() {
                self.end = End::No;
            }
            cx.notify();
        }
    }

    const fn is_live(&self) -> bool {
        matches!(self.status, LiveStatus::Live { .. })
    }

    fn check(&mut self, cx: &mut Context<'_, Self>) {
        let checks = cx.global::<UiServices>().automation.checks.clone();
        let Some(checks) = checks.filter(|_| !matches!(self.ready, Ready::Asked)) else {
            return;
        };
        self.ready = Ready::Asked;
        cx.spawn(async move |view, cx| {
            let report = cx.background_executor();
            let report = report.spawn(async move { checks.check() }).await;
            let _ = view.update(cx, |view, cx| {
                view.ready = Ready::Found(report);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Go live, unless the upload is short: that is said once, and the next
    /// press goes live all the same.
    fn go_live(&mut self, cx: &mut Context<'_, Self>) {
        let warned = matches!(self.said, Some(Said::Upload(_)));
        self.drive(cx, move |live| {
            if !warned {
                if let Some(warning) = live.upload_check().warning() {
                    return Some(Said::Upload(warning.clone()));
                }
            }
            log(live.start().map(drop));
            None
        });
    }

    /// Ask before the end. Once a delay plays out, it was answered: the
    /// next press cuts.
    fn ask_end(&mut self, cx: &mut Context<'_, Self>) {
        if self.end == End::Plays {
            self.end_now(cx);
        } else {
            self.end = End::Asked;
            cx.notify();
        }
    }

    fn keep_on(&mut self, cx: &mut Context<'_, Self>) {
        if self.end == End::Asked {
            self.end = End::No;
            cx.notify();
        }
    }

    /// End the stream. One behind a delay plays out what its viewers did
    /// not see; ended again meanwhile, it is cut.
    fn end_now(&mut self, cx: &mut Context<'_, Self>) {
        let cut = std::mem::replace(&mut self.end, End::Plays) == End::Plays;
        self.drive(cx, move |live| {
            let done = if cut {
                live.stop()
            } else {
                match live.stop_delayed(DelayedStop::Finish, None) {
                    Err(LiveError::Failed(why)) if why == NOT_DELAYED => live.stop(),
                    done => done,
                }
            };
            log(done);
            let plays_out = matches!(live.status(), LiveStatus::Live { .. });
            plays_out.then_some(Said::Words(Key::LiveDayPlaysOut))
        });
    }

    /// Run `act` off the interface's thread, then read the state again. Why
    /// a start or an end failed is in that state.
    fn drive(
        &mut self,
        cx: &mut Context<'_, Self>,
        act: impl FnOnce(&dyn GoLive) -> Option<Said> + Send + 'static,
    ) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.said = None;
        let live = Arc::clone(&cx.global::<UiServices>().live);
        cx.spawn(async move |view, cx| {
            let done = cx.background_executor();
            let done = done.spawn(async move { (act(live.as_ref()), live.status()) });
            let (said, status) = done.await;
            let _ = view.update(cx, |view, cx| {
                view.busy = false;
                view.said = said;
                view.take_status(status, cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Start the break, or end it.
    fn switch_break(&mut self, cx: &mut Context<'_, Self>) {
        let Some(pause) = self.pause.clone().filter(|_| !self.breaking) else {
            return;
        };
        self.breaking = true;
        let starts = !self.on_break;
        cx.spawn(async move |view, cx| {
            let done = cx.background_executor();
            let done = done.spawn(async move {
                if starts {
                    pause.start(&scene_names())
                } else {
                    pause.end()
                }
            });
            let done = done.await;
            let _ = view.update(cx, |view, cx| {
                view.breaking = false;
                view.on_break = starts;
                view.said = what_failed(done, starts).map(Said::Words);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn tall(
        what: &Tall,
        focus: &FocusHandle,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<'_, Self>,
        press: fn(&mut Self, &mut Context<'_, Self>),
    ) -> AnyElement {
        let id = what.id;
        let element = button(id, say(what.label), what.kind, what.disabled, palette)
            .h(px(TALL))
            .text_size(px(font_size::TITLE))
            .flex_1()
            .relative()
            .track_focus(focus)
            .debug_selector(move || id.to_owned());
        let ringed = focus.is_focused(window) && window.last_input_was_keyboard();
        let element = element.when(ringed, |element| {
            element.child(focus_ring(radius::MD, 1.0, palette))
        });
        // The second click of a double one would answer the question the
        // first one asked, or end the break it started.
        let pressed = cx.listener(move |view, event: &ClickEvent, _, cx| {
            if event.click_count() < 2 {
                press(view, cx);
            }
        });
        element
            .when(!what.disabled, |element| element.on_click(pressed))
            .into_any_element()
    }

    /// Whether the stream runs, and the button that starts or ends it.
    fn stream_panel(&self, palette: &Palette, window: &Window, cx: &mut Context<'_, Self>) -> Div {
        let (tone, state) = match &self.status {
            LiveStatus::Live { .. } => (StatusTone::Danger, Key::LiveDayOn),
            LiveStatus::Starting => (StatusTone::Warning, Key::LiveDayStarting),
            LiveStatus::Stopping => (StatusTone::Warning, Key::LiveDayStopping),
            LiveStatus::Ready { .. } | LiveStatus::Unavailable { .. } => {
                (StatusTone::Neutral, Key::LiveDayOff)
            }
        };
        let trouble = match &self.status {
            LiveStatus::Ready { problem } => problem.as_deref(),
            LiveStatus::Unavailable { reason } => Some(reason.as_str()),
            _ => None,
        };
        let status = div()
            .id("live-day-status")
            .role(Role::Status)
            .aria_label(say(state))
            .child(status_pill(say(state), tone, palette));
        let can_start = matches!(self.status, LiveStatus::Ready { .. });
        let stops = &self.stops;
        let asks_end = self.is_live() && self.end == End::Asked;
        let buttons = if asks_end {
            let keep = Tall {
                id: "live-day-keep",
                label: Key::PanelCancel,
                kind: ButtonKind::Secondary,
                disabled: false,
            };
            let end = Tall {
                id: "live-day-end-now",
                label: Key::GoLiveEnd,
                kind: ButtonKind::Danger,
                disabled: self.busy,
            };
            bar()
                .child(Self::tall(
                    &keep,
                    &stops.keep,
                    palette,
                    window,
                    cx,
                    Self::keep_on,
                ))
                .child(Self::tall(
                    &end,
                    &stops.live,
                    palette,
                    window,
                    cx,
                    Self::end_now,
                ))
        } else if self.is_live() {
            let end = Tall {
                id: "live-day-end",
                label: Key::GoLiveEnd,
                kind: ButtonKind::Secondary,
                disabled: self.busy,
            };
            bar().child(Self::tall(
                &end,
                &stops.live,
                palette,
                window,
                cx,
                Self::ask_end,
            ))
        } else {
            let start = Tall {
                id: "live-day-start",
                label: Key::GoLiveLabel,
                kind: ButtonKind::Primary,
                disabled: self.busy || !can_start,
            };
            bar().child(Self::tall(
                &start,
                &stops.live,
                palette,
                window,
                cx,
                Self::go_live,
            ))
        };
        let asked = asks_end.then(|| {
            let asked = format!("{} {}", say(Key::GoLiveAskTitle), say(Key::GoLiveAskPlain));
            note(asked, palette)
        });
        let rehearse = (!self.is_live()).then(|| self.rehearse_bar(palette, window, cx));
        settings_panel(palette)
            .child(div().flex().child(status))
            .child(buttons)
            .children(rehearse)
            .children(trouble.map(|why| note(service_words(why), palette)))
            .children(asked)
    }

    /// The break, and how it shows something.
    fn break_panel(
        &self,
        pause: &StreamBreak,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let (label, kind) = if self.on_break {
            (Key::LiveDayBack, ButtonKind::Primary)
        } else {
            (Key::LiveDayBreak, ButtonKind::Danger)
        };
        let press = Tall {
            id: "live-day-break",
            label,
            kind,
            disabled: self.breaking,
        };
        let focus = &self.stops.pause;
        let about = if self.on_break {
            say(Key::LiveDayOnBreak).to_owned()
        } else if pause.scene(&scene_names()).is_some() {
            say(Key::LiveDayBreakNote).to_owned()
        } else {
            let name = say(Key::LiveDayScene);
            say_with(Key::LiveDayBreakNoScene, &[("name", name)])
        };
        settings_panel(palette)
            .child(section_title(say(Key::LiveDayBreakTitle), None, palette))
            .child(bar().child(Self::tall(
                &press,
                focus,
                palette,
                window,
                cx,
                Self::switch_break,
            )))
            .child(note(about, palette))
    }

    fn check_panel(
        &self,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        let services = cx.try_global::<UiServices>()?;
        services.automation.checks.as_ref()?;
        let press = Tall {
            id: "live-day-check",
            label: Key::LiveCheckNow,
            kind: ButtonKind::Secondary,
            disabled: matches!(self.ready, Ready::Asked),
        };
        let check = Self::tall(&press, &self.stops.check, palette, window, cx, Self::check);
        let panel = settings_panel(palette)
            .child(section_title(say(Key::LiveCheckTitle), None, palette))
            .child(note(say(Key::LiveCheckNote), palette))
            .child(bar().child(check))
            .children(found(&self.ready, palette));
        Some(panel)
    }
}

/// The names the scene of the break can have, in any language: the project
/// may come from another computer.
fn scene_names() -> [&'static str; 3] {
    Language::ALL.map(|language| text(Key::LiveDayScene, language))
}

/// What to say when the break, or its end, did not do all.
const fn what_failed(done: BreakDone, starts: bool) -> Option<Key> {
    match (done.sound, done.scene) {
        (false, _) => Some(Key::LiveDaySoundFailed),
        (true, false) if starts => Some(Key::LiveDayPictureStays),
        (true, false) => Some(Key::LiveDaySceneGone),
        (true, true) => None,
    }
}

fn log(done: Result<(), LiveError>) {
    if let Err(error) = done {
        tracing::info!(%error, "live tab: the start or the end did not complete");
    }
}

fn bar() -> Div {
    div().flex().w_full().gap(px(spacing::M))
}

impl Render for LiveDayView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let palette = cx.global::<Appearance>().settings.palette();
        let said = self.said.as_ref().map(|said| match said {
            Said::Words(key) => say(*key).to_owned(),
            Said::Upload(warning) => upload_warning_text(warning, locale::current()),
            Said::Kept(file) => say_with(Key::LiveDayRehearsalKept, &[("file", file)]),
            Said::Failed(why) => {
                let why = service_words(why);
                say_with(Key::LiveDayRehearsalFailed, &[("reason", &why)])
            }
        });
        let said = said.map(|said| {
            let words = div().text_color(palette.text).child(said.clone());
            settings_panel(&palette).child(
                div()
                    .id("live-day-said")
                    .role(Role::Status)
                    .aria_label(said)
                    .debug_selector(|| "live-day-said".to_owned())
                    .child(words),
            )
        });
        let pause = self.pause.clone();
        let pause = pause.map(|pause| self.break_panel(&pause, &palette, window, cx));
        let stream = if self.rehearses() {
            self.rehearsal_panel(&palette, window, cx)
        } else {
            self.stream_panel(&palette, window, cx)
        };
        let page = div()
            .w_full()
            .max_w(px(PAGE))
            .mx_auto()
            .flex()
            .flex_col()
            .gap(px(spacing::L))
            // What is said comes and goes: under the buttons, it moves none
            // of them away from a pointer in a hurry.
            .children(pause)
            .child(stream)
            .children(said)
            .children(self.check_panel(&palette, window, cx));
        div()
            .id("live-day")
            .on_key_down(from_control_to_control)
            .size_full()
            .overflow_y_scroll()
            .child(page)
    }
}

#[cfg(test)]
mod tests;
