//! The checks before going live (ADR-0475), at the top of the page: a button
//! and what it found.

use gpui::{div, prelude::*, AnyElement, Context, Div, Role};
use openrecord_application::services::live_checks::{ChannelProblem, LiveReport};

use super::controls::{line, word};
use super::AutomationView;
use crate::components::{status_pill, ButtonKind, StatusTone};
use crate::locale::{say, say_with, Key};
use crate::services::UiServices;
use crate::theme::Palette;
use crate::tokens::{px, spacing};
use crate::views::settings::{note, section_title, settings_panel};

/// What a page knows of the checks.
#[derive(Debug, Default)]
pub(in crate::views) enum Ready {
    /// Nothing was asked.
    #[default]
    NotAsked,
    /// They run.
    Asked,
    /// What was found.
    Found(LiveReport),
}

impl AutomationView {
    /// Run the checks off the interface's thread.
    fn check_live(&mut self, cx: &mut Context<'_, Self>) {
        let checks = cx.global::<UiServices>().automation.checks.clone();
        let Some(checks) = checks.filter(|_| !matches!(self.ready, Ready::Asked)) else {
            return;
        };
        self.ready = Ready::Asked;
        cx.spawn(async move |view, cx| {
            let report = cx
                .background_executor()
                .spawn(async move { checks.check() })
                .await;
            let _ = view.update(cx, |view, cx| {
                view.ready = Ready::Found(report);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// The panel; nothing where this build has no checks.
    pub(super) fn ready_panel(
        &mut self,
        palette: &Palette,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        cx.global::<UiServices>().automation.checks.as_ref()?;
        let found = found(&self.ready, palette);
        let check = self.button(
            "live-check",
            (say(Key::LiveCheckNow), say(Key::LiveCheckNow).to_owned()),
            ButtonKind::Secondary,
            palette,
            cx,
            Self::check_live,
        );
        let panel = settings_panel(palette)
            .child(section_title(say(Key::LiveCheckTitle), None, palette))
            .child(note(say(Key::LiveCheckNote), palette))
            .child(line().child(check))
            .children(found);
        Some(panel.into_any_element())
    }
}

/// What `ready` has to show under the button.
pub(in crate::views) fn found(ready: &Ready, palette: &Palette) -> Option<AnyElement> {
    match ready {
        Ready::NotAsked => None,
        Ready::Asked => Some(said_status(say(Key::LiveCheckRuns), palette)),
        Ready::Found(report) => Some(findings(report, palette)),
    }
}

/// A word on its own, announced.
fn said_status(text: &'static str, palette: &Palette) -> AnyElement {
    div()
        .id("live-check-runs")
        .role(Role::Status)
        .aria_label(text)
        .child(note(text, palette))
        .into_any_element()
}

/// What `report` found, one line each, announced as one.
fn findings(report: &LiveReport, palette: &Palette) -> AnyElement {
    let lines = lines(report);
    let said: Vec<String> = lines
        .iter()
        .map(|(tone, text)| format!("{}: {text}", say(tone_word(*tone))))
        .collect();
    let rows = lines
        .into_iter()
        .map(|(tone, text)| found_row(tone, text, palette));
    div()
        .id("live-check-found")
        .role(Role::Status)
        .aria_label(said.join(" "))
        .flex()
        .flex_col()
        .gap(px(spacing::XS))
        .children(rows)
        .into_any_element()
}

fn found_row(tone: StatusTone, text: String, palette: &Palette) -> Div {
    line()
        .child(status_pill(say(tone_word(tone)), tone, palette))
        .child(word(text, palette).flex_shrink_1().min_w_0())
}

/// What the light of a line says.
const fn tone_word(tone: StatusTone) -> Key {
    match tone {
        StatusTone::Danger => Key::LiveCheckWrong,
        StatusTone::Accent => Key::LiveCheckGood,
        StatusTone::Warning | StatusTone::Neutral => Key::LiveCheckLook,
    }
}

/// Every finding and its light.
fn lines(report: &LiveReport) -> Vec<(StatusTone, String)> {
    let plain = |tone, key| (tone, say(key).to_owned());
    let mut lines = Vec::new();
    if report.channels.is_empty() {
        lines.push(plain(StatusTone::Danger, Key::LiveCheckNoChannel));
    }
    for channel in &report.channels {
        let (tone, key) = match channel.problem {
            None => (StatusTone::Accent, Key::LiveCheckChannel),
            Some(ChannelProblem::NoKey) => (StatusTone::Danger, Key::LiveCheckNoKey),
            Some(ChannelProblem::NoAnswer) => (StatusTone::Danger, Key::LiveCheckNoAnswer),
        };
        lines.push((tone, say_with(key, &[("name", &channel.name)])));
    }
    if report.missing.is_empty() {
        lines.push(plain(StatusTone::Accent, Key::LiveCheckVideos));
    }
    for name in &report.missing {
        let text = say_with(Key::LiveCheckMissing, &[("name", name)]);
        lines.push((StatusTone::Danger, text));
    }
    lines.push(match report.sound {
        Some(true) => plain(StatusTone::Accent, Key::LiveCheckSound),
        Some(false) => plain(StatusTone::Warning, Key::LiveCheckSilent),
        None => plain(StatusTone::Warning, Key::LiveCheckSoundUnknown),
    });
    lines.push(match report.room {
        Some(true) => plain(StatusTone::Accent, Key::LiveCheckRoom),
        Some(false) => plain(StatusTone::Danger, Key::LiveCheckNoRoom),
        None => plain(StatusTone::Warning, Key::LiveCheckRoomUnknown),
    });
    lines
}

#[cfg(test)]
mod tests {
    use openrecord_application::services::live_checks::ChannelReport;

    use super::*;

    fn wrong(report: &LiveReport) -> usize {
        let lines = lines(report);
        let wrong = lines.iter().filter(|(tone, _)| *tone == StatusTone::Danger);
        wrong.count()
    }

    #[test]
    fn what_keeps_from_going_live_is_told_as_wrong() {
        let channel = |problem| ChannelReport {
            name: "One".to_owned(),
            problem,
        };
        let good = LiveReport {
            channels: vec![channel(None)],
            ..LiveReport::default()
        };
        let bad = LiveReport {
            channels: vec![channel(Some(ChannelProblem::NoKey))],
            missing: vec!["Show".to_owned()],
            sound: Some(false),
            room: Some(false),
        };
        assert_eq!((wrong(&good), good.is_ready()), (0, true));
        assert_eq!((wrong(&bad), bad.is_ready()), (3, false));
        assert_eq!(wrong(&LiveReport::default()), 1, "no channel is on");
    }
}
