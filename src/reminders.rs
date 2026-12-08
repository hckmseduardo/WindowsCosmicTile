use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Countdown {
    #[default]
    Idle,
    Running(Instant),
    Paused(Duration),
    Finished,
}

#[derive(Default)]
pub struct Reminders {
    pub countdown: Countdown,
    pub timer_length: Duration,
    pub timer_alert: bool,
    pub water_alert: bool,
    water_due: Option<Instant>,
    water_interval: Option<Duration>,
}

impl Reminders {
    pub fn timer_remaining(&self, now: Instant, duration: Duration) -> Duration {
        match self.countdown {
            Countdown::Idle => duration,
            Countdown::Running(deadline) => deadline.saturating_duration_since(now),
            Countdown::Paused(remaining) => remaining,
            Countdown::Finished => Duration::ZERO,
        }
    }

    pub fn toggle_timer(&mut self, now: Instant, duration: Duration) {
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
            Countdown::Running(deadline) => Countdown::Paused(deadline - now),
            Countdown::Paused(remaining) => Countdown::Running(now + remaining),
        };
    }

    pub fn reset_timer(&mut self) {
        self.countdown = Countdown::Idle;
        self.timer_length = Duration::ZERO;
        self.timer_alert = false;
    }

    pub fn set_water_interval(&mut self, interval: Option<Duration>, now: Instant) {
        if self.water_interval != interval {
            self.water_interval = interval;
            self.water_due = interval.map(|duration| now + duration);
            self.water_alert = false;
        }
    }

    pub fn update(&mut self, now: Instant) {
        if matches!(self.countdown, Countdown::Running(deadline) if now >= deadline) {
            self.countdown = Countdown::Finished;
            self.timer_alert = true;
        }
        if let (Some(due), Some(interval)) = (self.water_due, self.water_interval) {
            if now >= due {
                self.water_alert = true;
                // Intervals are whole minutes. Keep the original cadence after a delayed tick.
                let late = now - due;
                let remainder =
                    Duration::new(late.as_secs() % interval.as_secs(), late.subsec_nanos());
                self.water_due = Some(now + (interval - remainder));
            }
        }
    }

    pub fn water_remaining(&self, now: Instant) -> Option<Duration> {
        self.water_due
            .map(|deadline| deadline.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn countdown_pauses_and_alerts_once_per_run() {
        let start = Instant::now();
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
        let start = Instant::now();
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
