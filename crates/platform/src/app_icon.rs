//! An icon of the user's own for the windows, the taskbar and the
//! notification area, in the place of the one in the program (ADR-0474).
//!
//! On Windows only: elsewhere the icon is outside the program, in its
//! bundle or its desktop entry, and nothing is done here.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use openrecord_application::ports::window_backdrop::NativeWindow;

#[cfg(windows)]
mod win32;

static FILE: OnceLock<PathBuf> = OnceLock::new();

/// Use the icon of the `.ico` file at `path` from now on. The first one
/// given is kept for the whole run.
pub fn choose(path: &Path) {
    let _ = FILE.set(path.to_path_buf());
}

/// Give the windows of the interface, which are all of the class of
/// `window`, the icon chosen. Without one, or when it cannot be read, they
/// keep theirs.
pub fn wear(window: NativeWindow) {
    #[cfg(windows)]
    win32::wear(window);
    #[cfg(not(windows))]
    let _ = window;
}

/// The icon chosen, `width` by `height` pixels; the caller frees it.
#[cfg(windows)]
pub(crate) fn load(
    width: i32,
    height: i32,
) -> Option<::windows::Win32::UI::WindowsAndMessaging::HICON> {
    win32::load(FILE.get()?, width, height)
}
