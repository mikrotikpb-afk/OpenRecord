//! A recorded show that goes live and ends by itself, as the rules that do
//! it.

use crate::ids::RuleId;
use crate::studio::{CanvasTarget, StudioCanvas};

use super::action::{Action, Command};
use super::condition::{Check, Condition, Group, Join, StreamState, Test};
use super::moment::{Date, Weekdays};
use super::places::ItemRef;
use super::rule::Rule;

/// Minutes in a day.
const DAY_MINUTES: u16 = 24 * 60;

/// How long the stream stays on the last picture of the video.
const AFTER_VIDEO_MS: u32 = 4_000;

/// The least time between two runs of a rule: a stream the user ends in the
/// minute it began does not begin again.
const COOLDOWN_MS: u32 = 120_000;

/// How many minutes before the start what it needs is looked at.
const CHECKED_BEFORE: u16 = 10;

/// When a video goes live, and until when at the latest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Show {
    /// Its name: the group of its rules.
    pub name: String,
    /// The video, in the scene that goes on air.
    pub video: ItemRef,
    /// The minute it starts, since midnight.
    pub start: u16,
    /// The minute it ends at the latest, the same day.
    pub end: u16,
    /// The days of the week it is on.
    pub days: Weekdays,
    /// The only day it is on, if there is one.
    pub date: Option<Date>,
    /// Whether it is recorded too.
    pub records: bool,
}

impl Show {
    /// Whether it starts and ends the same day, in this order.
    #[must_use]
    pub const fn is_in_order(&self) -> bool {
        self.start < self.end && self.end < DAY_MINUTES
    }

    /// Its rules, on, called `names`: it goes live, it ends with its video,
    /// and it ends at the latest time, in case the video could not be read.
    /// The last two touch no other stream: the scene of the video must be on
    /// air. A fourth looks for what would spoil it some minutes before, unless
    /// that is the day before. Each needs an identifier, and the collection of
    /// the scene it names.
    #[must_use]
    pub fn rules(&self, names: [String; 4]) -> Vec<Rule> {
        let mut start = self.at(self.start, self.start + 1);
        let mut end = self.at(self.start, self.end);
        let mut latest = self.at(self.end, (self.end + 1) % DAY_MINUTES);
        let video = self.video.clone();
        end.push(Test::VideoEnded { item: video });
        for when in [&mut end, &mut latest] {
            when.push(Test::Stream(StreamState::Live));
            when.push(Test::SceneOnAir {
                canvas: StudioCanvas::Pc,
                scene: self.video.scene.clone(),
            });
        }
        start.push(Test::Stream(StreamState::Live));
        let mut go = vec![Action::Do(Command::PickScene {
            canvases: CanvasTarget::Both,
            scene: self.video.scene.clone(),
        })];
        let mut stop = vec![Action::Do(Command::EndLive)];
        if self.records {
            go.push(Action::Do(Command::StartRecording));
            stop.push(Action::Do(Command::StopRecording));
        }
        go.push(Action::Do(Command::GoLive));
        let mut after = vec![Action::Wait { ms: AFTER_VIDEO_MS }];
        after.extend(stop.iter().cloned());
        let [first, second, third, fourth] = names;
        let mut rules = vec![
            self.rule(first, start, go),
            self.rule(second, end, after),
            self.rule(third, latest, stop),
        ];
        // It never takes the place of a stream that runs.
        if let Some(Condition::Check(live)) = rules[0].when.of.last_mut() {
            live.negated = true;
        }
        if let Some(before) = self.start.checked_sub(CHECKED_BEFORE) {
            let when = self.at(before, before + 1);
            rules.push(self.rule(fourth, when, vec![Action::Do(Command::CheckLive)]));
        }
        rules
    }

    /// From one minute to another, on its days.
    fn at(&self, from: u16, to: u16) -> Vec<Test> {
        let days = self.days;
        let mut when = vec![Test::Time { from, to, days }];
        when.extend(self.date.map(|day| Test::Dates { from: day, to: day }));
        when
    }

    fn rule(&self, name: String, when: Vec<Test>, then: Vec<Action>) -> Rule {
        let mut rule = Rule::new(RuleId::from_raw(0), name);
        rule.group.clone_from(&self.name);
        rule.enabled = true;
        rule.cooldown_ms = COOLDOWN_MS;
        let checks = when.into_iter().map(Check::new).map(Condition::Check);
        rule.when = Group {
            join: Join::All,
            of: checks.collect(),
        };
        rule.then = then;
        rule
    }
}

#[cfg(test)]
mod tests {
    use super::super::SceneRef;
    use super::*;
    use crate::ids::{SceneId, SceneItemId};

    fn show() -> Show {
        Show {
            name: "News".to_owned(),
            video: ItemRef {
                scene: SceneRef {
                    id: SceneId::from_raw(4),
                    name: "Tape".to_owned(),
                },
                id: SceneItemId::from_raw(7),
                name: "Episode".to_owned(),
            },
            start: 19 * 60,
            end: 20 * 60 + 30,
            days: Weekdays::from_bits(0b1),
            date: None,
            records: true,
        }
    }

    fn names() -> [String; 4] {
        ["start", "end", "latest", "check"].map(str::to_owned)
    }

    #[test]
    fn a_show_makes_rules_that_can_be_kept() {
        let rules = show().rules(names());
        for rule in &rules {
            assert_eq!(rule.check(), Ok(()), "{}", rule.name);
            assert!(rule.enabled);
            assert_eq!(rule.group, "News");
        }
        let [start, end, latest, check] = &rules[..] else {
            panic!("{} rules", rules.len());
        };
        assert!(!check.names_scenes());
        assert_eq!(check.then, [Action::Do(Command::CheckLive)]);
        let Test::Time { from, .. } = check.when.checks()[0].test else {
            panic!("not a time");
        };
        assert_eq!(from, 18 * 60 + 50);
        // It records before it goes live, and only when nothing is live.
        assert!(matches!(
            start.then[0],
            Action::Do(Command::PickScene { .. })
        ));
        assert_eq!(start.then[1], Action::Do(Command::StartRecording));
        assert_eq!(start.then[2], Action::Do(Command::GoLive));
        let negated: Vec<bool> = start.when.checks().iter().map(|c| c.negated).collect();
        assert_eq!(negated, [false, true]);
        assert!(end.when.checks().iter().all(|check| !check.negated));
        // The picture stays a moment, except at the latest end.
        assert!(matches!(end.then[0], Action::Wait { .. }));
        assert_eq!(latest.then[0], Action::Do(Command::EndLive));
        assert_eq!(end.then[1..], latest.then);
    }

    #[test]
    fn a_show_of_one_day_is_on_that_day_only() {
        let day = Date::new(2027, 1, 4).unwrap();
        let once = Show {
            date: Some(day),
            records: false,
            ..show()
        };
        for rule in once.rules(names()) {
            let dated = Test::Dates { from: day, to: day };
            assert_eq!(rule.when.checks()[1].test, dated);
            assert!(!rule.then.contains(&Action::Do(Command::StartRecording)));
        }
    }

    #[test]
    fn it_ends_the_day_it_starts() {
        let at = |start, end| Show {
            start,
            end,
            ..show()
        };
        assert!(at(0, DAY_MINUTES - 1).is_in_order());
        assert!(!at(60, 60).is_in_order());
        assert!(!at(23 * 60, 30).is_in_order());
        // The last minute of the day can be the latest end.
        let rules = at(0, DAY_MINUTES - 1).rules(names());
        assert_eq!(rules.len(), 3, "the check would be the day before");
        assert!(rules.iter().all(|rule| rule.check().is_ok()));
    }
}
