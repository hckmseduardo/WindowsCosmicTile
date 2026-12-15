pub mod chart;

use chrono::{DateTime, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use std::rc::Rc;
use std::time::{Duration, SystemTime};

mod timer;

pub use timer::web_url;
pub use timer::Countdown;
pub use timer::ReminderTimer;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Drink {
    pub confirmed_at: SystemTime,
    pub milliliters: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hydration {
    pub serving_ml: u32,
    pub drinks: Rc<Vec<Drink>>,
}

impl Default for Hydration {
    fn default() -> Self {
        Self {
            serving_ml: 250,
            drinks: Rc::default(),
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct WaterTotals {
    pub today: u64,
    pub week: u64,
    pub all: u64,
}

impl Hydration {
    pub fn totals(&self, today: NaiveDate) -> WaterTotals {
        let mut totals = WaterTotals::default();
        for drink in self.drinks.iter() {
            let day = DateTime::<Local>::from(drink.confirmed_at).date_naive();
            let days_ago = (today - day).num_days();
            let ml = u64::from(drink.milliliters);
            totals.all += ml;
            if (0..7).contains(&days_ago) {
                totals.week += ml;
            }
            if days_ago == 0 {
                totals.today += ml;
            }
        }
        totals
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
struct LegacyTimer {
    countdown: Countdown,
    timer_length: Duration,
    timer_hidden: bool,
    timer_alert: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminders {
    pub timers: Vec<ReminderTimer>,
    #[serde(flatten, skip_serializing)]
    legacy_timer: LegacyTimer,
    pub water_alert: bool,
    pub hydration: Hydration,
    last_water_notification: Option<SystemTime>,
    water_due: Option<SystemTime>,
    water_interval: Option<Duration>,
}

impl Reminders {
    pub fn add_timer(&mut self, minutes: u32) -> u64 {
        let id = self.timers.iter().map(|timer| timer.id).max().unwrap_or(0) + 1;
        self.timers.push(ReminderTimer::new(id, minutes));
        id
    }

    pub fn restore(
        &mut self,
        legacy_timer_minutes: Option<u32>,
        water_interval: Option<Duration>,
        now: SystemTime,
    ) {
        let legacy = std::mem::take(&mut self.legacy_timer);
        if let Some(minutes) = legacy_timer_minutes.filter(|_| self.timers.is_empty()) {
            let mut timer = ReminderTimer::new(1, minutes);
            timer.countdown = legacy.countdown;
            timer.length = legacy.timer_length;
            timer.hidden = legacy.timer_hidden && !legacy.timer_alert;
            self.timers.push(timer);
        }
        for timer in &mut self.timers {
            timer.restore(now);
        }
        self.set_water_interval(water_interval, now);
        self.water_due = water_interval
            .map(|interval| self.water_due.unwrap_or(now + interval).min(now + interval));
        self.update(now);
    }

    pub fn set_water_interval(&mut self, interval: Option<Duration>, now: SystemTime) {
        if self.water_interval != interval {
            self.water_interval = interval;
            self.water_due = interval.map(|duration| now + duration);
            self.water_alert = false;
        }
    }

    pub fn update(&mut self, now: SystemTime) {
        for timer in &mut self.timers {
            timer.finish_if_due(now);
        }
        if let (Some(due), Some(interval)) = (self.water_due, self.water_interval) {
            if now >= due {
                self.water_alert = true;
                // Intervals are whole minutes. Keep the original cadence after a delayed tick.
                self.last_water_notification = Some(now);
                let late = now.duration_since(due).unwrap_or_default();
                let remainder =
                    Duration::new(late.as_secs() % interval.as_secs(), late.subsec_nanos());
                self.water_due = Some(now + (interval - remainder));
            }
        }
    }

    pub fn respond_to_water(&mut self, drank: bool, at: SystemTime) -> Option<u64> {
        if !self.water_alert {
            return None;
        }
        self.water_alert = false;
        if !drank {
            return None;
        }
        Rc::make_mut(&mut self.hydration.drinks).push(Drink {
            confirmed_at: at,
            milliliters: self.hydration.serving_ml,
        });
        let today = DateTime::<Local>::from(at).date_naive();
        Some(self.hydration.totals(today).today)
    }

    pub fn water_remaining(&self, now: SystemTime) -> Option<Duration> {
        self.water_due
            .map(|deadline| deadline.duration_since(now).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reopen(state: &Reminders) -> Reminders {
        serde_json::from_slice(&serde_json::to_vec(state).unwrap()).unwrap()
    }

    #[test]
    fn timers_finish_independently_and_offer_their_own_links() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let minute = Duration::from_secs(60);
        let mut state = Reminders::default();
        let links = [
            "https://example.org/tasks?view=day#next",
            "https://example.com/second",
            "file:///tmp/test",
        ];
        for (index, link) in links.iter().enumerate() {
            state.add_timer(index as u32 + 1);
            let timer = &mut state.timers[index];
            timer.link = (*link).to_owned();
            timer.toggle(start);
            timer.hidden = true;
        }
        state.timers[0].name = "Revisão do projeto".to_owned();
        state.timers[1].name = "Pausa".to_owned();
        state.timers[1].toggle(start + minute / 4);

        assert!(state
            .timers
            .iter()
            .all(|timer| timer.completion_url().is_none()));
        state.update(start + minute);
        assert_eq!(state.timers[0].completion_url().as_deref(), Some(links[0]));
        assert!(state.timers[1].completion_url().is_none());
        assert!(!state.timers[0].hidden && state.timers[1].hidden && state.timers[2].hidden);
        assert_eq!(state.timers[0].countdown, Countdown::Finished);
        assert_eq!(state.timers[1].countdown, Countdown::Paused(minute * 7 / 4));

        state.timers[0].hidden = true;
        let later = start + minute * 10;
        let mut state = reopen(&state);
        state.restore(None, None, later);
        assert_eq!(state.timers[0].name, "Revisão do projeto");
        assert_eq!(state.timers[1].name, "Pausa");
        assert!(state.timers[2].name.is_empty());
        assert!(state.timers[0].hidden && state.timers[1].hidden && !state.timers[2].hidden);
        assert_eq!(state.timers[2].countdown, Countdown::Finished);
        assert!(state.timers[2].completion_url().is_none());
        assert_eq!(state.timers[1].remaining(later), minute * 7 / 4);
        state.timers[1].toggle(later);
        state.update(later + minute * 7 / 4);
        assert_eq!(state.timers[1].completion_url().as_deref(), Some(links[1]));

        state.timers[0].toggle(later + minute * 3);
        state.timers[1].reset();
        assert!(state
            .timers
            .iter()
            .all(|timer| timer.completion_url().is_none()));
        state.update(later + minute * 4);
        assert_eq!(state.timers[0].completion_url().as_deref(), Some(links[0]));
        assert_eq!(state.timers[1].countdown, Countdown::Idle);
        assert_eq!(state.timers[1].link, links[1]);
    }

    #[test]
    fn relaunch_shows_an_overdue_timer_with_its_link_and_preserves_the_water_schedule() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let minute = Duration::from_secs(60);
        let mut state = Reminders::default();
        state.set_water_interval(Some(minute), start);
        state.add_timer(2);
        state.timers[0].link = "https://example.org/".to_owned();
        state.timers[0].toggle(start);
        state.timers[0].hidden = true;
        let mut state = reopen(&state);

        let later = start + Duration::from_secs(90);
        state.restore(None, Some(minute), later);
        assert_eq!(state.timers[0].remaining(later), minute / 2);
        assert!(state.timers[0].hidden && state.water_alert);
        assert_eq!(state.last_water_notification, Some(later));
        assert_eq!(state.water_remaining(later), Some(minute / 2));
        state.water_alert = false;

        let overdue = later + minute * 100;
        let mut state = reopen(&state);
        state.restore(None, Some(minute), overdue);
        assert!(!state.timers[0].hidden && state.water_alert);
        assert_eq!(state.timers[0].countdown, Countdown::Finished);
        assert_eq!(
            state.timers[0].completion_url().as_deref(),
            Some("https://example.org/")
        );
        assert_eq!(state.water_remaining(overdue), Some(minute / 2));
        let mut state = reopen(&state);
        state.restore(None, Some(minute), overdue);
        assert_eq!(
            state.timers[0].completion_url().as_deref(),
            Some("https://example.org/")
        );
        state.set_water_interval(None, overdue);
        assert!(state.water_due.is_none() && !state.water_alert);
    }

    #[test]
    fn restores_legacy_single_timer_with_its_original_duration_and_visibility() {
        let json = r#"{"countdown":{"Running":{"secs_since_epoch":220,"nanos_since_epoch":0}},"timer_length":{"secs":120,"nanos":0},"timer_hidden":true,"timer_alert":false}"#;
        let mut state: Reminders = serde_json::from_str(json).unwrap();
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(200);
        state.restore(Some(4), None, now);
        assert_eq!(state.timers.len(), 1);
        assert_eq!(state.timers[0].minutes, 4);
        assert_eq!(state.timers[0].remaining(now), Duration::from_secs(20));
        assert!(state.timers[0].hidden);
        state.update(now + Duration::from_secs(21));
        assert!(!state.timers[0].hidden);
        assert_eq!(state.timers[0].countdown, Countdown::Finished);
        state.timers.clear();
        assert!(reopen(&state).timers.is_empty());
    }

    #[test]
    fn completion_links_require_an_explicit_web_address() {
        for text in [
            "javascript:alert(1)",
            "file:///tmp/test",
            "https:///example.org",
            "https://a@b.test",
            "https://example.org/a b",
            "https://example.org/\0",
            "example.org",
        ] {
            assert_eq!(web_url(text), None);
        }
        assert_eq!(
            web_url(" https://example.org/page?q=1#tag ").as_deref(),
            Some("https://example.org/page?q=1#tag")
        );
    }

    #[test]
    fn only_confirmation_records_one_drink_and_preserves_the_schedule() {
        let mut state: Reminders = serde_json::from_str(r#"{"water_alert":false}"#).unwrap();
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let minute = Duration::from_secs(60);
        state.set_water_interval(Some(minute), start);
        state.update(start + minute);
        assert_eq!(state.respond_to_water(false, start + minute), None);
        assert_eq!(state.respond_to_water(true, start + minute), None);
        assert!(state.hydration.drinks.is_empty());

        let due = start + 2 * minute;
        let clicked = due + Duration::from_secs(15);
        state.update(due);
        assert_eq!(state.respond_to_water(true, clicked), Some(250));
        state.hydration.serving_ml = 400;
        assert_eq!(state.respond_to_water(true, clicked), None);
        let mut restored = reopen(&state);
        restored.restore(None, Some(minute), clicked);
        assert!(!restored.water_alert);
        assert_eq!(restored.water_due, Some(due + minute));
        restored.update(due + minute);
        restored.respond_to_water(true, due + minute);
        assert_eq!(
            *restored.hydration.drinks,
            vec![
                Drink {
                    confirmed_at: clicked,
                    milliliters: 250
                },
                Drink {
                    confirmed_at: due + minute,
                    milliliters: 400
                },
            ]
        );
    }

    #[test]
    fn totals_use_calendar_days_and_include_the_first_day_of_the_week() {
        use chrono::TimeZone;
        let mut state = Reminders::default();
        let today = NaiveDate::from_ymd_opt(2026, 12, 9).unwrap();
        for (day, hour, ml, total) in [
            (2, 23, 100, 100),
            (3, 0, 200, 200),
            (8, 23, 300, 300),
            (9, 0, 400, 400),
            (9, 1, 250, 650),
        ] {
            let at = Local.with_ymd_and_hms(2026, 12, day, hour, 0, 0).unwrap();
            state.water_alert = true;
            state.hydration.serving_ml = ml;
            assert_eq!(state.respond_to_water(true, at.into()), Some(total));
        }
        assert_eq!(
            state.hydration.totals(today),
            WaterTotals {
                today: 650,
                week: 1150,
                all: 1250
            }
        );
    }

    #[test]
    fn water_reminders_repeat_without_changing_the_countdown() {
        let start = SystemTime::now();
        let interval = Duration::from_secs(60);
        let mut reminders = Reminders::default();
        reminders.set_water_interval(Some(interval), start);
        reminders.add_timer(1);
        reminders.timers[0].toggle(start);
        let late = start + Duration::from_millis(190_500);
        reminders.update(late);
        assert!(reminders.water_alert && reminders.timers[0].countdown == Countdown::Finished);
        assert_eq!(
            reminders.water_remaining(late),
            Some(Duration::from_millis(49_500))
        );
        reminders.water_alert = false;
        reminders.set_water_interval(Some(interval), late);
        reminders.update(late);
        assert!(!reminders.water_alert && reminders.timers[0].countdown == Countdown::Finished);
        let next = start + interval * 4;
        reminders.update(next);
        assert!(reminders.water_alert);
        reminders.set_water_interval(Some(interval * 5), next);
        assert_eq!(reminders.water_remaining(next), Some(interval * 5));
        assert!(!reminders.water_alert);
        reminders.set_water_interval(None, next);
        reminders.update(next + interval * 6);
        assert_eq!(reminders.water_remaining(next), None);
        assert!(!reminders.water_alert && reminders.timers[0].countdown == Countdown::Finished);
    }
}
