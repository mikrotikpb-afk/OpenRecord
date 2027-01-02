//! The scene shown again on its display at every start (ADR-0334), for a
//! display that is always the same one, such as the input of a video mixer.
//!
//! The user asks for it in the menu of a scene that is on a display. It is
//! then opened with the app, without the keyboard, or as soon as the
//! display is there: a mixer may be turned on after the computer, or go off
//! and come back. Closed by the user, it stays closed until the next start.
//! It never covers the main display, and a safe start opens nothing.

use std::sync::Arc;

use gpui::App;
use openrecord_application::ports::preferences::KeptProjector;
use openrecord_application::ports::scenes::CollectionKey;
use openrecord_domain::projector::{Projector, ProjectorSource};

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

/// A projector closed because its display went: when it is the one kept, it
/// waits for the display.
pub(super) fn lost(projector: &Projector, cx: &mut App) {
    let kept = kept(cx).is_some_and(|kept| {
        projector.source.scene() == Some(kept.scene) && projector.screen == kept.screen
    });
    if kept {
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
