//! A name and a logo of the user's own, shown in the title bar and the
//! taskbar in the place of those of Open Record (ADR-0474).

use std::sync::Arc;

use gpui::{App, Image, ImageFormat, SharedString, Window};
use openrecord_application::ports::window_backdrop::NativeWindow;

use crate::services::UiServices;
use crate::views::LOGO_PNG;

/// The name of the app beside its logo: the same in every language.
pub(crate) const NAME: &str = "Open Record";

/// What the user's own files give; each part missing is that of Open
/// Record.
#[derive(Clone, Default)]
pub struct Brand {
    /// The name in the title bar and of the main window.
    pub name: Option<String>,
    /// The logo beside it, a PNG picture.
    pub logo: Option<Vec<u8>>,
    /// Called with the main window once it is there, to give the windows
    /// their icon.
    pub icon: Option<Arc<dyn Fn(NativeWindow) + Send + Sync>>,
}

impl std::fmt::Debug for Brand {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Brand")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

fn own(cx: &App) -> Option<&Brand> {
    let services = cx.try_global::<UiServices>()?;
    Some(&services.startup.brand)
}

/// The name shown.
pub(crate) fn name(cx: &App) -> SharedString {
    let own = own(cx).and_then(|brand| brand.name.clone());
    own.map_or(NAME.into(), SharedString::from)
}

/// The logo shown.
pub(crate) fn logo(cx: &App) -> Arc<Image> {
    let own = own(cx).and_then(|brand| brand.logo.clone());
    let png = own.unwrap_or_else(|| LOGO_PNG.to_vec());
    Arc::new(Image::from_bytes(ImageFormat::Png, png))
}

/// Give the windows their icon, now that `window` is there.
pub(crate) fn wear_icon(window: &Window, cx: &App) {
    if let Some(icon) = own(cx).and_then(|brand| brand.icon.clone()) {
        if let Some(window) = crate::backdrop::native_window(window) {
            icon(window);
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[test]
    fn a_name_and_a_logo_of_ones_own_take_the_place_of_ours() {
        let mut app = TestAppContext::single();
        assert_eq!(app.update(|cx| name(cx)), NAME);
        let mut services = UiServices::in_memory();
        app.set_global(services.clone());
        assert_eq!(app.update(|cx| name(cx)), NAME);
        assert_eq!(app.update(|cx| logo(cx)).bytes(), LOGO_PNG);
        services.startup.brand = Brand {
            name: Some("My Studio".to_owned()),
            logo: Some(vec![1, 2, 3]),
            icon: None,
        };
        app.set_global(services);
        assert_eq!(app.update(|cx| name(cx)), "My Studio");
        assert_eq!(app.update(|cx| logo(cx)).bytes(), [1, 2, 3]);
    }
}
