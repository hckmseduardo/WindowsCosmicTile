mod appearance;
mod chart;

use chart::{ChartView, BREAKDOWN, BUCKETS, CHART, DATE, DAY, MONTH, NEXT, PREVIOUS, TODAY, WEEK};

use super::desktop::wide;
use crate::reminders::{Countdown, Reminders};
use chrono::{DateTime, Local, NaiveDate};
use cosmitile::i18n::Language;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    time::{Duration, Instant, SystemTime},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        LibraryLoader::GetModuleHandleW,
        SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_LEFT},
    },
    UI::{
        Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT},
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{EnableWindow, SetFocus, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::*,
    },
};

pub const OPEN_TIMER_SETTINGS: i32 = 200;
pub const OPEN_WATER_SETTINGS: i32 = 201;
const SHOW_TIMER: i32 = 202;
const TIMER_ACTION: i32 = 203;
const RESET: i32 = 204;
const DISMISS_ALERT: i32 = 205;
const CLOSE: i32 = 206;
const TOGGLE: i32 = 207;
const MINUS: i32 = 208;
const PLUS: i32 = 209;
const MINUTES: i32 = 210;

const SKIP_WATER: i32 = 211;
const SERVING: i32 = 212;
const SERVING_LABEL: i32 = 307;
const STATISTICS: i32 = 308;
const TOTALS: i32 = 309;
const HISTORY: i32 = 310;
const HEADING: i32 = 301;
const DETAIL: i32 = 302;
const MINUTES_LABEL: i32 = 303;
const UNIT: i32 = 304;
const STATUS: i32 = 305;
const CLOCK: i32 = 306;
const FONT_SLOT: i32 = 0;
const HEADING_FONT_SLOT: i32 = size_of::<isize>() as i32;
const VISUAL_SLOT: i32 = 2 * size_of::<isize>() as i32;
const PROGRESS_SLOT: i32 = 3 * size_of::<isize>() as i32;
const CLASS: &str = "WindowsCosmicTile.Reminders";

// Keep these values for the lifetime of the HWND so paint and input handlers can
// run without borrowing the tiling manager from inside a window callback.
const OFF: isize = 0;
const ON: isize = 1;
const RUNNING: isize = 2;
const FINISHED: isize = 3;

#[repr(usize)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    TimerSettings = 1,
    WaterSettings,
    Timer,
    TimerAlert,
    WaterAlert,
    Statistics,
}

impl Kind {
    fn from_value(value: usize) -> Self {
        match value {
            2 => Self::WaterSettings,
            3 => Self::Timer,
            4 => Self::TimerAlert,
            5 => Self::WaterAlert,
            6 => Self::Statistics,
            _ => Self::TimerSettings,
        }
    }

    fn settings(self) -> bool {
        matches!(
            self,
            Self::TimerSettings | Self::WaterSettings | Self::Statistics
        )
    }

    fn alert(self) -> bool {
        matches!(self, Self::TimerAlert | Self::WaterAlert)
    }

