//! The scene shown again on its display at every start (ADR-0334), for a
//! display that is always the same one, such as the input of a video mixer.
//!
//! The user asks for it in the menu of a scene that is on a display. It is
//! then opened with the app, without the keyboard, or as soon as the
//! display is there: a mixer may be turned on after the computer, or go off
//! and come back. Closed by the user, it stays closed until the next start.
//! It never covers the main display, and a safe start opens nothing.
//!
//! Once a scene is there, or kept for it, another takes its place from the
//! button of its row in the scenes rail ([`show_beside`]) or from a rule.

use std::sync::Arc;

use gpui::App;
use openrecord_application::ports::preferences::KeptProjector;
use openrecord_application::ports::scenes::CollectionKey;
use openrecord_domain::ids::SceneId;
use openrecord_domain::projector::{Projector, ProjectorSource, ScreenKey};

use super::{control, ProjectorHost};
use crate::locale::Key;
use crate::native::notifications::NotificationTone;
use crate::services::UiServices;

/// The scene kept, while its collection is the open one.
fn kept(cx: &App) -> Option<KeptProjector> {
    let services = cx.try_global::<UiServices>()?;
    let kept = services.preferences.kept_projector().ok()??;
    (kept.collection == open_collection(services)).then_some(kept)
}

fn open_collection(services: &UiServices) -> Option<CollectionKey> {
    let library = services.scenes.collections.as_ref();
    library.map(|library| library.open_key())
}

/// Where `source`, a scene, is shown, unless that is the main display.
fn shown_beside(source: ProjectorSource, cx: &App) -> Option<Projector> {
    let screens = ProjectorHost::screens(cx);
    let beside = |open: &Projector| {
        let mut screens = screens.iter();
        screens.any(|screen| screen.key == open.screen && !screen.primary)
    };
    let mut open = ProjectorHost::projectors(cx).into_iter();
    open.find(|open| open.source == source && beside(open))
}

/// The display for scenes alone: the one that shows a scene, else the one
/// of the scene kept. Never the main display.
fn display(cx: &App) -> Option<ScreenKey> {
    let screens = ProjectorHost::screens(cx);
    let beside = |key: &ScreenKey| {
        let mut screens = screens.iter();
        screens.any(|screen| &screen.key == key && !screen.primary)
    };
    let open = ProjectorHost::projectors(cx).into_iter();
    let mut open = open.filter(|open| open.source.scene().is_some());
    open.find(|open| beside(&open.screen))
        .map(|open| open.screen)
        .or_else(|| kept(cx).map(|kept| kept.screen).filter(beside))
}

/// What the display for scenes alone shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Beside(Option<SceneId>);

impl Beside {
    /// `None` while there is no such display.
    pub(crate) fn now(cx: &App) -> Option<Self> {
        let display = display(cx)?;
        let mut open = ProjectorHost::projectors(cx).into_iter();
        let there = open.find(|open| open.screen == display);
        Some(Self(there.and_then(|open| open.source.scene())))
    }

    /// Whether it shows `scene`.
    pub(crate) fn shows(self, scene: SceneId) -> bool {
        self.0 == Some(scene)
    }
}

/// Show `scene` on the display for scenes alone, in the place of what is
/// there; the keyboard stays where it is.
pub(crate) fn show_beside(scene: SceneId, cx: &mut App) {
    let Some(display) = display(cx) else {
        control::say(NotificationTone::Failure, Key::ProjectorNoDisplay, cx);
        return;
    };
    if Beside::now(cx).is_some_and(|beside| beside.shows(scene)) {
        return;
    }
    if let Some(source) = control::scene_source(scene, cx) {
        control::show(source, &display, cx);
    }
}

/// Show the scenes that rules ask for, as long as the scenes live.
pub(super) fn follow_rules(cx: &App) {
    let Some(services) = cx.try_global::<UiServices>() else {
        return;
    };
    let scenes = Arc::downgrade(&services.scenes.service);
    let mut changes = services.scenes.service.subscribe();
    cx.spawn(async move |cx| {
        while changes.changed().await.is_some() {
            let Some(scenes) = scenes.upgrade() else {
                break;
            };
            if let Some(scene) = scenes.take_asked_projection() {
                cx.update(|cx| show_beside(scene, cx));
            }
        }
    })
    .detach();
}

/// Whether the scene of `source` is shown again at every start; `None` when
/// that is not offered: it is neither kept nor on a display to keep.
pub(crate) fn is_kept(source: ProjectorSource, cx: &App) -> Option<bool> {
    let scene = source.scene()?;
    if kept(cx).is_some_and(|kept| kept.scene == scene) {
        return Some(true);
    }
    shown_beside(source, cx).map(|_| false)
}

/// Show the scene of `source` again at every start where it is now, or no
/// more when it is kept already.
pub(crate) fn toggle_kept(source: ProjectorSource, cx: &mut App) {
    let next = match (is_kept(source, cx), source.scene()) {
        (Some(true), _) => None,
        (Some(false), Some(scene)) => {
            let Some(open) = shown_beside(source, cx) else {
                return;
            };
            Some(KeptProjector {
                collection: open_collection(cx.global::<UiServices>()),
                scene,
                screen: open.screen,
            })
        }
        _ => return,
    };
    let store = Arc::clone(&cx.global::<UiServices>().preferences);
    let saving = cx
        .background_executor()
        .spawn(async move { store.save_kept_projector(next.as_ref()) });
    cx.spawn(async move |cx| {
        if let Err(error) = saving.await {
            tracing::warn!(%error, "the projector is not kept");
            cx.update(|cx| control::say(NotificationTone::Failure, Key::ProjectorNotKept, cx));
        }
    })
    .detach();
}

/// A projector closed because its display went: when a scene is kept for
/// that one, it waits for it.
pub(super) fn lost(projector: &Projector, cx: &mut App) {
    if kept(cx).is_some_and(|kept| projector.screen == kept.screen) {
        cx.global_mut::<ProjectorHost>().awaits_display = true;
    }
}

/// Open the projector kept, when it waits for its display and that is there.
pub(super) fn reopen(cx: &mut App) {
    let waits = |host: &ProjectorHost| host.awaits_display;
    if !cx.try_global::<ProjectorHost>().is_some_and(waits) {
        return;
    }
    let safe = |services: &UiServices| services.startup.mode.is_safe();
    if cx.try_global::<UiServices>().is_none_or(safe) {
        return;
    }
    let Some(kept) = kept(cx) else { return };
    let mut screens = ProjectorHost::screens(cx).into_iter();
    if !screens.any(|screen| screen.key == kept.screen && !screen.primary) {
        return;
    }
    // Something else the user put there meanwhile stays.
    let mut open = ProjectorHost::projectors(cx).into_iter();
    if open.any(|open| open.screen == kept.screen) {
        return;
    }
    let Some(source) = control::scene_source(kept.scene, cx) else {
        return;
    };
    cx.global_mut::<ProjectorHost>().awaits_display = false;
    control::show(source, &kept.screen, cx);
}
