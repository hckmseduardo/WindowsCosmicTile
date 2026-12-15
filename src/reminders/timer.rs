use serde::{Deserialize, Serialize};
use std::time::{Duration, SystemTime};
use url::Url;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Countdown {
    #[default]
    Idle,
    Running(SystemTime),
    Paused(Duration),
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderTimer {
    pub id: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub minutes: u32,
    pub countdown: Countdown,
    pub length: Duration,
    pub hidden: bool,
    pub link: String,
}

impl ReminderTimer {
    pub fn new(id: u64, minutes: u32) -> Self {
        Self {
            id,
            name: String::new(),
            minutes: minutes.clamp(1, 999),
            countdown: Countdown::Idle,
            length: Duration::ZERO,
            hidden: false,
            link: String::new(),
        }
    }

    pub fn restore(&mut self, now: SystemTime) {
        self.minutes = self.minutes.clamp(1, 999);
        if self.length > Duration::from_secs(999 * 60) {
            self.reset();
        }
        match self.countdown {
            Countdown::Running(end) => {
                self.countdown = Countdown::Running(end.min(now + self.length))
            }
            Countdown::Paused(left) => self.countdown = Countdown::Paused(left.min(self.length)),
            _ => {}
        }
    }

    pub fn remaining(&self, now: SystemTime) -> Duration {
        match self.countdown {
            Countdown::Idle => Duration::from_secs(u64::from(self.minutes) * 60),
            Countdown::Running(end) => end.duration_since(now).unwrap_or_default(),
            Countdown::Paused(left) => left,
            Countdown::Finished => Duration::ZERO,
        }
    }

    pub fn toggle(&mut self, now: SystemTime) {
        match self.countdown {
            Countdown::Idle | Countdown::Finished => {
                self.length = Duration::from_secs(u64::from(self.minutes) * 60);
                self.countdown = Countdown::Running(now + self.length);
            }
            Countdown::Running(end) if now < end => {
                self.countdown = Countdown::Paused(end.duration_since(now).unwrap_or_default());
            }
            Countdown::Running(_) => {}
            Countdown::Paused(left) => self.countdown = Countdown::Running(now + left),
        }
    }

    pub fn reset(&mut self) {
        self.countdown = Countdown::Idle;
        self.length = Duration::ZERO;
    }

    pub fn finish_if_due(&mut self, now: SystemTime) {
        if matches!(self.countdown, Countdown::Running(end) if now >= end) {
            self.countdown = Countdown::Finished;
            self.hidden = false;
        }
    }

    pub fn completion_url(&self) -> Option<String> {
        if self.countdown == Countdown::Finished {
            web_url(&self.link)
        } else {
            None
        }
    }
}

pub fn web_url(text: &str) -> Option<String> {
    let text = text.trim();
    let (scheme, address) = text.split_once("://")?;
    if !(scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
        || address.starts_with('/')
        || text
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let url = Url::parse(text).ok()?;
    (url.has_host() && url.username().is_empty() && url.password().is_none())
        .then(|| url.to_string())
}