    fn title(self) -> &'static str {
        match self {
            Self::TimerSettings => "Floating timer",
            Self::WaterSettings => "Water reminder",
            Self::Statistics => "Hydration statistics",
            Self::Timer => "Timer",
            Self::TimerAlert => "Time is up",
            Self::WaterAlert => "Time to drink water",
        }
    }

    fn size(self) -> (i32, i32) {
        match self {
            Self::TimerSettings => (380, 232),
            Self::WaterSettings => (380, 420),
            Self::Statistics => (480, 416),
            Self::Timer => (280, 172),
            Self::TimerAlert => (378, 66),
            Self::WaterAlert => (398, 72),
        }
    }

    fn controls(self) -> &'static [(i32, [i32; 4])] {
        match self {
            Self::Statistics => &[],
            Self::TimerSettings => &[
                (HEADING, [66, 24, 222, 23]),
                (DETAIL, [66, 50, 278, 29]),
                (TOGGLE, [299, 26, 38, 23]),
                (MINUS, [20, 113, 34, 30]),
                (MINUTES_LABEL, [16, 87, 348, 17]),
                (MINUTES, [147, 120, 51, 17]),
                (PLUS, [326, 113, 34, 30]),
                (UNIT, [203, 119, 26, 18]),
                (TIMER_ACTION, [16, 157, 348, 36]),
                (SHOW_TIMER, [16, 200, 260, 23]),
                (CLOSE, [341, 23, 28, 28]),
            ],
            Self::WaterSettings => &[
                (HEADING, [66, 24, 222, 23]),
                (DETAIL, [66, 50, 278, 29]),
                (TOGGLE, [299, 26, 38, 23]),
                (MINUS, [20, 113, 34, 30]),
                (MINUTES_LABEL, [16, 87, 348, 17]),
                (MINUTES, [147, 120, 51, 17]),
                (PLUS, [326, 113, 34, 30]),
                (UNIT, [203, 119, 26, 18]),
                (STATUS, [16, 154, 348, 20]),
                (SERVING_LABEL, [16, 184, 245, 21]),
                (SERVING, [273, 181, 90, 24]),
                (STATISTICS, [16, 215, 348, 30]),
                (TOTALS, [16, 250, 348, 55]),
                (HISTORY, [16, 316, 348, 90]),
                (CLOSE, [341, 23, 28, 28]),
            ],
            Self::Timer => &[
                (HEADING, [51, 11, 184, 19]),
                (CLOCK, [15, 48, 250, 59]),
                (STATUS, [15, 135, 168, 24]),
                (TIMER_ACTION, [203, 133, 30, 28]),
                (RESET, [236, 133, 30, 28]),
                (CLOSE, [240, 5, 30, 28]),
            ],
            Self::TimerAlert => &[
                (HEADING, [58, 12, 256, 19]),
                (DETAIL, [58, 35, 256, 16]),
                (DISMISS_ALERT, [332, 18, 34, 30]),
            ],
            Self::WaterAlert => &[
                (HEADING, [58, 13, 171, 20]),
                (DETAIL, [58, 38, 171, 20]),
                (DISMISS_ALERT, [231, 20, 87, 32]),
                (SKIP_WATER, [324, 20, 62, 32]),
            ],
        }
    }

    fn control_ids(self) -> impl Iterator<Item = i32> {
        let chart_controls = if self == Self::Statistics {
            chart::CONTROLS
        } else {
            &[]
        };
        self.controls()
            .iter()
            .map(|&(id, _)| id)
            .chain(chart_controls.iter().copied())
    }
}

pub struct ReminderUi {
    pub timer_enabled: bool,
    pub water_enabled: bool,
    pub timer_minutes: u32,
    pub water_minutes: u32,
    owner: HWND,
    timer_settings: HWND,
    water_settings: HWND,
    timer: HWND,
    timer_alert: HWND,
    water_alert: HWND,
    alert_monitor: HMONITOR,
    pub(super) state: Reminders,
    statistics: HWND,
    chart: ChartView,
    displayed_history: Option<(NaiveDate, usize, Language)>,
    launch_time: SystemTime,
    launch_instant: Instant,
}

