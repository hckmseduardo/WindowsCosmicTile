mod appearance;
mod browser;
mod chart;
mod timer_list;

use chart::{ChartView, BREAKDOWN, BUCKETS, CHART, DATE, DAY, MONTH, NEXT, PREVIOUS, TODAY, WEEK};

use super::desktop::wide;
use crate::reminders::{web_url, Countdown, ReminderTimer, Reminders};
use browser::BrowserTarget;
use chrono::{DateTime, Local, NaiveDate};
use cosmitile::i18n::Language;
use std::{
    collections::HashMap,
    mem::size_of,
    ptr::{null, null_mut},
    sync::mpsc::{Receiver, TryRecvError},
    time::{Duration, Instant, SystemTime},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{
        LibraryLoader::GetModuleHandleW,
        SystemServices::{SS_CENTER, SS_CENTERIMAGE, SS_ENDELLIPSIS, SS_LEFT, SS_NOPREFIX},
    },
    UI::{
        Controls::{
            DRAWITEMSTRUCT, EM_SETLIMITTEXT, LVS_REPORT, LVS_SHOWSELALWAYS, LVS_SINGLESEL,
            WC_LISTVIEWW,
        },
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
const NEW_TIMER: i32 = 213;
const REMOVE_TIMER: i32 = 214;
const TIMER_LIST: i32 = 215;
const LINK: i32 = 216;
const CAPTURE_LINK: i32 = 217;
pub(super) const OPEN_LINK: i32 = 218;
const TIMER_NAME: i32 = 219;
pub(super) const OPEN_LIST_LINK: i32 = 220;
const LINK_LABEL: i32 = 311;
const LINK_STATUS: i32 = 312;
const TIMER_NAME_LABEL: i32 = 313;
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
    WaterAlert,
    Statistics,
}

impl Kind {
    fn from_value(value: usize) -> Self {
        match value {
            2 => Self::WaterSettings,
            3 => Self::Timer,
            4 => Self::WaterAlert,
            5 => Self::Statistics,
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
        self == Self::WaterAlert
    }

    fn title(self) -> &'static str {
        match self {
            Self::TimerSettings => "Timers",
            Self::WaterSettings => "Water reminder",
            Self::Statistics => "Hydration statistics",
            Self::Timer => "Timer",
            Self::WaterAlert => "Time to drink water",
        }
    }

    fn size(self) -> (i32, i32) {
        match self {
            Self::TimerSettings => (506, 302),
            Self::WaterSettings => (380, 420),
            Self::Statistics => (480, 416),
            Self::Timer => (404, 320),
            Self::WaterAlert => (398, 72),
        }
    }

    fn controls(self) -> &'static [(i32, [i32; 4])] {
        match self {
            Self::Statistics => &[],
            Self::TimerSettings => &[
                (HEADING, [66, 24, 405, 23]),
                (NEW_TIMER, [16, 76, 474, 32]),
                (TIMER_LIST, [16, 116, 474, 134]),
                (SHOW_TIMER, [16, 258, 233, 28]),
                (REMOVE_TIMER, [257, 258, 233, 28]),
                (CLOSE, [467, 23, 28, 28]),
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
                (HEADING, [51, 11, 310, 19]),
                (CLOCK, [16, 44, 372, 59]),
                (STATUS, [16, 124, 158, 24]),
                (OPEN_LINK, [180, 122, 134, 28]),
                (TIMER_ACTION, [324, 122, 30, 28]),
                (RESET, [358, 122, 30, 28]),
                (TIMER_NAME_LABEL, [16, 161, 90, 24]),
                (TIMER_NAME, [112, 161, 276, 24]),
                (MINUTES_LABEL, [16, 195, 200, 20]),
                (MINUTES, [228, 193, 52, 24]),
                (UNIT, [287, 195, 34, 20]),
                (LINK_LABEL, [16, 232, 372, 20]),
                (LINK, [16, 255, 234, 25]),
                (CAPTURE_LINK, [255, 253, 134, 29]),
                (LINK_STATUS, [16, 287, 372, 20]),
                (CLOSE, [366, 5, 28, 28]),
            ],
            Self::WaterAlert => &[
                (HEADING, [58, 13, 171, 20]),
                (DETAIL, [58, 38, 171, 20]),
                (DISMISS_ALERT, [231, 20, 87, 32]),
                (SKIP_WATER, [324, 20, 62, 32]),
                (TOTALS, [58, 38, 286, 20]),
                (CLOSE, [352, 20, 32, 32]),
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

struct TimerWindow {
    hwnd: HWND,
    capture: Option<(String, Receiver<Option<String>>)>,
}

struct WaterConfirmation {
    total: u64,
    expires_at: Instant,
}

pub struct ReminderUi {
    pub legacy_timer_enabled: bool,
    pub water_enabled: bool,
    pub legacy_timer_minutes: u32,
    pub water_minutes: u32,
    owner: HWND,
    timer_settings: HWND,
    water_settings: HWND,
    timers: HashMap<u64, TimerWindow>,
    timer_rows: Vec<timer_list::Row>,
    browser_target: Option<BrowserTarget>,
    water_alert: HWND,
    water_confirmation: Option<WaterConfirmation>,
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
            legacy_timer_enabled: false,
            water_enabled: false,
            legacy_timer_minutes: 5,
            water_minutes: 30,
            owner,
            timer_settings: null_mut(),
            water_settings: null_mut(),
            timers: HashMap::new(),
            timer_rows: Vec::new(),
            browser_target: None,
            water_alert: null_mut(),
            water_confirmation: None,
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
        let legacy = self
            .legacy_timer_enabled
            .then_some(self.legacy_timer_minutes);
        self.state
            .restore(legacy, self.water_interval(), self.now());
        self.remember_foreground(GetForegroundWindow());
        self.update(language);
    }

    pub fn minutes(text: &str, fallback: u32) -> u32 {
        text.trim()
            .parse::<i64>()
            .map_or(fallback, |n| n.clamp(1, 999) as u32)
    }

    pub fn completion_url(&self, source: HWND) -> Option<String> {
        let (&id, _) = self
            .timers
            .iter()
            .find(|(_, window)| window.hwnd == source)?;
        self.state
            .timers
            .iter()
            .find(|timer| timer.id == id)?
            .completion_url()
    }

    pub fn timer_list_url(&self, id: u64) -> Option<(HWND, String)> {
        let timer = self.state.timers.iter().find(|timer| timer.id == id)?;
        web_url(&timer.link).map(|url| (self.timer_settings, url))
    }

    pub unsafe fn remember_foreground(&mut self, hwnd: HWND) {
        if let Some(target) = BrowserTarget::from_foreground(hwnd) {
            self.browser_target = Some(target);
        }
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
            (&mut self.timer_settings, Kind::TimerSettings, 0)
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
        let hwnd = if kind == Kind::TimerSettings {
            self.timer_settings
        } else {
            self.water_settings
        };
        if !hwnd.is_null() {
            if IsWindowVisible(hwnd) == 0 && kind == Kind::WaterSettings {
                set_text(hwnd, MINUTES, &minutes.to_string());
                set_text(hwnd, SERVING, &self.state.hydration.serving_ml.to_string());
                self.displayed_history = None;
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
        let now = self.now();
        let mut changed = false;
        if source == self.timer_settings {
            let list = GetDlgItem(source, TIMER_LIST);
            let selected = timer_list::selected_id(list);
            match command {
                NEW_TIMER => {
                    let id = self.state.add_timer(5);
                    self.refresh_timer_list(language, now);
                    if let Some(index) = self.timer_rows.iter().position(|row| row.id == id) {
                        timer_list::select(list, index);
                    }
                }
                SHOW_TIMER => {
                    if let Some(timer) = self
                        .state
                        .timers
                        .iter_mut()
                        .find(|timer| Some(timer.id) == selected)
                    {
                        timer.hidden = false;
                        if let Some(window) = self.timers.get(&timer.id) {
                            raise_timer(window.hwnd);
                        }
                    }
                }
                REMOVE_TIMER => {
                    if let Some(id) = selected {
                        self.state.timers.retain(|timer| timer.id != id);
                        if let Some(window) = self.timers.remove(&id) {
                            DestroyWindow(window.hwnd);
                        }
                    }
                }
                _ => {}
            }
        } else if source == self.water_settings {
            if matches!(command, MINUTES | MINUS | PLUS | TOGGLE) {
                let step = i64::from(command == PLUS) - i64::from(command == MINUS);
                let value = Self::minutes(&text(source, MINUTES), self.water_minutes);
                let minutes = (i64::from(value) + step).clamp(1, 999) as u32;
                changed = self.water_minutes != minutes;
                self.water_minutes = minutes;
                set_text(source, MINUTES, &minutes.to_string());
            }
            if command == SERVING {
                let hydration = &mut self.state.hydration;
                if let Ok(ml) = text(source, SERVING).trim().parse::<u32>() {
                    hydration.serving_ml = ml.clamp(1, 5000);
                }
                set_text(source, SERVING, &hydration.serving_ml.to_string());
            }
            match command {
                TOGGLE => {
                    self.water_enabled = !self.water_enabled;
                    if !self.water_enabled {
                        self.water_confirmation = None;
                    }
                    changed = true;
                }
                STATISTICS => {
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
                _ => (),
            }
            if changed {
                self.state.set_water_interval(self.water_interval(), now);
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
        } else if let Some((&id, window)) = self
            .timers
            .iter_mut()
            .find(|(_, window)| window.hwnd == source)
        {
            if let Some(timer) = self.state.timers.iter_mut().find(|timer| timer.id == id) {
                match command {
                    TIMER_ACTION | MINUTES => {
                        timer.minutes = Self::minutes(&text(source, MINUTES), timer.minutes);
                        set_text(source, MINUTES, &timer.minutes.to_string());
                        if command == TIMER_ACTION {
                            timer.toggle(now);
                        }
                    }
                    RESET => timer.reset(),
                    CLOSE => timer.hidden = true,
                    TIMER_NAME => {
                        let input = text(source, TIMER_NAME);
                        timer.name = input.trim().to_owned();
                    }
                    LINK => {
                        timer.link = text(source, LINK).trim().to_owned();
                        show_link_status(source, &timer.link, language);
                    }
                    CAPTURE_LINK if window.capture.is_none() => {
                        if let Some(target) = self.browser_target {
                            window.capture = Some((text(source, LINK), target.capture()));
                            EnableWindow(GetDlgItem(source, CAPTURE_LINK), 0);
                            set_text(source, LINK_STATUS, language.text("Reading browser page…"));
                        } else {
                            set_text(
                                source,
                                LINK_STATUS,
                                language.text("Page unavailable. Paste its URL above."),
                            );
                        }
                    }
                    _ => (),
                }
            }
        } else if source == self.water_alert {
            match command {
                DISMISS_ALERT => {
                    if let Some(total) = self.state.respond_to_water(true, SystemTime::now()) {
                        self.water_confirmation = Some(WaterConfirmation {
                            total,
                            expires_at: Instant::now() + Duration::from_secs(5),
                        });
                        changed = true;
                    }
                }
                SKIP_WATER => {
                    changed = self.state.water_alert;
                    self.state.respond_to_water(false, SystemTime::now());
                    self.water_confirmation = None;
                }
                _ => (),
            }
        }
        self.update(language);
        changed
    }

    unsafe fn refresh_timer_list(&mut self, language: Language, now: SystemTime) {
        let list = GetDlgItem(self.timer_settings, TIMER_LIST);
        if list.is_null() {
            return;
        }
        timer_list::refresh(
            list,
            &mut self.timer_rows,
            &self.state.timers,
            language,
            now,
        );
        for id in [SHOW_TIMER, REMOVE_TIMER] {
            EnableWindow(
                GetDlgItem(self.timer_settings, id),
                (!self.timer_rows.is_empty()).into(),
            );
        }
    }

    pub unsafe fn display_changed(&mut self, language: Language) {
        self.alert_monitor = null_mut();
        self.chart.invalidate();
        self.displayed_history = None;
        for hwnd in [self.timer_settings, self.water_settings]
            .into_iter()
            .chain(self.timers.values().map(|window| window.hwnd))
        {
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
        if hwnd.is_null() || !self.windows().any(|(window, _)| window == hwnd) {
            return false;
        }
        if message.message == WM_KEYDOWN {
            if message.wParam == VK_ESCAPE as usize {
                PostMessageW(hwnd, WM_CLOSE, 0, 0);
                return true;
            }
            if message.wParam == VK_RETURN as usize {
                match GetDlgCtrlID(message.hwnd) {
                    id @ (MINUTES | SERVING | TIMER_NAME | LINK) => post_command(hwnd, id),
                    TIMER_LIST => timer_list::activate_selected(hwnd, message.hwnd),
                    SHOW_TIMER | TIMER_ACTION | RESET | DISMISS_ALERT | SKIP_WATER | CLOSE
                    | TOGGLE | MINUS | PLUS | STATISTICS | PREVIOUS | NEXT | TODAY | DAY | WEEK
                    | MONTH | NEW_TIMER | REMOVE_TIMER | CAPTURE_LINK | OPEN_LINK => {
                        PostMessageW(message.hwnd, BM_CLICK, 0, 0);
                    }
                    _ => return false,
                }
                return true;
            }
        }
        IsDialogMessageW(hwnd, message) != 0
    }

    fn windows(&self) -> impl Iterator<Item = (HWND, Kind)> + '_ {
        [
            (self.timer_settings, Kind::TimerSettings),
            (self.water_settings, Kind::WaterSettings),
            (self.statistics, Kind::Statistics),
            (self.water_alert, Kind::WaterAlert),
        ]
        .into_iter()
        .chain(
            self.timers
                .values()
                .map(|window| (window.hwnd, Kind::Timer)),
        )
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
        self.poll_browser_capture(language);
        self.state.update(now);
        if IsWindowVisible(self.timer_settings) != 0 {
            self.refresh_timer_list(language, now);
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
        for timer in &self.state.timers {
            if timer.hidden {
                if let Some(window) = self.timers.get(&timer.id) {
                    if IsWindowVisible(window.hwnd) != 0 {
                        ShowWindow(window.hwnd, SW_HIDE);
                    }
                }
                continue;
            }
            if !self.timers.contains_key(&timer.id) {
                let monitor = cursor_monitor();
                let hwnd = create(self.owner, Kind::Timer, language, monitor);
                if hwnd.is_null() {
                    continue;
                }
                position_timer(hwnd, monitor, &self.timers);
                set_text(hwnd, TIMER_NAME, &timer.name);
                set_text(hwnd, MINUTES, &timer.minutes.to_string());
                set_text(hwnd, LINK, &timer.link);
                show_link_status(hwnd, &timer.link, language);
                self.timers.insert(
                    timer.id,
                    TimerWindow {
                        hwnd,
                        capture: None,
                    },
                );
            }
            let hwnd = self.timers[&timer.id].hwnd;
            let (action, status, visual) = match timer.countdown {
                Countdown::Idle => ("Start", "Ready to start", ON),
                Countdown::Running(_) => ("Pause", "Running", RUNNING),
                Countdown::Paused(_) => ("Resume", "Paused", ON),
                Countdown::Finished => ("Restart timer", "Time is up", FINISHED),
            };
            let finished = visual == FINISHED && GetWindowLongPtrW(hwnd, VISUAL_SLOT) != FINISHED;
            let title = timer_title(timer, language);
            if text(hwnd, HEADING) != title {
                SetWindowTextW(hwnd, wide(&title).as_ptr());
                set_text(hwnd, HEADING, &title);
            }
            let remaining = timer.remaining(now);
            set_visual(hwnd, visual);
            set_text(hwnd, CLOCK, &clock_text(remaining));
            set_text(hwnd, TIMER_ACTION, language.text(action));
            set_text(hwnd, STATUS, language.text(status));
            let open_link = GetDlgItem(hwnd, OPEN_LINK);
            let visible = GetWindowLongW(open_link, GWL_STYLE) as u32 & WS_VISIBLE != 0;
            let has_link = timer.completion_url().is_some();
            if visible != has_link {
                ShowWindow(open_link, if has_link { SW_SHOWNA } else { SW_HIDE });
            }
            let progress = if timer.length.is_zero() {
                1000
            } else {
                (1000.0 * remaining.as_secs_f64() / timer.length.as_secs_f64()).min(1000.0) as isize
            };
            if GetWindowLongPtrW(hwnd, PROGRESS_SLOT) != progress {
                SetWindowLongPtrW(hwnd, PROGRESS_SLOT, progress);
                InvalidateRect(hwnd, &appearance::track(GetDpiForWindow(hwnd) as i32), 0);
            }
            if finished || IsWindowVisible(hwnd) == 0 {
                raise_timer(hwnd);
            }
        }
        if IsWindowVisible(self.statistics) != 0 {
            self.chart
                .refresh(self.statistics, &self.state.hydration, language);
        }
        self.update_water_alert(language);
    }

    unsafe fn poll_browser_capture(&mut self, language: Language) {
        for timer in &mut self.state.timers {
            let Some(window) = self.timers.get_mut(&timer.id) else {
                continue;
            };
            let Some((previous, capture)) = &window.capture else {
                continue;
            };
            let url = match capture.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => continue,
                Err(TryRecvError::Disconnected) => None,
            };
            if text(window.hwnd, LINK) == *previous {
                if let Some(url) = url {
                    set_text(window.hwnd, LINK, &url);
                    timer.link = url;
                    show_link_status(window.hwnd, &timer.link, language);
                } else {
                    set_text(
                        window.hwnd,
                        LINK_STATUS,
                        language.text("Page unavailable. Paste its URL above."),
                    );
                }
            }
            EnableWindow(GetDlgItem(window.hwnd, CAPTURE_LINK), 1);
            window.capture = None;
        }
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

    unsafe fn update_water_alert(&mut self, language: Language) {
        if self.state.water_alert
            || self
                .water_confirmation
                .as_ref()
                .is_some_and(|confirmation| Instant::now() >= confirmation.expires_at)
        {
            self.water_confirmation = None;
        }
        if !self.state.water_alert && self.water_confirmation.is_none() {
            self.alert_monitor = null_mut();
            if IsWindowVisible(self.water_alert) != 0 {
                ShowWindow(self.water_alert, SW_HIDE);
            }
            return;
        }
        if work_area(self.alert_monitor).is_none() {
            self.alert_monitor = cursor_monitor();
        }
        let Some(area) = work_area(self.alert_monitor) else {
            return;
        };
        if self.water_alert.is_null() {
            self.water_alert = create(self.owner, Kind::WaterAlert, language, self.alert_monitor);
        }
        if !self.water_alert.is_null() {
            let hwnd = self.water_alert;
            let confirmed = self.water_confirmation.is_some();
            let title = language.text(if confirmed {
                "Nice work!"
            } else {
                Kind::WaterAlert.title()
            });
            if text(hwnd, HEADING) != title {
                SetWindowTextW(hwnd, wide(title).as_ptr());
                set_text(hwnd, HEADING, title);
            }
            if let Some(confirmation) = &self.water_confirmation {
                let message = language
                    .text("You’ve had {total} mL of water today.")
                    .replace("{total}", &confirmation.total.to_string());
                set_text(hwnd, TOTALS, &message);
            } else {
                let detail = format!(
                    "{} · {} mL",
                    language.text("One serving"),
                    self.state.hydration.serving_ml
                );
                set_text(hwnd, DETAIL, &detail);
            }
            for id in [DETAIL, DISMISS_ALERT, SKIP_WATER, TOTALS, CLOSE] {
                let control = GetDlgItem(hwnd, id);
                let visible = GetWindowLongW(control, GWL_STYLE) as u32 & WS_VISIBLE != 0;
                let show = confirmed == matches!(id, TOTALS | CLOSE);
                if visible != show {
                    ShowWindow(control, if show { SW_SHOWNA } else { SW_HIDE });
                }
            }
            let dpi = GetDpiForWindow(hwnd) as i32;
            let rect = bounds(hwnd);
            let x = (area.right - (rect.right - rect.left) - scale(16, dpi)).max(area.left);
            let y = (area.bottom - (rect.bottom - rect.top) - scale(8, dpi)).max(area.top);
            if IsWindowVisible(hwnd) == 0 || rect.left != x || rect.top != y {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }
}

fn timer_title(timer: &ReminderTimer, language: Language) -> String {
    if timer.name.is_empty() {
        format!("{} {}", language.text("Timer"), timer.id)
    } else {
        timer.name.clone()
    }
}

unsafe fn show_link_status(hwnd: HWND, link: &str, language: Language) {
    let message = if link.is_empty() || web_url(link).is_some() {
        ""
    } else {
        language.text("Enter an http:// or https:// URL.")
    };
    set_text(hwnd, LINK_STATUS, message);
}

unsafe fn raise_timer(hwnd: HWND) {
    keep_on_screen(hwnd);
    SetWindowPos(
        hwnd,
        HWND_TOPMOST,
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
    );
}

unsafe fn position_timer(hwnd: HWND, monitor: HMONITOR, windows: &HashMap<u64, TimerWindow>) {
    let Some(area) = work_area(monitor) else {
        return;
    };
    let rect = bounds(hwnd);
    let dpi = GetDpiForWindow(hwnd) as i32;
    let inset = scale(16, dpi);
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    let step_x = width + inset;
    let step_y = height + inset;
    let columns = ((area.right - area.left - inset) / step_x).max(1);
    let rows = ((area.bottom - area.top - inset) / step_y).max(1);
    let occupied: Vec<_> = windows
        .values()
        .filter(|window| IsWindowVisible(window.hwnd) != 0)
        .map(|window| bounds(window.hwnd))
        .collect();
    let offset = scale(22, dpi) * (occupied.len() % 10) as i32;
    let (mut x, mut y) = (
        area.right - width - inset - offset,
        area.top + inset + offset,
    );
    for slot in 0..columns * rows {
        let left = area.right - width - inset - slot / rows * step_x;
        let top = area.top + inset + slot % rows * step_y;
        if !occupied.iter().any(|other| {
            left < other.right
                && left + width > other.left
                && top < other.bottom
                && top + height > other.top
        }) {
            x = left;
            y = top;
            break;
        }
    }
    SetWindowPos(
        hwnd,
        null_mut(),
        x,
        y,
        0,
        0,
        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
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
    if kind == Kind::TimerSettings {
        timer_list::init_control();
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
            TIMER_NAME | LINK => (
                windows_sys::core::w!("EDIT"),
                WS_TABSTOP | ES_AUTOHSCROLL as u32,
            ),
            SHOW_TIMER | TIMER_ACTION | RESET | DISMISS_ALERT | SKIP_WATER | CLOSE | TOGGLE
            | MINUS | PLUS | NEW_TIMER | REMOVE_TIMER | CAPTURE_LINK | OPEN_LINK => (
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
            TIMER_LIST => (
                WC_LISTVIEWW,
                WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
            ),
            HISTORY | BUCKETS => (
                windows_sys::core::w!("LISTBOX"),
                WS_TABSTOP | WS_VSCROLL | LBS_NOINTEGRALHEIGHT as u32,
            ),
            CLOCK => (windows_sys::core::w!("STATIC"), SS_CENTER | SS_CENTERIMAGE),
            HEADING if kind == Kind::Timer => (
                windows_sys::core::w!("STATIC"),
                SS_LEFT | SS_CENTERIMAGE | SS_ENDELLIPSIS | SS_NOPREFIX,
            ),
            TIMER_NAME_LABEL => (windows_sys::core::w!("STATIC"), SS_LEFT | SS_CENTERIMAGE),
            HEADING | STATUS if !kind.settings() => {
                (windows_sys::core::w!("STATIC"), SS_LEFT | SS_CENTERIMAGE)
            }
            _ => (windows_sys::core::w!("STATIC"), SS_LEFT),
        };
        CreateWindowExW(
            0,
            class,
            windows_sys::core::w!(""),
            WS_CHILD | style | if id == OPEN_LINK { 0 } else { WS_VISIBLE },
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
    if kind == Kind::TimerSettings {
        timer_list::init_columns(GetDlgItem(hwnd, TIMER_LIST));
    }
    if matches!(kind, Kind::Timer | Kind::WaterSettings) {
        SendDlgItemMessageW(hwnd, MINUTES, EM_SETLIMITTEXT, 3, 0);
    }
    if kind == Kind::Timer {
        SendDlgItemMessageW(hwnd, LINK, EM_SETLIMITTEXT, 65535, 0);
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
            (NEW_TIMER, "New timer"),
            (SHOW_TIMER, "Show timer"),
            (REMOVE_TIMER, "Remove timer"),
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
        Kind::Timer => &[
            (RESET, "Reset"),
            (TIMER_NAME_LABEL, "Timer name"),
            (MINUTES_LABEL, "Duration"),
            (UNIT, "min"),
            (LINK_LABEL, "URL when finished"),
            (CAPTURE_LINK, "Use current page"),
            (OPEN_LINK, "Open link"),
            (CLOSE, "Hide floating timer"),
        ],
        Kind::WaterAlert => &[
            (SKIP_WATER, "Skip"),
            (DISMISS_ALERT, "I drank"),
            (CLOSE, "Close"),
        ],
    };
    for &(id, key) in labels {
        set_text(hwnd, id, language.text(key));
    }
    if kind == Kind::TimerSettings {
        timer_list::localize(GetDlgItem(hwnd, TIMER_LIST), language);
    }
}

unsafe fn text(hwnd: HWND, id: i32) -> String {
    let length = GetWindowTextLengthW(GetDlgItem(hwnd, id)).max(0) as usize;
    let mut value = vec![0u16; length + 1];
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
                | (TIMER_NAME | LINK, EN_CHANGE)
                | (
                    SHOW_TIMER | TIMER_ACTION | RESET | DISMISS_ALERT | SKIP_WATER | TOGGLE | MINUS
                    | PLUS | STATISTICS | PREVIOUS | NEXT | TODAY | DAY | WEEK | MONTH | NEW_TIMER
                    | REMOVE_TIMER | CAPTURE_LINK | OPEN_LINK,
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
        WM_NOTIFY if kind == Kind::TimerSettings => timer_list::notify(hwnd, l),
        WM_CLOSE => {
            if kind == Kind::WaterAlert {
                post_command(hwnd, SKIP_WATER);
            } else if kind == Kind::Timer {
                post_command(hwnd, CLOSE);
            } else {
                if kind == Kind::WaterSettings {
                    post_command(hwnd, MINUTES);
                    post_command(hwnd, SERVING);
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

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Controls::{
        LVIR_BOUNDS, LVITEMW, LVM_GETITEMTEXTW, LVM_GETSUBITEMRECT, NMITEMACTIVATE, NM_CLICK,
    };

    #[test]
    fn timer_list_shows_live_clocks_and_activates_the_clicked_rows_link() {
        unsafe {
            let owner = CreateWindowExW(
                0,
                windows_sys::core::w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!owner.is_null());
            let mut ui = ReminderUi::new(owner);
            let now = ui.now();
            let reading = ui.state.add_timer(2);
            let paused = ui.state.add_timer(1);
            let first = &mut ui.state.timers[0];
            first.name = "Leitura".to_owned();
            first.hidden = true;
            first.link = "https://example.com/read".to_owned();
            first.toggle(now);
            let second = &mut ui.state.timers[1];
            second.hidden = true;
            second.link = "file:///tmp/page".to_owned();
            second.toggle(now);
            second.toggle(now + Duration::from_secs(10));
            ui.open_settings(OPEN_TIMER_SETTINGS, Language::Portuguese);
            let settings = ui.timer_settings;
            let list = GetDlgItem(settings, TIMER_LIST);
            assert!(!list.is_null());
            timer_list::select(list, 1);
            let cell = |row, column| {
                let mut text = [0u16; 64];
                let mut item = LVITEMW {
                    iSubItem: column,
                    pszText: text.as_mut_ptr(),
                    cchTextMax: text.len() as i32,
                    ..Default::default()
                };
                let len = SendMessageW(list, LVM_GETITEMTEXTW, row, &mut item as *mut _ as isize);
                String::from_utf16_lossy(&text[..len as usize])
            };
            ui.refresh_timer_list(Language::Portuguese, now + Duration::from_secs(15));
            assert_eq!(cell(0, 0), "Leitura");
            assert_eq!(cell(0, 1), "01:45");
            assert_eq!(cell(1, 1), "00:50");
            assert_eq!(cell(0, 2), "https://example.com/read");
            assert_eq!(cell(1, 2), "");
            ui.refresh_timer_list(Language::Portuguese, now + Duration::from_secs(20));
            assert_eq!(cell(0, 1), "01:40");
            assert_eq!(cell(1, 1), "00:50");
            assert_eq!(timer_list::selected_id(list), Some(paused));
            assert!(ui.timer_list_url(paused).is_none());

            let mut bounds = RECT {
                top: 2,
                left: LVIR_BOUNDS as i32,
                ..Default::default()
            };
            assert_ne!(
                SendMessageW(list, LVM_GETSUBITEMRECT, 0, &mut bounds as *mut _ as isize),
                0
            );
            let mut click = NMITEMACTIVATE {
                hdr: windows_sys::Win32::UI::Controls::NMHDR {
                    hwndFrom: list,
                    idFrom: TIMER_LIST as usize,
                    code: NM_CLICK,
                },
                ptAction: POINT {
                    x: bounds.left + 8,
                    y: bounds.top + 5,
                },
                ..Default::default()
            };
            SendMessageW(
                settings,
                WM_NOTIFY,
                TIMER_LIST as usize,
                &mut click as *mut _ as isize,
            );
            let mut message = MSG::default();
            let command = super::super::REMINDER_COMMAND;
            assert_ne!(
                PeekMessageW(&mut message, owner, command, command, PM_REMOVE),
                0
            );
            assert_eq!(message.wParam as i32, OPEN_LIST_LINK);
            assert_eq!(message.lParam as u64, reading);
            assert_eq!(
                ui.timer_list_url(reading).map(|(_, url)| url).as_deref(),
                Some("https://example.com/read")
            );
            DestroyWindow(settings);
            DestroyWindow(owner);
        }
    }

    #[test]
    fn hydration_confirmation_expires_without_recording_another_drink() {
        unsafe {
            let language = Language::Portuguese;
            let mut ui = ReminderUi::new(null_mut());
            ui.state.water_alert = true;
            ui.update(language);
            let alert = ui.water_alert;
            assert_ne!(IsWindowVisible(alert), 0);

            assert!(ui.command(DISMISS_ALERT, alert, language));
            assert_ne!(IsWindowVisible(alert), 0);
            assert_eq!(text(alert, TOTALS), "Você já bebeu 250 mL de água hoje.");
            ui.water_confirmation.as_mut().unwrap().expires_at = Instant::now();

            ui.update(language);
            assert_eq!(IsWindowVisible(alert), 0);
            assert!(ui.water_confirmation.is_none());
            assert_eq!(ui.state.hydration.drinks.len(), 1);

            ui.state.water_alert = true;
            ui.update(language);
            assert_ne!(IsWindowVisible(alert), 0);
            assert_eq!(text(alert, HEADING), "Hora de beber água");
            DestroyWindow(alert);
        }
    }
}
