use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Countdown {
    #[default]
    Idle,
    Running(SystemTime),
    Paused(Duration),
    Finished,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reminders {
    pub countdown: Countdown,
    pub timer_length: Duration,
    pub timer_hidden: bool,
    pub timer_alert: bool,
    pub water_alert: bool,
    last_water_notification: Option<SystemTime>,
    water_due: Option<SystemTime>,
    water_interval: Option<Duration>,
}

impl Reminders {
    pub fn restore(
        &mut self,
        timer_enabled: bool,
        water_interval: Option<Duration>,
        now: SystemTime,
    ) {
        if !timer_enabled || self.timer_length > Duration::from_secs(999 * 60) {
            self.reset_timer();
        }
        if !timer_enabled {
            self.timer_hidden = false;
        }
        // Bound the first interval if the system clock moved backwards between launches.
        if let Countdown::Running(deadline) = self.countdown {
            self.countdown = Countdown::Running(deadline.min(now + self.timer_length));
        }
        if let Countdown::Paused(remaining) = self.countdown {
            self.countdown = Countdown::Paused(remaining.min(self.timer_length));
        }
        self.set_water_interval(water_interval, now);
        self.water_due = water_interval
            .map(|interval| self.water_due.unwrap_or(now + interval).min(now + interval));
        self.update(now);
    }

    pub fn timer_remaining(&self, now: SystemTime, duration: Duration) -> Duration {
        match self.countdown {
            Countdown::Idle => duration,
            Countdown::Running(deadline) => deadline.duration_since(now).unwrap_or_default(),
            Countdown::Paused(remaining) => remaining,
            Countdown::Finished => Duration::ZERO,
        }
    }

    pub fn toggle_timer(&mut self, now: SystemTime, duration: Duration) {
        self.countdown = match self.countdown {
            Countdown::Idle | Countdown::Finished => {
                self.timer_length = duration;
                self.timer_alert = false;
                Countdown::Running(now + duration)
            }
            Countdown::Running(deadline) if now >= deadline => {
                self.timer_alert = true;
                Countdown::Finished
            }
            Countdown::Running(deadline) => {
                Countdown::Paused(deadline.duration_since(now).unwrap_or_default())
            }
            Countdown::Paused(remaining) => Countdown::Running(now + remaining),
        };
    }

    pub fn reset_timer(&mut self) {
        self.countdown = Countdown::Idle;
        self.timer_length = Duration::ZERO;
        self.timer_alert = false;
    }

    pub fn set_water_interval(&mut self, interval: Option<Duration>, now: SystemTime) {
        if self.water_interval != interval {
            self.water_interval = interval;
            self.water_due = interval.map(|duration| now + duration);
            self.water_alert = false;
        }
    }

    pub fn update(&mut self, now: SystemTime) {
        if matches!(self.countdown, Countdown::Running(deadline) if now >= deadline) {
            self.countdown = Countdown::Finished;
            self.timer_alert = true;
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

    pub fn water_remaining(&self, now: SystemTime) -> Option<Duration> {
        self.water_due
            .map(|deadline| deadline.duration_since(now).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reopen(
        state: &Reminders,
        enabled: bool,
        interval: Option<Duration>,
        now: SystemTime,
    ) -> Reminders {
        let saved = serde_json::to_vec(state).unwrap();
        let mut restored: Reminders = serde_json::from_slice(&saved).unwrap();
        restored.restore(enabled, interval, now);
        restored
    }

    #[test]
    fn relaunch_counts_time_offline_and_coalesces_overdue_alerts() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let minute = Duration::from_secs(60);
        let mut state = Reminders::default();
        state.set_water_interval(Some(minute), start);
        state.toggle_timer(start, minute * 2);
        state.timer_hidden = true;

        let later = start + Duration::from_secs(90);
        let mut state = reopen(&state, true, Some(minute), later);
        assert_eq!(state.timer_remaining(later, minute * 3), minute / 2);
        assert_eq!(state.timer_length, minute * 2);
        assert!(state.timer_hidden && state.water_alert && !state.timer_alert);
        assert_eq!(state.last_water_notification, Some(later));
        assert_eq!(state.water_remaining(later), Some(minute / 2));
        state.water_alert = false;
        let state = reopen(&state, true, Some(minute), later);
        assert!(!state.water_alert);
        assert_eq!(state.last_water_notification, Some(later));

        let overdue = later + minute * 100;
        let mut state = reopen(&state, true, Some(minute), overdue);
        assert!(state.timer_alert && state.water_alert);
        assert_eq!(state.countdown, Countdown::Finished);
        assert_eq!(state.water_remaining(overdue), Some(minute / 2));
        assert_eq!(reopen(&state, true, Some(minute), overdue), state);
        state.timer_alert = false;
        state.water_alert = false;
        assert_eq!(reopen(&state, true, Some(minute), overdue), state);
    }

    #[test]
    fn pause_reset_and_configuration_survive_relaunch() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let minute = Duration::from_secs(60);
        // Old preferences have no runtime snapshot. Start an enabled water schedule once.
        let mut state = reopen(&Reminders::default(), true, Some(minute), start);
        assert_eq!(state.countdown, Countdown::Idle);
        assert_eq!(state.water_remaining(start), Some(minute));
        state.toggle_timer(start, minute);
        state.toggle_timer(start + minute / 4, minute);
        let later = start + minute * 24;
        let mut state = reopen(&state, true, Some(minute * 3), later);
        assert_eq!(state.countdown, Countdown::Paused(minute * 3 / 4));
        assert_eq!(state.water_remaining(later), Some(minute * 3));
        assert!(!state.water_alert && !state.timer_alert);
        state.toggle_timer(later, minute * 2);
        assert_eq!(state.countdown, Countdown::Running(later + minute * 3 / 4));
        let disabled = reopen(&state, false, None, later + minute * 10);
        assert_eq!(disabled.countdown, Countdown::Idle);
        assert!(disabled.water_due.is_none() && !disabled.water_alert && !disabled.timer_alert);
        state.reset_timer();
        assert_eq!(reopen(&state, true, None, later).countdown, Countdown::Idle);
    }

    #[test]
    fn countdown_pauses_and_alerts_once_per_run() {
        let start = SystemTime::now();
        let duration = Duration::from_secs(60);
        let mut reminders = Reminders::default();
        reminders.toggle_timer(start, duration);
        reminders.toggle_timer(start + Duration::from_millis(12_250), duration);
        let later = start + Duration::from_secs(120);
        reminders.update(later);
        assert_eq!(
            reminders.timer_remaining(later, duration),
            Duration::from_millis(47_750)
        );
        reminders.toggle_timer(later, duration);
        reminders.update(later + Duration::from_millis(47_750));
        assert_eq!(reminders.countdown, Countdown::Finished);
        assert!(reminders.timer_alert);
        reminders.timer_alert = false;
        reminders.update(later + duration);
        assert!(!reminders.timer_alert);
        reminders.toggle_timer(later + duration, duration);
        assert!(matches!(reminders.countdown, Countdown::Running(_)));
        reminders.reset_timer();
        reminders.update(later + duration * 3);
        assert_eq!(reminders.countdown, Countdown::Idle);
        assert!(!reminders.timer_alert);
    }

    #[test]
    fn water_reminders_repeat_without_changing_the_countdown() {
        let start = SystemTime::now();
        let interval = Duration::from_secs(60);
        let mut reminders = Reminders::default();
        reminders.set_water_interval(Some(interval), start);
        reminders.toggle_timer(start, interval);
        let late = start + Duration::from_millis(190_500);
        reminders.update(late);
        assert!(reminders.water_alert && reminders.timer_alert);
        assert_eq!(
            reminders.water_remaining(late),
            Some(Duration::from_millis(49_500))
        );
        reminders.water_alert = false;
        reminders.set_water_interval(Some(interval), late);
        reminders.update(late);
        assert!(!reminders.water_alert && reminders.timer_alert);
        let next = start + interval * 4;
        reminders.update(next);
        assert!(reminders.water_alert);
        reminders.set_water_interval(Some(interval * 5), next);
        assert_eq!(reminders.water_remaining(next), Some(interval * 5));
        assert!(!reminders.water_alert);
        reminders.set_water_interval(None, next);
        reminders.update(next + interval * 6);
        assert_eq!(reminders.water_remaining(next), None);
        assert!(!reminders.water_alert && reminders.timer_alert);
    }
}