impl ReminderUi {
    pub unsafe fn new(owner: HWND) -> Self {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            cbWndExtra: 4 * size_of::<isize>() as i32,
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: wide(CLASS).as_ptr(),
            ..Default::default()
        });
        Self {
            timer_enabled: false,
            water_enabled: false,
            timer_minutes: 5,
            water_minutes: 30,
            owner,
            timer_settings: null_mut(),
            water_settings: null_mut(),
            timer: null_mut(),
            timer_alert: null_mut(),
            water_alert: null_mut(),
            alert_monitor: null_mut(),
            state: Reminders::default(),
            statistics: null_mut(),
            chart: ChartView::default(),
            displayed_history: None,
            launch_time: SystemTime::now(),
            launch_instant: Instant::now(),
        }
    }

    pub unsafe fn start(&mut self, language: Language) {
        self.state
            .restore(self.timer_enabled, self.water_interval(), self.now());
        if !self.state.timer_hidden {
            self.show_timer(language);
        }
        self.update(language);
    }

    pub fn minutes(text: &str, fallback: u32) -> u32 {
        text.trim()
            .parse::<i64>()
            .map_or(fallback, |n| n.clamp(1, 999) as u32)
    }

    fn timer_duration(&self) -> Duration {
        Duration::from_secs(u64::from(self.timer_minutes) * 60)
    }

    // Absolute deadlines survive reboot. An in-session clock adjustment must not
    // change the length of a countdown that is already running.
    fn now(&self) -> SystemTime {
        self.launch_time + self.launch_instant.elapsed()
    }

    fn water_interval(&self) -> Option<Duration> {
        self.water_enabled
            .then(|| Duration::from_secs(u64::from(self.water_minutes) * 60))
    }

    pub unsafe fn open_settings(&mut self, command: i32, language: Language) {
        let (slot, kind, minutes) = if command == OPEN_TIMER_SETTINGS {
            (
                &mut self.timer_settings,
                Kind::TimerSettings,
                self.timer_minutes,
            )
        } else {
            (
                &mut self.water_settings,
                Kind::WaterSettings,
                self.water_minutes,
            )
        };
        if slot.is_null() {
            *slot = create(self.owner, kind, language, cursor_monitor());
        }
        let hwnd = *slot;
        if !hwnd.is_null() {
            if IsWindowVisible(hwnd) == 0 {
                set_text(hwnd, MINUTES, &minutes.to_string());
                if kind == Kind::WaterSettings {
                    set_text(hwnd, SERVING, &self.state.hydration.serving_ml.to_string());
                    self.displayed_history = None;
                }
            }
            ShowWindow(hwnd, SW_SHOWNORMAL);
            SetForegroundWindow(hwnd);
        }
        self.update(language);
    }

    /// Returns whether the app should save changed preferences.
    pub unsafe fn command(&mut self, command: i32, source: HWND, language: Language) -> bool {
        if source.is_null() {
            return false;
        }
        let mut changed = false;
        if source == self.timer_settings || source == self.water_settings {
            let timer = source == self.timer_settings;
            if matches!(command, MINUTES | MINUS | PLUS | TOGGLE | TIMER_ACTION) {
                let stored = if timer {
                    &mut self.timer_minutes
                } else {
                    &mut self.water_minutes
                };
                let step = i64::from(command == PLUS) - i64::from(command == MINUS);
                let value = Self::minutes(&text(source, MINUTES), *stored);
                let minutes = (i64::from(value) + step).clamp(1, 999) as u32;
                changed = *stored != minutes;
                *stored = minutes;
                set_text(source, MINUTES, &minutes.to_string());
            }
            if !timer && command == SERVING {
                let hydration = &mut self.state.hydration;
                if let Ok(ml) = text(source, SERVING).trim().parse::<u32>() {
                    hydration.serving_ml = ml.clamp(1, 5000);
                }
                set_text(source, SERVING, &hydration.serving_ml.to_string());
            }
            match command {
                TOGGLE if timer => {
                    self.timer_enabled = !self.timer_enabled;
                    self.state.reset_timer();
                    if self.timer_enabled {
                        self.show_timer(language);
                    } else {
                        ShowWindow(self.timer, SW_HIDE);
                    }
                    changed = true;
                }
                TOGGLE => {
                    self.water_enabled = !self.water_enabled;
                    changed = true;
                }
                STATISTICS if !timer => {
                    let monitor = MonitorFromWindow(source, MONITOR_DEFAULTTONEAREST);
                    if self.statistics.is_null() {
                        self.statistics = create(self.owner, Kind::Statistics, language, monitor);
                    }
                    if !self.statistics.is_null() {
                        let opening = IsWindowVisible(self.statistics) == 0;
                        chart::fit_monitor(self.statistics, monitor);
                        ShowWindow(self.statistics, SW_SHOW);
                        SetForegroundWindow(self.statistics);
                        if opening {
                            SetFocus(GetDlgItem(self.statistics, DATE));
                        }
                    }
                }
                SHOW_TIMER => self.show_timer(language),
                TIMER_ACTION if timer && self.timer_enabled => {
                    if matches!(self.state.countdown, Countdown::Idle | Countdown::Finished) {
                        self.show_timer(language);
                    }
                    self.toggle_timer();
                }
                _ => (),
            }
            if !timer && changed {
                self.state
                    .set_water_interval(self.water_interval(), self.now());
            }
        } else if source == self.statistics {
            if command == CLOSE {
                if IsWindowVisible(self.water_settings) != 0 {
                    SetForegroundWindow(self.water_settings);
                    SetFocus(GetDlgItem(self.water_settings, STATISTICS));
                }
            } else {
                self.chart.command(source, command);
            }
        } else if source == self.timer {
            match command {
                TIMER_ACTION if self.timer_enabled => self.toggle_timer(),
                RESET => self.state.reset_timer(),
                CLOSE => {
                    self.state.timer_hidden = true;
                    ShowWindow(self.timer, SW_HIDE);
                }
                _ => (),
            }
        } else if source == self.timer_alert && command == DISMISS_ALERT {
            self.state.timer_alert = false;
        } else if source == self.water_alert && matches!(command, DISMISS_ALERT | SKIP_WATER) {
            self.state
                .respond_to_water(command == DISMISS_ALERT, SystemTime::now());
        }
        self.update(language);
        changed
    }

    fn toggle_timer(&mut self) {
        self.state.toggle_timer(self.now(), self.timer_duration());
    }

    unsafe fn show_timer(&mut self, language: Language) {
        if !self.timer_enabled {
            return;
        }
        self.state.timer_hidden = false;
        if self.timer.is_null() {
            self.timer = create(self.owner, Kind::Timer, language, cursor_monitor());
        }
        if !self.timer.is_null() && IsWindowVisible(self.timer) == 0 {
            keep_on_screen(self.timer);
            SetWindowPos(
                self.timer,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            for alert in [self.water_alert, self.timer_alert] {
                if IsWindowVisible(alert) != 0 {
                    SetWindowPos(
                        alert,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    pub unsafe fn display_changed(&mut self, language: Language) {
        self.alert_monitor = null_mut();
        self.chart.invalidate();
        self.displayed_history = None;
        for hwnd in [self.timer, self.timer_settings, self.water_settings] {
            if !hwnd.is_null() {
                keep_on_screen(hwnd);
            }
        }
        if IsWindowVisible(self.statistics) != 0 {
            chart::fit_monitor(
                self.statistics,
                MonitorFromWindow(self.statistics, MONITOR_DEFAULTTONEAREST),
            );
        }
        self.update(language);
    }

    pub unsafe fn translate(&self, message: &mut MSG) -> bool {
        let hwnd = GetAncestor(message.hwnd, GA_ROOT);
        if hwnd.is_null() || !self.windows().iter().any(|&(window, _)| window == hwnd) {
            return false;
        }
        if message.message == WM_KEYDOWN {
            if message.wParam == VK_ESCAPE as usize {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
                return true;
            }
            if message.wParam == VK_RETURN as usize {
                match GetDlgCtrlID(message.hwnd) {
                    id @ (MINUTES | SERVING) => post_command(hwnd, id),
                    SHOW_TIMER | TIMER_ACTION | RESET | DISMISS_ALERT | SKIP_WATER | CLOSE
                    | TOGGLE | MINUS | PLUS | STATISTICS | PREVIOUS | NEXT | TODAY | DAY | WEEK
                    | MONTH => {
                        PostMessageW(message.hwnd, BM_CLICK, 0, 0);
                    }
                    _ => return false,
                }
                return true;
            }
        }
        IsDialogMessageW(hwnd, message) != 0
    }

    fn windows(&self) -> [(HWND, Kind); 6] {
        [
            (self.timer_settings, Kind::TimerSettings),
            (self.water_settings, Kind::WaterSettings),
            (self.statistics, Kind::Statistics),
            (self.timer, Kind::Timer),
            (self.timer_alert, Kind::TimerAlert),
            (self.water_alert, Kind::WaterAlert),
        ]
    }

    pub unsafe fn language_changed(&mut self, language: Language) {
        for (hwnd, kind) in self.windows() {
            if !hwnd.is_null() {
                localize(hwnd, kind, language);
            }
        }
        self.update(language);
    }

    pub unsafe fn update(&mut self, language: Language) {
        let now = self.now();
        self.state.update(now);
        let (action, status, visual) = match self.state.countdown {
            Countdown::Idle => ("Start", "Ready to start", ON),
            Countdown::Running(_) => ("Pause", "Running", RUNNING),
            Countdown::Paused(_) => ("Resume", "Paused", ON),
            Countdown::Finished => ("Restart timer", "Time is up", FINISHED),
        };
        if IsWindowVisible(self.timer_settings) != 0 {
            let hwnd = self.timer_settings;
            set_visual(hwnd, if self.timer_enabled { visual } else { OFF });
            set_toggle(
                hwnd,
                self.timer_enabled,
                language,
                "Enable floating timer",
                "Disable floating timer",
            );
            set_text(hwnd, TIMER_ACTION, language.text(action));
            EnableWindow(GetDlgItem(hwnd, TIMER_ACTION), self.timer_enabled.into());
            let reveal = GetDlgItem(hwnd, SHOW_TIMER);
            let hidden = self.timer_enabled && IsWindowVisible(self.timer) == 0;
            if (IsWindowVisible(reveal) != 0) != hidden {
                ShowWindow(reveal, if hidden { SW_SHOWNA } else { SW_HIDE });
            }
        }
        if IsWindowVisible(self.water_settings) != 0 {
            let hwnd = self.water_settings;
            set_visual(hwnd, if self.water_enabled { ON } else { OFF });
            set_toggle(
                hwnd,
                self.water_enabled,
                language,
                "Enable water reminders",
                "Disable water reminders",
            );
            let status = match self.state.water_remaining(now) {
                Some(remaining) => format!(
                    "{} {}",
                    language.text("Next reminder in"),
                    clock_text(remaining)
                ),
                None => language.text("Off").to_owned(),
            };
            set_text(hwnd, STATUS, &status);
            self.refresh_history(language);
        }
        if IsWindowVisible(self.timer) != 0 {
            let hwnd = self.timer;
            let remaining = self.state.timer_remaining(now, self.timer_duration());
            set_visual(hwnd, visual);
            set_text(hwnd, CLOCK, &clock_text(remaining));
            set_text(hwnd, TIMER_ACTION, language.text(action));
            set_text(hwnd, STATUS, language.text(status));
            let progress = if self.state.timer_length.is_zero() {
                1000
            } else {
                (1000.0 * remaining.as_secs_f64() / self.state.timer_length.as_secs_f64()) as isize
            };
            if GetWindowLongPtrW(hwnd, PROGRESS_SLOT) != progress {
                SetWindowLongPtrW(hwnd, PROGRESS_SLOT, progress);
                let track = appearance::track(GetDpiForWindow(hwnd) as i32);
                InvalidateRect(hwnd, &track, 0);
            }
        }
        if IsWindowVisible(self.statistics) != 0 {
            self.chart
                .refresh(self.statistics, &self.state.hydration, language);
        }
        self.update_alerts(language);
    }

    unsafe fn refresh_history(&mut self, language: Language) {
        let today = Local::now().date_naive();
        let hydration = &self.state.hydration;
        let key = (today, hydration.drinks.len(), language);
        if self.displayed_history == Some(key) {
            return;
        }

        let totals = hydration.totals(today);
        let summary = format!(
            "{}  ·  {} mL\r\n{}  ·  {} mL\r\n{}  ·  {} mL",
            language.text("Today"),
            totals.today,
            language.text("Last 7 days"),
            totals.week,
            language.text("All time"),
            totals.all
        );
        set_text(self.water_settings, TOTALS, &summary);
        let list = GetDlgItem(self.water_settings, HISTORY);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        if hydration.drinks.is_empty() {
            SendMessageW(
                list,
                LB_ADDSTRING,
                0,
                wide(language.text("No drinks recorded yet")).as_ptr() as isize,
            );
        } else {
            let pattern = if language == Language::English {
                "%Y-%m-%d %H:%M"
            } else {
                "%d/%m/%Y %H:%M"
            };
            for drink in hydration.drinks.iter().rev() {
                let date = DateTime::<Local>::from(drink.confirmed_at);
                let line = format!("{}    ·    {} mL", date.format(pattern), drink.milliliters);
                SendMessageW(list, LB_ADDSTRING, 0, wide(&line).as_ptr() as isize);
            }
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
        self.displayed_history = Some(key);
    }

    unsafe fn update_alerts(&mut self, language: Language) {
        if !self.state.timer_alert && !self.state.water_alert {
            self.alert_monitor = null_mut();
        } else if work_area(self.alert_monitor).is_none() {
            self.alert_monitor = cursor_monitor();
        }
        let area = work_area(self.alert_monitor);
        let mut bottom = area.map_or(0, |rect| rect.bottom);
        // Place the hydration alert lowest when both cards are visible.
        for (shown, hwnd, kind) in [
            (
                self.state.water_alert,
                &mut self.water_alert,
                Kind::WaterAlert,
            ),
            (
                self.state.timer_alert,
                &mut self.timer_alert,
                Kind::TimerAlert,
            ),
        ] {
            if !shown {
                if IsWindowVisible(*hwnd) != 0 {
                    ShowWindow(*hwnd, SW_HIDE);
                }
                continue;
            }
            let Some(area) = area else { continue };
            if hwnd.is_null() {
                *hwnd = create(self.owner, kind, language, self.alert_monitor);
            }
            if !hwnd.is_null() {
                if kind == Kind::WaterAlert {
                    let detail = format!(
                        "{} · {} mL",
                        language.text("One serving"),
                        self.state.hydration.serving_ml
                    );
                    set_text(*hwnd, DETAIL, &detail);
                }
                let dpi = GetDpiForWindow(*hwnd) as i32;
                let rect = bounds(*hwnd);
                let x = (area.right - (rect.right - rect.left) - scale(16, dpi)).max(area.left);
                let y = (bottom - (rect.bottom - rect.top) - scale(8, dpi)).max(area.top);
                if IsWindowVisible(*hwnd) == 0 || rect.left != x || rect.top != y {
                    SetWindowPos(
                        *hwnd,
                        HWND_TOPMOST,
                        x,
                        y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
                bottom = y;
            }
        }
    }
}

fn clock_text(remaining: Duration) -> String {
    let seconds = remaining.as_secs() + u64::from(remaining.subsec_nanos() != 0);
    format!("{:02}:{:02}", seconds / 60, seconds % 60)
}

unsafe fn cursor_monitor() -> HMONITOR {
    let mut point = POINT::default();
    GetCursorPos(&mut point);
    MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST)
}

unsafe fn work_area(monitor: HMONITOR) -> Option<RECT> {
    monitor_info(monitor).map(|info| info.rcWork)
}

unsafe fn monitor_info(monitor: HMONITOR) -> Option<MONITORINFO> {
    if monitor.is_null() {
        return None;
    }
    let mut information = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    (GetMonitorInfoW(monitor, &mut information) != 0).then_some(information)
}

unsafe fn bounds(hwnd: HWND) -> RECT {
    let mut rect = RECT::default();
    GetWindowRect(hwnd, &mut rect);
    rect
}

fn scale(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

unsafe fn keep_on_screen(hwnd: HWND) {
    let Some(area) = work_area(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)) else {
        return;
    };
    let rect = bounds(hwnd);
    let x = rect.left.clamp(
        area.left,
        (area.right - (rect.right - rect.left)).max(area.left),
    );
    let y = rect.top.clamp(
        area.top,
        (area.bottom - (rect.bottom - rect.top)).max(area.top),
    );
    if x != rect.left || y != rect.top {
        SetWindowPos(
            hwnd,
            null_mut(),
            x,
            y,
            0,
            0,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE,
        );
    }
}

unsafe fn create(owner: HWND, kind: Kind, language: Language, monitor: HMONITOR) -> HWND {
    if kind == Kind::Statistics {
        chart::init_date_control();
    }
    let area = work_area(monitor).unwrap_or_default();
    let mut ex_style = WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT;
    if !kind.settings() {
        ex_style |= WS_EX_TOPMOST;
    }
    let instance = GetModuleHandleW(null());
    let hwnd = CreateWindowExW(
        ex_style,
        wide(CLASS).as_ptr(),
        wide(language.text(kind.title())).as_ptr(),
        WS_POPUP | WS_CLIPCHILDREN,
        area.left + 16,
        area.top + 16,
        0,
        0,
        owner,
        null_mut(),
        instance,
        kind as usize as *const _,
    );
    if hwnd.is_null() {
        return hwnd;
    }
    for id in kind.control_ids() {
        let (class, style) = match id {
            MINUTES | SERVING => (
                windows_sys::core::w!("EDIT"),
                WS_TABSTOP | (ES_NUMBER | ES_RIGHT | ES_AUTOHSCROLL) as u32,
            ),
            SHOW_TIMER | TIMER_ACTION | RESET | DISMISS_ALERT | SKIP_WATER | CLOSE | TOGGLE
            | MINUS | PLUS => (
                windows_sys::core::w!("BUTTON"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            DATE => (
                windows_sys::Win32::UI::Controls::DATETIMEPICK_CLASSW,
                WS_TABSTOP | windows_sys::Win32::UI::Controls::DTS_SHORTDATECENTURYFORMAT,
            ),
            DAY | WEEK | MONTH => (
                windows_sys::core::w!("BUTTON"),
                WS_TABSTOP | (BS_RADIOBUTTON | BS_PUSHLIKE) as u32,
            ),
            PREVIOUS | NEXT | TODAY => (
                windows_sys::core::w!("BUTTON"),
                WS_TABSTOP | BS_OWNERDRAW as u32,
            ),
            STATISTICS => (windows_sys::core::w!("BUTTON"), WS_TABSTOP),
            CHART => (
                windows_sys::core::w!("STATIC"),
                windows_sys::Win32::System::SystemServices::SS_OWNERDRAW,
            ),
            HISTORY | BUCKETS => (
                windows_sys::core::w!("LISTBOX"),
                WS_TABSTOP | WS_VSCROLL | LBS_NOINTEGRALHEIGHT as u32,
            ),
            CLOCK => (windows_sys::core::w!("STATIC"), SS_CENTER | SS_CENTERIMAGE),
            HEADING | STATUS if !kind.settings() => {
                (windows_sys::core::w!("STATIC"), SS_LEFT | SS_CENTERIMAGE)
            }
            _ => (windows_sys::core::w!("STATIC"), SS_LEFT),
        };
        CreateWindowExW(
            0,
            class,
            windows_sys::core::w!(""),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            hwnd,
            id as usize as HMENU,
            instance,
            null(),
        );
    }
    if matches!(kind, Kind::TimerSettings | Kind::WaterSettings) {
        SendDlgItemMessageW(hwnd, MINUTES, EM_SETLIMITTEXT, 3, 0);
    }
    if kind == Kind::WaterSettings {
        SendDlgItemMessageW(hwnd, SERVING, EM_SETLIMITTEXT, 4, 0);
    }
    if kind == Kind::Statistics {
        chart::fit_monitor(hwnd, monitor);
        appearance::layout(hwnd, kind, GetDpiForWindow(hwnd).max(96) as i32);
        localize(hwnd, kind, language);
        return hwnd;
    }
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let (width, height) = kind.size();
    let width = scale(width, dpi);
    let height = scale(height, dpi);
    let inset = scale(24, dpi);
    let (x, y) = if kind.settings() {
        (
            (area.left + area.right - width) / 2,
            (area.top + area.bottom - height) / 2,
        )
    } else {
        (area.right - width - inset, area.top + inset)
    };
    SetWindowPos(
        hwnd,
        null_mut(),
        x.max(area.left),
        y.max(area.top),
        width,
        height,
        SWP_NOZORDER | SWP_NOACTIVATE,
    );
    appearance::layout(hwnd, kind, dpi);
    localize(hwnd, kind, language);
    hwnd
}

unsafe fn localize(hwnd: HWND, kind: Kind, language: Language) {
    if kind == Kind::Statistics {
        let date_format = if language == Language::English {
            "yyyy'-'MM'-'dd"
        } else {
            "dd'/'MM'/'yyyy"
        };
        SendDlgItemMessageW(
            hwnd,
            DATE,
            windows_sys::Win32::UI::Controls::DTM_SETFORMATW,
            0,
            wide(date_format).as_ptr() as isize,
        );
    }
    let title = language.text(kind.title());
    SetWindowTextW(hwnd, wide(title).as_ptr());
    set_text(hwnd, HEADING, title);
    let labels: &[(i32, &'static str)] = match kind {
        Kind::Statistics => &[
            (DAY, "Day"),
            (WEEK, "Week"),
            (MONTH, "Month"),
            (PREVIOUS, "Previous"),
            (NEXT, "Next"),
            (TODAY, "Today"),
            (CHART, "No drinks in this period"),
            (BREAKDOWN, "Volume by interval"),
            (CLOSE, "Close"),
        ],
        Kind::TimerSettings => &[
            (DETAIL, "A visual alert when the countdown ends."),
            (MINUTES_LABEL, "Duration"),
            (MINUS, "Decrease duration"),
            (PLUS, "Increase duration"),
            (UNIT, "min"),
            (SHOW_TIMER, "Show floating timer"),
            (CLOSE, "Close"),
        ],
        Kind::WaterSettings => &[
            (DETAIL, "A visual alert at regular intervals."),
            (MINUTES_LABEL, "Repeat every"),
            (SERVING_LABEL, "Volume per drink (mL)"),
            (STATISTICS, "Hydration statistics"),
            (MINUS, "Decrease interval"),
            (PLUS, "Increase interval"),
            (UNIT, "min"),
            (CLOSE, "Close"),
        ],
        Kind::Timer => &[(RESET, "Reset"), (CLOSE, "Hide floating timer")],
        Kind::TimerAlert => &[(DETAIL, "The countdown has ended."), (DISMISS_ALERT, "OK")],
        Kind::WaterAlert => &[(SKIP_WATER, "Skip"), (DISMISS_ALERT, "I drank")],
    };
    for &(id, key) in labels {
        set_text(hwnd, id, language.text(key));
    }
}

unsafe fn text(hwnd: HWND, id: i32) -> String {
    let mut value = [0u16; 128];
    let length = GetDlgItemTextW(hwnd, id, value.as_mut_ptr(), value.len() as i32) as usize;
    String::from_utf16_lossy(&value[..length])
}

unsafe fn set_text(hwnd: HWND, id: i32, value: &str) {
    if text(hwnd, id) != value {
        SetDlgItemTextW(hwnd, id, wide(value).as_ptr());
    }
}

unsafe fn set_toggle(
    hwnd: HWND,
    enabled: bool,
    language: Language,
    enable: &'static str,
    disable: &'static str,
) {
    set_text(
        hwnd,
        TOGGLE,
        language.text(if enabled { disable } else { enable }),
    );
}

unsafe fn set_visual(hwnd: HWND, visual: isize) {
    let old = GetWindowLongPtrW(hwnd, VISUAL_SLOT);
    if old != visual {
        SetWindowLongPtrW(hwnd, VISUAL_SLOT, visual);
        RedrawWindow(hwnd, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}

unsafe fn post_command(hwnd: HWND, command: i32) {
    PostMessageW(
        GetWindow(hwnd, GW_OWNER),
        super::REMINDER_COMMAND,
        command as usize,
        hwnd as isize,
    );
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let kind = Kind::from_value(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as usize);
    match message {
        WM_NCCREATE => {
            let data = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, data.lpCreateParams as isize);
            DefWindowProcW(hwnd, message, w, l)
        }
        WM_COMMAND => {
            let id = (w & 0xffff) as i32;
            match (id, (w >> 16) as u32) {
                (CLOSE, BN_CLICKED) => {
                    PostMessageW(hwnd, WM_CLOSE, 0, 0);
                }
                (MINUTES | SERVING, EN_KILLFOCUS)
                | (
                    SHOW_TIMER | TIMER_ACTION | RESET | DISMISS_ALERT | SKIP_WATER | TOGGLE | MINUS
                    | PLUS | STATISTICS | PREVIOUS | NEXT | TODAY | DAY | WEEK | MONTH,
                    BN_CLICKED,
                ) => post_command(hwnd, id),
                _ => (),
            }
            0
        }
        WM_NOTIFY if kind == Kind::Statistics => {
            let notification = &*(l as *const windows_sys::Win32::UI::Controls::NMHDR);
            if notification.idFrom == DATE as usize
                && notification.code == windows_sys::Win32::UI::Controls::DTN_DATETIMECHANGE
            {
                post_command(hwnd, DATE);
            }
            0
        }
        WM_CLOSE => {
            if kind == Kind::WaterAlert {
                post_command(hwnd, SKIP_WATER);
            } else if kind == Kind::TimerAlert {
                post_command(hwnd, DISMISS_ALERT);
            } else if kind == Kind::Timer {
                post_command(hwnd, CLOSE);
            } else {
                if matches!(kind, Kind::TimerSettings | Kind::WaterSettings) {
                    post_command(hwnd, MINUTES);
                    if kind == Kind::WaterSettings {
                        post_command(hwnd, SERVING);
                    }
                }
                ShowWindow(hwnd, SW_HIDE);
                if kind == Kind::Statistics {
                    post_command(hwnd, CLOSE);
                }
            }
            0
        }
        WM_NCHITTEST if !kind.alert() && kind != Kind::Statistics => {
            let mut point = POINT {
                x: l as i16 as i32,
                y: (l >> 16) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut point);
            let header = if kind.settings() { 47 } else { 38 };
            if point.y < scale(header, GetDpiForWindow(hwnd) as i32) {
                let close = bounds(GetDlgItem(hwnd, CLOSE));
                let x = l as i16 as i32;
                if x < close.left || x >= close.right {
                    return HTCAPTION as isize;
                }
            }
            HTCLIENT as isize
        }
        WM_SIZE if kind == Kind::Statistics => {
            chart::layout(hwnd, GetDpiForWindow(hwnd) as i32);
            0
        }
        WM_DPICHANGED if kind == Kind::Statistics => {
            // The monitor rectangle already provides the full-screen size in physical pixels.
            appearance::layout(hwnd, kind, (w & 0xffff) as i32);
            0
        }
        WM_DPICHANGED => {
            let rectangle = &*(l as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                rectangle.left,
                rectangle.top,
                rectangle.right - rectangle.left,
                rectangle.bottom - rectangle.top,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            appearance::layout(hwnd, kind, (w & 0xffff) as i32);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            appearance::paint(hwnd, kind);
            0
        }
        WM_DRAWITEM => {
            let draw = &*(l as *const DRAWITEMSTRUCT);
            if draw.CtlID as i32 == CHART {
                chart::paint(hwnd, draw);
            } else {
                appearance::button(hwnd, kind, draw);
            }
            1
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
            appearance::control_colors(hwnd, kind, w as HDC, GetDlgCtrlID(l as HWND)) as isize
        }
        WM_NCDESTROY => {
            for slot in [FONT_SLOT, HEADING_FONT_SLOT] {
                let font = GetWindowLongPtrW(hwnd, slot);
                if font != 0 {
                    DeleteObject(font as HGDIOBJ);
                }
            }
            DefWindowProcW(hwnd, message, w, l)
        }
        _ => DefWindowProcW(hwnd, message, w, l),
    }
}
