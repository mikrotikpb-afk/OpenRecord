//! The scene shown again alone on its display at every start (ADR-0334).

use std::fmt;

use openrecord_domain::ids::SceneId;
use openrecord_domain::projector::ScreenKey;

use super::MAX_DISPLAY_ID_LEN;
use crate::ports::scenes::CollectionKey;

/// The scene the user asked to see again on a display at every start, such
/// as the input of a video mixer.
#[derive(Clone, PartialEq, Eq)]
pub struct KeptProjector {
    /// The collection of the scene, when the app has a library of them:
    /// scene identifiers are per collection (ADR-0129).
    pub collection: Option<CollectionKey>,
    /// The scene.
    pub scene: SceneId,
    /// The display: 1 to [`MAX_DISPLAY_ID_LEN`] ASCII letters, digits or
    /// `-`.
    pub screen: ScreenKey,
}

impl KeptProjector {
    /// Whether the display's key has the allowed characters and length.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        let screen = self.screen.as_str();
        (1..=MAX_DISPLAY_ID_LEN).contains(&screen.len())
            && screen
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    }
}

impl fmt::Debug for KeptProjector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeptProjector")
            .field("scene", &self.scene)
            .finish_non_exhaustive()
    }
}
