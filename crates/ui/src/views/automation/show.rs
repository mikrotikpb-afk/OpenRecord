//! Scheduling a recorded show (ADR-0466): a short form that makes the rules
//! of a [`Show`]. They are rules like the others afterwards: each can be
//! edited, and their group turned off together.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{div, prelude::*, AnyElement, Context, Div, SharedString};
use openrecord_application::ports::scenes::CollectionKey;
use openrecord_application::services::automation::AutomationService;
use openrecord_domain::automation::{
    limits, parse_minute, Automation, Date, ItemRef, Rule, Show, Weekdays,
};
use openrecord_domain::ids::RuleId;
use openrecord_domain::scene::{ItemContent, SceneCollection};
use openrecord_domain::source::SourceKind;

use super::choices::Choices;
use super::controls::line;
use super::draw_checks::{with_chosen, DATE, DAYS, NAME, TIME};
use super::{open_collection, AutomationView, Said};
use crate::components::{ButtonKind, FieldMessage};
use crate::locale::{say, say_with, Key, Sentence};
use crate::services::UiServices;
use crate::theme::Palette;
use crate::tokens::{px, spacing};
use crate::views::settings::{note, row, section_title, settings_panel};

/// Characters of the name: what says which rule it is comes after it.
const SHOW_NAME: usize = 50;

/// The rules of a show.
const RULES: [Key; 4] = [
    Key::AutomationShowGoes,
    Key::AutomationShowEnds,
    Key::AutomationShowLatest,
    Key::AutomationShowChecked,
];

/// What is chosen for the show being scheduled; its texts are in the
/// fields.
#[derive(Debug)]
pub(super) struct Planning {
    video: Option<ItemRef>,
    days: Weekdays,
    records: bool,
}

impl AutomationView {
    /// Open the form.
    pub(super) fn plan_show(&mut self, cx: &mut Context<'_, Self>) {
        self.planning = Some(Planning {
            video: None,
            days: Weekdays::ALL,
            records: true,
        });
        self.deleting = None;
        self.rebuilt(cx);
        self.pending_focus = Some(self.handle("show-back", cx));
    }

    /// Close it; the keyboard goes back to its button.
    fn close_show(&mut self, cx: &mut Context<'_, Self>) {
        self.planning = None;
        self.fields.clear();
        self.pending_focus = Some(self.handle("show-new", cx));
        cx.notify();
    }

    fn change_plan(&mut self, change: impl FnOnce(&mut Planning), cx: &mut Context<'_, Self>) {
        if let Some(planning) = &mut self.planning {
            change(planning);
            self.edited(cx);
        }
    }

    /// The show as it is typed, or what is wrong with it.
    fn typed_show(&self, scenes: &SceneCollection, cx: &Context<'_, Self>) -> Result<Show, Key> {
        let typed = |id: &str| {
            let field = self.fields.get(id);
            field.map_or_else(String::new, |field| {
                field.input.read(cx).text().trim().to_owned()
            })
        };
        let planning = self.planning.as_ref().ok_or(Key::AutomationShowNoVideo)?;
        let name = typed("show-name");
        if name.is_empty() || name.chars().count() > SHOW_NAME {
            return Err(Key::AutomationShowWrongName);
        }
        let video = planning.video.clone();
        let video = video.ok_or(Key::AutomationShowNoVideo)?;
        plays_to_its_end(scenes, &video)?;
        let minute = |id| parse_minute(&typed(id)).ok_or(Key::AutomationShowWrongTimes);
        let (start, end) = (minute("show-start")?, minute("show-end")?);
        let day = typed("show-day");
        let date = if day.is_empty() {
            None
        } else {
            Some(parse_day(&day).ok_or(Key::AutomationShowWrongDay)?)
        };
        let show = Show {
            name,
            video,
            start,
            end,
            days: if date.is_some() {
                Weekdays::ALL
            } else {
                planning.days
            },
            date,
            records: planning.records,
        };
        if show.days.is_empty() {
            return Err(Key::AutomationWrongNoDay);
        }
        if !show.is_in_order() {
            return Err(Key::AutomationShowWrongTimes);
        }
        Ok(show)
    }

