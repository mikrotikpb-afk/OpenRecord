//! The scenes shown alone on a display by a projector (ADR-0334), for
//! whoever makes them heard: the sound of a scene that is not on air.

use std::sync::{Arc, PoisonError};

use openrecord_domain::ids::SceneId;
use openrecord_domain::studio::StudioCanvas;

use super::SceneService;

/// A scene shown alone, for as long as this lives.
#[derive(Debug)]
#[must_use = "the scene is no longer shown once this is dropped"]
pub struct ProjectedScene {
    scenes: Arc<SceneService>,
    shown: (SceneId, StudioCanvas),
}

impl Drop for ProjectedScene {
    fn drop(&mut self) {
        let projected = &self.scenes.projected;
        let mut projected = projected.lock().unwrap_or_else(PoisonError::into_inner);
        // The same scene can be on two displays.
        if let Some(place) = projected.iter().position(|shown| *shown == self.shown) {
            projected.remove(place);
        }
        drop(projected);
        self.scenes.wake();
    }
}

impl SceneService {
    /// `scene` is shown alone, as `canvas` lays it out, until what is
    /// returned is dropped. Subscribers are woken at both.
    pub fn project(self: &Arc<Self>, scene: SceneId, canvas: StudioCanvas) -> ProjectedScene {
        let shown = (scene, canvas);
        self.projected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(shown);
        self.wake();
        ProjectedScene {
            scenes: Arc::clone(self),
            shown,
        }
    }

    /// The scenes shown alone now, and the canvas each is laid out for.
    #[must_use]
    pub fn projected_scenes(&self) -> Vec<(SceneId, StudioCanvas)> {
        self.projected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}
