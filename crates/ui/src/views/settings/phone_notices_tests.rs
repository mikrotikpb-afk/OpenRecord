//! The phone section in a headless window: a test is sent before anything
//! is saved, and the token is wiped once it is.

use std::sync::Mutex;

use gpui::{px, size, EntityInputHandler, TestAppContext, VisualTestContext, WeakEntity, Window};
use openrecord_application::ports::phone_notices::{PhoneAccess, PhoneSender};

use super::*;
use crate::theme::{Appearance, ThemeSettings};
use crate::views::settings::SettingsCategory;

/// A stand-in token: no bot has it.
const TOKEN: &str = "123456:NEVER_A_REAL_TOKEN_0000";

/// Takes every message, except to the chat 13.
#[derive(Default)]
pub(in crate::views::settings) struct Sender(Mutex<Vec<String>>);

impl PhoneSender for Sender {
    fn send(&self, access: &PhoneAccess, text: &str) -> Result<(), PhoneProblem> {
        if access.chat == "13" {
            return Err(PhoneProblem::BadChat);
        }
        self.0.lock().unwrap().push(text.to_owned());
        Ok(())
    }
}

/// `services` with a phone that takes what is sent, so that the section is
/// drawn, and its sender.
pub(in crate::views::settings) fn with_phone(
    mut services: UiServices,
) -> (UiServices, Arc<Sender>) {
    let sender = Arc::new(Sender::default());
    services.phone = Some(Arc::new(PhoneNotices::new(
        Arc::clone(&services.destinations),
        Arc::clone(&services.credentials),
        Arc::clone(&sender) as _,
    )));
    (services, sender)
}

/// The General page over services that send with the sender given back.
fn open() -> (Entity<SettingsView>, VisualTestContext, Arc<Sender>) {
    let (services, sender) = with_phone(UiServices::in_memory());
    let mut app = TestAppContext::single();
    app.set_global(services);
    app.set_global(Appearance {
        settings: ThemeSettings::default(),
    });
    let window = app.open_window(size(px(1200.0), px(1600.0)), |_, cx| {
        let mut view = SettingsView::new(WeakEntity::new_invalid(), cx);
        view.select(SettingsCategory::General, cx);
        view
    });
    let view = window.root(&mut app).expect("the root is the view");
    let mut cx = VisualTestContext::from_window(window.into(), &app);
    frame(&mut cx);
    frame(&mut cx);
    (view, cx, sender)
}

fn frame(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(Window::simulate_next_frame);
    cx.run_until_parked();
}

/// Write `text` in place of what the token's or the chat's field holds.
fn write(view: &Entity<SettingsView>, cx: &mut VisualTestContext, token: bool, text: &str) {
    let input = view.read_with(cx, |view, _| {
        let fields = view.phone.fields.as_ref().expect("the fields are made");
        let input = if token { &fields.token } else { &fields.chat };
        input.clone()
    });
    cx.update(|window, cx| {
        input.update(cx, |input, cx| {
            let held = input.with_secret(str::len);
            input.replace_text_in_range(Some(0..held), text, window, cx);
        });
    });
    frame(cx);
}

/// Press the button `id`, as the page does.
fn press(view: &Entity<SettingsView>, cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx.debug_bounds(id).expect("the button is drawn");
    cx.simulate_click(bounds.center(), gpui::Modifiers::none());
    frame(cx);
    frame(cx);
    view.read_with(cx, |view, _| assert!(!view.phone.busy));
}

#[test]
fn a_bot_is_saved_once_its_test_arrived_and_can_be_forgotten() {
    let (view, mut cx, sender) = open();
    assert!(cx.debug_bounds("phone-section").is_some());
    assert!(cx.debug_bounds("phone-test").is_none(), "nothing is typed");
    let state = |view: &SettingsView| (view.phone.set, view.phone.said);

    write(&view, &mut cx, true, TOKEN);
    write(&view, &mut cx, false, "13");
    press(&view, &mut cx, "phone-test");
    let found = view.read_with(&cx, |view, _| state(view));
    assert_eq!(found, (Some(false), Some(Err(Key::PhoneBadChat))));

    write(&view, &mut cx, false, "-100/7");
    press(&view, &mut cx, "phone-test");
    let found = view.read_with(&cx, |view, _| state(view));
    assert_eq!(found, (Some(true), Some(Ok(Key::PhoneSaved))));
    assert_eq!(sender.0.lock().unwrap().len(), 1);
    let wiped = view.read_with(&cx, |view, cx| {
        let fields = view.phone.fields.as_ref().expect("the fields stay");
        fields.token.read(cx).with_secret(str::is_empty)
    });
    assert!(wiped, "the token stays in its field");

    press(&view, &mut cx, "phone-forget");
    let found = view.read_with(&cx, |view, _| state(view));
    assert_eq!(found, (Some(false), Some(Ok(Key::PhoneForgotten))));
}

#[test]
fn a_build_that_sends_nothing_shows_no_section() {
    let (_, mut cx, _) = open();
    cx.update(|_, cx| cx.update_global(|services: &mut UiServices, _| services.phone = None));
    frame(&mut cx);
    assert!(cx.debug_bounds("phone-section").is_none());
}
