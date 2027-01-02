//! What the preferences file keeps of the scene shown again on its display
//! at every start (ADR-0334): the field `kept_projector`, written only once
//! there is one. The version of the file does not change for it: a build
//! that does not know the field reads the rest, and drops it as it saves.

use openrecord_application::ports::preferences::KeptProjector;
use openrecord_application::ports::scenes::CollectionKey;
use openrecord_domain::ids::SceneId;
use openrecord_domain::projector::ScreenKey;
use serde::{Deserialize, Serialize};

use super::DecodeError;

/// [`KeptProjector`] as stored.
#[derive(Serialize, Deserialize)]
pub(super) struct StoredProjector {
    /// `null` without a library of collections.
    collection: Option<String>,
    scene: u64,
    display: String,
}

pub(super) fn encode_kept_projector(kept: &KeptProjector) -> StoredProjector {
    StoredProjector {
        collection: kept.collection.as_ref().map(|key| key.as_str().to_owned()),
        scene: kept.scene.get(),
        display: kept.screen.as_str().to_owned(),
    }
}

/// An invalid display makes the file corrupt, like every other field.
pub(super) fn decode_kept_projector(
    stored: Option<StoredProjector>,
) -> Result<Option<KeptProjector>, DecodeError> {
    let kept = stored.map(|stored| KeptProjector {
        collection: stored.collection.map(CollectionKey::new),
        scene: SceneId::from_raw(stored.scene),
        screen: ScreenKey::new(stored.display),
    });
    if kept.as_ref().is_some_and(|kept| !kept.is_valid()) {
        return Err(DecodeError::Corrupt);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use openrecord_application::ports::preferences::PreferencesStore;

    use super::super::JsonPreferencesStore;
    use super::*;
    use crate::paths::PREFERENCES_FILE;
    use crate::test_support::TempDir;

    fn kept(screen: &str) -> KeptProjector {
        KeptProjector {
            collection: Some(CollectionKey::new("live-0001")),
            scene: SceneId::from_raw(7),
            screen: ScreenKey::new(screen),
        }
    }

    #[test]
    fn the_scene_of_a_display_is_kept_until_it_is_forgotten() {
        let dir = TempDir::new("kept-projector");
        let path = dir.path().join(PREFERENCES_FILE);
        let open = || JsonPreferencesStore::open(&path).unwrap().store;
        let store = open();
        store.save_multitrack(true).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("kept_projector"), "{text}");
        store.save_kept_projector(Some(&kept("display-2"))).unwrap();
        assert!(store.save_kept_projector(Some(&kept("a b"))).is_err());
        assert_eq!(open().kept_projector().unwrap(), Some(kept("display-2")));
        open().save_kept_projector(None).unwrap();
        assert_eq!(open().kept_projector().unwrap(), None);
    }

    #[test]
    fn a_display_out_of_bounds_makes_the_file_corrupt() {
        let stored = encode_kept_projector(&kept(""));
        assert!(decode_kept_projector(Some(stored)).is_err());
    }
}
