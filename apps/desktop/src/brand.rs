//! The user's own name, logo and icon (ADR-0474): `name.txt`, `logo.png`
//! and `icon.ico` in the folder `brand` of the settings folder. Each is
//! optional, and read once, as the app starts.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use openrecord_platform::app_icon;
use openrecord_ui::Brand;
use tracing::warn;

/// The longest name: more would not fit beside the tabs.
const NAME_CHARS: usize = 40;
/// The largest file read.
const MOST_BYTES: u64 = 2 * 1024 * 1024;
/// What every PNG picture begins with.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";

/// What the folder `brand` of `settings` holds.
pub fn read(settings: Option<&Path>) -> Brand {
    let Some(folder) = settings.map(|dir| dir.join("brand")) else {
        return Brand::default();
    };
    let name = contents(&folder.join("name.txt"));
    let logo = contents(&folder.join("logo.png"));
    let icon = folder.join("icon.ico");
    Brand {
        name: name.and_then(|text| name_in(&String::from_utf8_lossy(&text))),
        logo: logo.filter(|bytes| {
            let png = bytes.starts_with(PNG);
            if !png {
                warn!("the logo of the brand folder is not a PNG picture");
            }
            png
        }),
        icon: icon.is_file().then(|| {
            app_icon::choose(&icon);
            Arc::new(app_icon::wear) as Arc<dyn Fn(_) + Send + Sync>
        }),
    }
}

/// The bytes of the file at `path`, `None` without one or when it is too
/// large.
fn contents(path: &Path) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MOST_BYTES).then_some(bytes)
}

/// The name `text` gives: its first line, without what cannot be shown.
fn name_in(text: &str) -> Option<String> {
    let line = text.trim_start_matches('\u{feff}').lines().next()?;
    let shown = line.trim().chars().filter(|char| !char.is_control());
    let name: String = shown.take(NAME_CHARS).collect();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_first_line() {
        let name = name_in("\u{feff} My Studio \r\nmore");
        assert_eq!(name.as_deref(), Some("My Studio"));
        assert_eq!(name_in(" \n"), None);
        assert_eq!(name_in(""), None);
        let long = name_in(&"é".repeat(90)).unwrap();
        assert_eq!(long.chars().count(), NAME_CHARS);
    }

    #[test]
    fn a_folder_gives_what_it_holds() {
        let none = read(None);
        assert!(none.name.is_none() && none.logo.is_none() && none.icon.is_none());
        let scratch = format!("openrecord-brand-{}", std::process::id());
        let settings = std::env::temp_dir().join(scratch);
        assert!(read(Some(&settings)).name.is_none());
        let folder = settings.join("brand");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("name.txt"), "My Studio").unwrap();
        std::fs::write(folder.join("logo.png"), "not a picture").unwrap();
        let held = read(Some(&settings));
        assert_eq!(held.name.as_deref(), Some("My Studio"));
        assert!(held.logo.is_none() && held.icon.is_none());
        std::fs::write(folder.join("logo.png"), PNG).unwrap();
        assert_eq!(read(Some(&settings)).logo.as_deref(), Some(PNG));
        std::fs::remove_dir_all(&settings).unwrap();
    }
}
