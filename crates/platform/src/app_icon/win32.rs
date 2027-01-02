//! The only Windows calls of the user's own icon. This module may use
//! `unsafe`; each block states why it is sound (ADR-0474, same policy as
//! ADR-0015).
//!
//! Source: `LoadImageW` with `LR_LOADFROMFILE`,
//! <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-loadimagew>,
//! and `SetClassLongPtrW` with `GCLP_HICON` and `GCLP_HICONSM`,
//! <https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setclasslongptrw>.

#![allow(unsafe_code)]
#![warn(clippy::undocumented_unsafe_blocks)]

use std::path::Path;

use openrecord_application::ports::window_backdrop::NativeWindow;
use tracing::warn;
use windows::core::HSTRING;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, LoadImageW, SetClassLongPtrW, GCLP_HICON, GCLP_HICONSM, HICON, IMAGE_ICON,
    LR_LOADFROMFILE, SM_CXICON, SM_CXSMICON, SM_CYICON, SM_CYSMICON,
};

/// The icon of the file `path`, `width` by `height` pixels.
pub(super) fn load(path: &Path, width: i32, height: i32) -> Option<HICON> {
    let name = HSTRING::from(path.as_os_str());
    // SAFETY: `name` ends with a NUL and outlives the call, which only
    // reads the file it names.
    let icon = unsafe { LoadImageW(None, &name, IMAGE_ICON, width, height, LR_LOADFROMFILE) };
    match icon {
        Ok(icon) => Some(HICON(icon.0)),
        Err(error) => {
            warn!(%error, "the chosen icon could not be read");
            None
        }
    }
}

/// Give the class of `window` the icon chosen, at both of its sizes. Its
/// windows use them until the program ends, so they are never freed.
pub(super) fn wear(window: NativeWindow) {
    let window = HWND(window.raw() as *mut _);
    let sizes = [
        (GCLP_HICON, SM_CXICON, SM_CYICON),
        (GCLP_HICONSM, SM_CXSMICON, SM_CYSMICON),
    ];
    for (place, width, height) in sizes {
        // SAFETY: `GetSystemMetrics` takes no pointer.
        let (width, height) = unsafe { (GetSystemMetrics(width), GetSystemMetrics(height)) };
        if let Some(icon) = super::load(width, height) {
            // SAFETY: a window of this process, whose handle the system
            // checks, and an icon that is never freed.
            unsafe { SetClassLongPtrW(window, place, icon.0 as isize) };
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    use super::*;

    #[test]
    fn an_icon_is_read_from_its_file_and_a_missing_one_is_not() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let icon = root.join("../../apps/desktop/assets/openrecord.ico");
        let icon = load(&icon, 32, 32).expect("the icon of the program");
        // SAFETY: loaded above, and used by no window.
        unsafe { DestroyIcon(icon) }.unwrap();
        assert!(load(&root.join("none.ico"), 32, 32).is_none());
    }
}
