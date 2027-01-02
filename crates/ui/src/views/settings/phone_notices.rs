//! The phone section of the General page (ADR-0476): the bot and the chat
//! that what goes wrong is told in.
//!
//! The one way to save them is to send a test: what is saved is known to
//! arrive. The token lives only in the buffer of its field until then, and
//! leaving the page wipes it ([`PhoneSection::wipe`]). Everything that
//! blocks runs on the background executor.

use std::sync::Arc;

use gpui::{div, prelude::*, App, Context, Div, Entity, Stateful, Subscription};
use openrecord_application::ports::destinations::Secret;
use openrecord_application::ports::phone_notices::PhoneProblem;
use openrecord_application::services::phone_notices::PhoneNotices;

use super::page::{error_note, note, section_title, settings_panel};
use super::SettingsView;
use crate::components::{button, field, ButtonKind, FieldMessage, TextInput, TextInputEvent};
use crate::locale::{self, text, Key, Language};
use crate::services::UiServices;
use crate::theme::Palette;
use crate::tokens::{px, radius, spacing};

/// Room in the token's field: more than any token, so that a long paste is
/// refused rather than cut.
const TOKEN_BYTES: usize = 256;
/// Room in the chat's field.
const CHAT_BYTES: usize = 128;

/// The section's state.
#[derive(Debug, Default)]
pub(super) struct PhoneSection {
    /// Whether a bot is saved; `None` until it is read.
    set: Option<bool>,
    /// The read was started.
    asked: bool,
    /// A test or a removal runs: the buttons wait for it.
    busy: bool,
    /// What the last press did.
    said: Option<Result<Key, Key>>,
    fields: Option<Fields>,
}

/// The fields and their subscriptions, which live and die with them.
#[derive(Debug)]
struct Fields {
    token: Entity<TextInput>,
    chat: Entity<TextInput>,
    /// The language their accessible names are in.
    language: Language,
    _events: [Subscription; 2],
}

impl PhoneSection {
    /// Overwrite the token typed: the page is left.
    pub(super) fn wipe(&mut self, cx: &mut App) {
        if let Some(fields) = &self.fields {
            fields.token.update(cx, TextInput::wipe);
        }
        self.said = None;
    }
}

/// What `problem` says.
fn words(problem: PhoneProblem) -> Key {
    match problem {
        PhoneProblem::BadToken => Key::PhoneBadToken,
        PhoneProblem::BadChat => Key::PhoneBadChat,
        PhoneProblem::Unreachable => Key::PhoneUnreachable,
        PhoneProblem::NotKept => Key::PhoneNotKept,
    }
}

impl SettingsView {
    /// The section; none in a build that sends nothing.
    pub(super) fn phone_section(
        &mut self,
        services: &UiServices,
        palette: &Palette,
        cx: &mut Context<'_, Self>,
    ) -> Option<Div> {
        let phone = services.phone.clone()?;
        let language = locale::language(cx);
        if !self.phone.asked {
            self.read_phone(Arc::clone(&phone), cx);
        }
        let (token, chat) = self.phone_fields(language, cx);
        let typed = token.read(cx).with_secret(|typed| !typed.is_empty())
            && !chat.read(cx).text().trim().is_empty();
        let set = self.phone.set == Some(true);
        let on = if set { Key::PhoneOn } else { Key::PhoneNote };
        let said = self.phone.said.map(|said| match said {
            Ok(key) => note(text(key, language), palette)
                .debug_selector(|| "phone-done".to_owned())
                .into_any_element(),
            Err(key) => error_note("phone-problem", text(key, language), palette)
                .debug_selector(|| "phone-problem".to_owned())
                .into_any_element(),
        });
        let mut buttons = div().flex().flex_wrap().justify_end().gap(px(spacing::S));
        if set {
            let forget = Arc::clone(&phone);
            buttons = buttons.child(self.phone_button(
                ("phone-forget", Key::PhoneForget),
                palette,
                cx,
                move |view, cx| view.forget_phone(Arc::clone(&forget), cx),
            ));
        }
        if typed {
            buttons = buttons.child(self.phone_button(
                ("phone-test", Key::PhoneTest),
                palette,
                cx,
                move |view, cx| view.set_phone(Arc::clone(&phone), cx),
            ));
        }
        let panel = settings_panel(palette)
            .debug_selector(|| "phone-section".to_owned())
            .child(section_title(
                text(Key::PhoneTitle, language),
                None,
                palette,
            ))
            .child(note(text(on, language), palette))
            .child(field(
                text(Key::PhoneToken, language),
                token,
                FieldMessage::Help(text(Key::PhoneTokenHelp, language).into()),
                palette,
            ))
            .child(field(
                text(Key::PhoneChat, language),
                chat,
                FieldMessage::Help(text(Key::PhoneChatHelp, language).into()),
                palette,
            ))
            .child(buttons)
            .children(said);
        Some(panel)
    }