    /// Keep the rules of the show, in the place of those of the same name.
    pub(super) fn save_show(&mut self, cx: &mut Context<'_, Self>) {
        let (key, scenes) = open_collection(cx);
        let show = match self.typed_show(&scenes, cx) {
            Ok(show) => show,
            Err(why) => {
                self.said = Some(Said::Wrong(Sentence::new(why)));
                cx.notify();
                return;
            }
        };
        let names = RULES.map(|rule| say_with(rule, &[("name", &show.name)]));
        let mut made = show.rules(names.clone());
        for rule in made.iter_mut().filter(|rule| rule.names_scenes()) {
            rule.collection = key.as_ref().map(CollectionKey::as_str).map(str::to_owned);
        }
        let done = Sentence::new(Key::AutomationShowSaved).with("name", show.name.clone());
        let group = show.name;
        self.change(
            move |rules: &mut Automation| {
                let held = &mut rules.rules;
                held.retain(|rule| rule.group != group || !names.contains(&rule.name));
                for mut rule in made {
                    rule.id = rules.new_id();
                    rules.put(rule);
                }
            },
            Some(done),
            Self::close_show,
            cx,
        );
    }

    /// The button that opens the form, while there is room for its rules.
    pub(super) fn show_button(
        &mut self,
        rules: &Automation,
        palette: &Palette,
        cx: &mut Context<'_, Self>,
    ) -> Option<AnyElement> {
        (rules.rules.len() + RULES.len() <= limits::RULES).then(|| {
            self.button(
                "show-new",
                (
                    say(Key::AutomationShowNew),
                    say(Key::AutomationShowNew).to_owned(),
                ),
                ButtonKind::Secondary,
                palette,
                cx,
                Self::plan_show,
            )
        })
    }

    /// The form, from top to bottom.
    pub(super) fn show_form(
        &mut self,
        service: &Arc<AutomationService>,
        palette: &Palette,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let rules = service.rules();
        let choices = Choices::of(cx.global::<UiServices>(), &rules, RuleId::from_raw(0));
        let Some(planning) = &mut self.planning else {
            return Vec::new();
        };
        if planning.video.is_none() {
            planning.video = choices.videos.first().map(|video| video.value.clone());
        }
        let (video, days) = (planning.video.clone(), planning.days);
        let records = planning.records;
        let back = self.button(
            "show-back",
            (
                say(Key::AutomationBack),
                say(Key::AutomationBack).to_owned(),
            ),
            ButtonKind::Quiet,
            palette,
            cx,
            Self::close_show,
        );
        let mut panel = settings_panel(palette)
            .child(line().child(back))
            .child(section_title(say(Key::AutomationShowNew), None, palette))
            .child(note(say(Key::AutomationShowNote), palette));
        if !rules.on {
            panel = panel.child(note(say(Key::AutomationShowOff), palette));
        }
        if service.is_resting() {
            panel = panel.child(note(say(Key::AutomationResting), palette));
        }
        let Some(video) = video else {
            let none = note(say(Key::AutomationShowNoVideo), palette);
            return vec![panel.child(none).into_any_element()];
        };
        let mut texts = div().flex().flex_wrap().gap(px(spacing::M));
        for (id, name, width) in [
            ("show-name", Key::AutomationShowName, 2.0 * NAME),
            ("show-start", Key::AutomationShowStart, TIME),
            ("show-end", Key::AutomationShowEnd, TIME),
            ("show-day", Key::AutomationShowDay, DATE),
        ] {
            texts = texts.child(self.show_field(id, name, width, palette, cx));
        }
        let record = self.switch(
            "show-record",
            say(Key::AutomationShowRecord).to_owned(),
            records,
            palette,
            cx,
            |view, cx| view.change_plan(|plan| plan.records = !plan.records, cx),
        );
        let save = self.button(
            "show-save",
            (
                say(Key::AutomationSave),
                say(Key::AutomationSave).to_owned(),
            ),
            ButtonKind::Primary,
            palette,
            cx,
            Self::save_show,
        );
        let panel = panel
            .child(self.show_video(&choices, &video, palette, cx))
            .child(texts)
            .child(self.show_days(days, palette, cx))
            .child(row(
                say(Key::AutomationShowRecord),
                say(Key::AutomationShowRecordNote),
                Some(record),
                palette,
            ))
            .children(self.said_line(palette))
            .child(line().child(save));
        vec![panel.into_any_element()]
    }