    /// The button `name` of the section, which does `act`; it waits while
    /// another press runs.
    fn phone_button(
        &mut self,
        (id, label): (&'static str, Key),
        palette: &Palette,
        cx: &mut Context<'_, Self>,
        act: impl Fn(&mut Self, &mut Context<'_, Self>) + 'static,
    ) -> Stateful<Div> {
        let label = text(label, locale::language(cx));
        let busy = self.phone.busy;
        let element = button(id, label, ButtonKind::Secondary, busy, palette);
        let focus = self.focus.get(id, 0, cx);
        self.focusable(element, &focus, radius::MD, palette)
            .debug_selector(move || id.to_owned())
            .on_click(cx.listener(move |view, _, _, cx| {
                if !view.phone.busy {
                    act(view, cx);
                }
            }))
    }

    /// The two fields, made at the first draw and named in `language`.
    fn phone_fields(
        &mut self,
        language: Language,
        cx: &mut Context<'_, Self>,
    ) -> (Entity<TextInput>, Entity<TextInput>) {
        if let Some(fields) = &mut self.phone.fields {
            if fields.language != language {
                fields.language = language;
                for (input, label) in [
                    (&fields.token, Key::PhoneToken),
                    (&fields.chat, Key::PhoneChat),
                ] {
                    input.update(cx, |input, cx| {
                        input.set_labels("", text(label, language), cx);
                    });
                }
            }
            return (fields.token.clone(), fields.chat.clone());
        }
        let name = text(Key::PhoneToken, language);
        let token = cx.new(|cx| TextInput::secret("", name, TOKEN_BYTES, cx));
        let name = text(Key::PhoneChat, language);
        let chat = cx.new(|cx| TextInput::plain("", name, CHAT_BYTES, cx));
        let events = [&token, &chat].map(|input| {
            cx.subscribe(input, |view, _, event: &TextInputEvent, cx| {
                if matches!(event, TextInputEvent::Changed) {
                    view.phone.said = None;
                    cx.notify();
                }
            })
        });
        self.phone.fields = Some(Fields {
            token: token.clone(),
            chat: chat.clone(),
            language,
            _events: events,
        });
        (token, chat)
    }

    /// Read whether a bot is saved.
    fn read_phone(&mut self, phone: Arc<PhoneNotices>, cx: &mut Context<'_, Self>) {
        self.phone.asked = true;
        cx.spawn(async move |view, cx| {
            let set = cx
                .background_executor()
                .spawn(async move { phone.is_set() })
                .await;
            // The view may be gone.
            let _ = view.update(cx, |view, cx| {
                match set {
                    Ok(set) => view.phone.set = Some(set),
                    Err(problem) => view.phone.said = Some(Err(words(problem))),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Send a test with what is typed, and save it once it arrived.
    fn set_phone(&mut self, phone: Arc<PhoneNotices>, cx: &mut Context<'_, Self>) {
        let Some(fields) = &self.phone.fields else {
            return;
        };
        let chat = fields.chat.read(cx).text().to_owned();
        // A copy: the field keeps the token for another try.
        let token = fields
            .token
            .read(cx)
            .with_secret(|typed| Secret::new(typed.trim()));
        let test = text(Key::PhoneTestText, locale::language(cx));
        self.change_phone(
            cx,
            move || phone.set(&token, &chat, test),
            (true, Key::PhoneSaved),
        );
    }

    /// Forget the bot.
    fn forget_phone(&mut self, phone: Arc<PhoneNotices>, cx: &mut Context<'_, Self>) {
        self.change_phone(cx, move || phone.forget(), (false, Key::PhoneForgotten));
    }

    /// Run `change` off the UI thread; once done, a bot is saved or not and
    /// the section says so.
    fn change_phone(
        &mut self,
        cx: &mut Context<'_, Self>,
        change: impl FnOnce() -> Result<(), PhoneProblem> + Send + 'static,
        (set, done): (bool, Key),
    ) {
        self.phone.busy = true;
        self.phone.said = None;
        cx.notify();
        cx.spawn(async move |view, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { change() })
                .await;
            // The view may be gone.
            let _ = view.update(cx, |view, cx| {
                view.phone.busy = false;
                if result.is_ok() {
                    view.phone.wipe(cx);
                    view.phone.set = Some(set);
                }
                view.phone.said = Some(result.map(|()| done).map_err(words));
                cx.notify();
            });
        })
        .detach();
    }
}

#[cfg(test)]
#[path = "phone_notices_tests.rs"]
pub(super) mod tests;