    /// A text of the form under its name.
    fn show_field(
        &mut self,
        id: &str,
        name: Key,
        width: f32,
        palette: &Palette,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let read = Rc::new(|_: &mut Rule, _: &str| true);
        let input = self.field(id, move || say(name).to_owned(), "", width, cx, read);
        crate::components::field(say(name), input, FieldMessage::None, palette)
    }

    fn show_video(
        &mut self,
        choices: &Choices,
        video: &ItemRef,
        palette: &Palette,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let is = |one: &ItemRef| one.scene.id == video.scene.id && one.id == video.id;
        let (options, chosen, gone): (Vec<SharedString>, usize, bool) =
            with_chosen(&choices.videos, is, &video.name);
        let values: Vec<ItemRef> = choices.videos.iter().map(|v| v.value.clone()).collect();
        let list = self.select(
            "show-video",
            say(Key::AutomationShowVideo).to_owned(),
            &options,
            chosen,
            palette,
            cx,
            move |view, place, cx| {
                let place = place.checked_sub(usize::from(gone));
                if let Some(video) = place.and_then(|place| values.get(place)).cloned() {
                    view.change_plan(|plan| plan.video = Some(video), cx);
                }
            },
        );
        crate::components::field(
            say(Key::AutomationShowVideo),
            list,
            FieldMessage::None,
            palette,
        )
    }

    fn show_days(&mut self, days: Weekdays, palette: &Palette, cx: &mut Context<'_, Self>) -> Div {
        let mut chips = line();
        for (day, (short, name)) in (0_u8..).zip(DAYS) {
            chips = chips.child(self.chip(
                &format!("show-day-{day}"),
                (say(short), say(name).to_owned()),
                days.has(day),
                palette,
                cx,
                move |view, cx| view.change_plan(|plan| plan.days = plan.days.toggled(day), cx),
            ));
        }
        chips
    }
}

/// Whether the video of `item` has a file and an end: one that loops or is
/// paused would keep the stream until its latest end.
fn plays_to_its_end(scenes: &SceneCollection, item: &ItemRef) -> Result<(), Key> {
    let held = scenes.item(item.scene.id, item.id);
    let Some(ItemContent::Source(source)) = held.map(|held| &held.content) else {
        return Err(Key::AutomationShowNoVideo);
    };
    let (empty, endless) = match scenes.source(*source).map(|source| &source.kind) {
        Some(SourceKind::VideoFile(video)) => (video.file.is_none(), video.looping || video.paused),
        Some(SourceKind::MediaPlaylist(list)) => {
            (list.files.is_empty(), list.looping || list.paused)
        }
        _ => return Err(Key::AutomationShowNoVideo),
    };
    if empty {
        return Err(Key::AutomationShowNoFile);
    }
    if endless {
        return Err(Key::AutomationShowLoops);
    }
    Ok(())
}

/// A date written `2027-01-31` or `31/01/2027`.
fn parse_day(text: &str) -> Option<Date> {
    if !text.contains('/') {
        return Date::parse(text);
    }
    let parts: Vec<&str> = text.split('/').collect();
    let [day, month, year] = parts[..] else {
        return None;
    };
    Date::parse(&format!("{year}-{month}-{day}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_is_read_in_both_orders() {
        let day = Date::new(2027, 1, 31);
        for text in ["2027-01-31", "31/01/2027", "31/1/2027"] {
            assert_eq!(parse_day(text), day, "{text}");
        }
        for wrong in ["31/02/2027", "31/01", "tomorrow", "1/2/3/4"] {
            assert_eq!(parse_day(wrong), None, "{wrong}");
        }
    }
}
