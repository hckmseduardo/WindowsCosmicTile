use super::desktop::wide;
use crate::reminders::{Countdown, Reminders};
use cosmitile::i18n::Language;
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{
            InitCommonControlsEx, EM_SETLIMITTEXT, ICC_PROGRESS_CLASS, INITCOMMONCONTROLSEX,
            PBM_GETPOS, PBM_SETPOS, PBM_SETRANGE32, PROGRESS_CLASSW,
        },
        HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow, SystemParametersInfoForDpi},
        Input::KeyboardAndMouse::{EnableWindow, VK_ESCAPE, VK_RETURN},
        WindowsAndMessaging::*,
    },
};

pub const OPEN_SETTINGS: i32 = 200;
pub const SHOW_TIMER: i32 = 201;
const APPLY: i32 = 202;
const TIMER_ACTION: i32 = 203;
const RESET: i32 = 204;
const DISMISS_TIMER: i32 = 205;
const DISMISS_WATER: i32 = 206;
const DISMISS_ALERT: i32 = 207;

const TIMER_ENABLED: i32 = 301;
const TIMER_MINUTES: i32 = 302;
const WATER_ENABLED: i32 = 303;
const WATER_MINUTES: i32 = 304;
const WATER_STATUS: i32 = 305;
const CLOCK: i32 = 306;
const TIMER_STATUS: i32 = 307;
const HEADING: i32 = 308;
const PROGRESS: i32 = 309;
const TIMER_LABEL: i32 = 310;
const WATER_LABEL: i32 = 311;
const DETAIL: i32 = 312;
const FONT_SLOT: i32 = 0;
const LARGE_FONT_SLOT: i32 = size_of::<isize>() as i32;
const CLASS: &str = "WindowsCosmicTile.Reminders";

#[repr(usize)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Settings = 1,
    Timer,
    TimerAlert,
    WaterAlert,
}

impl Kind {
    fn from_value(value: usize) -> Self {
        match value {
            2 => Self::Timer,
            3 => Self::TimerAlert,
            4 => Self::WaterAlert,
            _ => Self::Settings,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Settings => "Timers and reminders",
            Self::Timer => "Floating timer",
            Self::TimerAlert => "Time is up",
            Self::WaterAlert => "Time to drink water",
        }
    }

    fn size(self) -> (i32, i32) {
        match self {
            Self::Settings => (410, 230),
            Self::Timer => (270, 143),
            Self::TimerAlert | Self::WaterAlert => (342, 105),
        }
    }

    fn controls(self) -> &'static [(i32, [i32; 4])] {
        match self {
            Self::Settings => &[
                (TIMER_ENABLED, [16, 12, 373, 24]),
                (TIMER_LABEL, [35, 47, 208, 20]),
                (TIMER_MINUTES, [255, 43, 70, 26]),
                (SHOW_TIMER, [35, 78, 213, 28]),
                (WATER_ENABLED, [16, 119, 373, 24]),
                (WATER_LABEL, [35, 153, 208, 20]),
                (WATER_MINUTES, [255, 149, 70, 26]),
                (WATER_STATUS, [35, 189, 260, 23]),
                (APPLY, [304, 186, 90, 29]),
            ],
            Self::Timer => &[
                (CLOCK, [15, 7, 240, 48]),
                (PROGRESS, [16, 59, 238, 7]),
                (TIMER_STATUS, [16, 74, 238, 21]),
                (TIMER_ACTION, [16, 104, 135, 27]),
                (RESET, [163, 104, 91, 27]),
            ],
            Self::TimerAlert | Self::WaterAlert => &[
                (HEADING, [16, 10, 304, 23]),
                (DETAIL, [16, 38, 310, 23]),
                (DISMISS_ALERT, [211, 66, 115, 28]),
            ],
        }
    }

    fn dismiss_id(self) -> i32 {
        match self {
            Self::TimerAlert => DISMISS_TIMER,
            Self::WaterAlert => DISMISS_WATER,
            _ => 0,
        }
    }
}

pub struct ReminderUi {
    pub timer_enabled: bool,
    pub water_enabled: bool,
    pub timer_minutes: u32,
    pub water_minutes: u32,
    owner: HWND,
    settings: HWND,
    timer: HWND,
    timer_alert: HWND,
    water_alert: HWND,
    alert_monitor: HMONITOR,
    state: Reminders,
}

impl ReminderUi {
    pub unsafe fn new(owner: HWND) -> Self {
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            cbWndExtra: 2 * size_of::<isize>() as i32,
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            lpszClassName: wide(CLASS).as_ptr(),
            ..zeroed()
        });
        InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_PROGRESS_CLASS,
        });
        Self {
            timer_enabled: false,
            water_enabled: false,
            timer_minutes: 5,
            water_minutes: 30,
            owner,
            settings: null_mut(),
            timer: null_mut(),
            timer_alert: null_mut(),
            water_alert: null_mut(),
            alert_monitor: null_mut(),
            state: Reminders::default(),
        }
    }

    pub unsafe fn start(&mut self, language: Language) {
        self.schedule_water();
        if self.timer_enabled {
            self.show_timer(language);
        }
    }

    pub fn minutes(text: &str, fallback: u32) -> u32 {
        text.trim()
            .parse::<i64>()
            .map_or(fallback, |n| n.clamp(1, 999) as u32)
    }

    fn timer_duration(&self) -> Duration {
        Duration::from_secs(u64::from(self.timer_minutes) * 60)
    }

    fn schedule_water(&mut self) {
        let interval = Duration::from_secs(u64::from(self.water_minutes) * 60);
        self.state
            .set_water_interval(self.water_enabled.then_some(interval), Instant::now());
    }

    /// Returns whether the app should save changed preferences.
    pub unsafe fn command(&mut self, command: i32, language: Language) -> bool {
        match command {
            OPEN_SETTINGS => self.show_settings(language),
            SHOW_TIMER => self.show_timer(language),
            APPLY if !self.settings.is_null() => {
                let enabled = checked(self.settings, TIMER_ENABLED);
                if enabled != self.timer_enabled {
                    self.timer_enabled = enabled;
                    self.state.reset_timer();
                    if enabled {
                        self.show_timer(language);
                    } else {
                        ShowWindow(self.timer, SW_HIDE);
                    }
                }
                self.timer_minutes =
                    Self::minutes(&text(self.settings, TIMER_MINUTES), self.timer_minutes);
                self.water_minutes =
                    Self::minutes(&text(self.settings, WATER_MINUTES), self.water_minutes);
                self.water_enabled = checked(self.settings, WATER_ENABLED);
                self.schedule_water();
                self.settings_values();
                self.update(language);
                return true;
            }
            TIMER_ACTION if self.timer_enabled => self
                .state
                .toggle_timer(Instant::now(), self.timer_duration()),
            RESET => self.state.reset_timer(),
            DISMISS_TIMER => self.state.timer_alert = false,
            DISMISS_WATER => self.state.water_alert = false,
            _ => return false,
        }
        self.update(language);
        false
    }

    unsafe fn settings_values(&self) {
        let hwnd = self.settings;
        for (id, enabled) in [
            (TIMER_ENABLED, self.timer_enabled),
            (WATER_ENABLED, self.water_enabled),
        ] {
            SendDlgItemMessageW(hwnd, id, BM_SETCHECK, usize::from(enabled), 0);
        }
        set_text(hwnd, TIMER_MINUTES, &self.timer_minutes.to_string());
        set_text(hwnd, WATER_MINUTES, &self.water_minutes.to_string());
        EnableWindow(GetDlgItem(hwnd, SHOW_TIMER), self.timer_enabled.into());
    }

    unsafe fn show_settings(&mut self, language: Language) {
        if self.settings.is_null() {
            self.settings = create(self.owner, Kind::Settings, language, cursor_monitor());
        }
        if !self.settings.is_null() {
            if IsWindowVisible(self.settings) == 0 {
                localize(self.settings, Kind::Settings, language);
                self.settings_values();
            }
            ShowWindow(self.settings, SW_SHOWNORMAL);
            SetForegroundWindow(self.settings);
        }
    }

    unsafe fn show_timer(&mut self, language: Language) {
        if !self.timer_enabled {
            return;
        }
        if self.timer.is_null() {
            self.timer = create(self.owner, Kind::Timer, language, cursor_monitor());
        }
        show_floating(self.timer);
    }

    pub unsafe fn display_changed(&mut self, language: Language) {
        self.alert_monitor = null_mut();
        for hwnd in [self.timer, self.settings] {
            if !hwnd.is_null() {
                keep_on_screen(hwnd);
            }
        }
        self.update(language);
    }

    pub unsafe fn translate(&self, message: &mut MSG) -> bool {
        let hwnd = GetAncestor(message.hwnd, GA_ROOT);
        if hwnd.is_null()
            || ![
                self.settings,
                self.timer,
                self.timer_alert,
                self.water_alert,
            ]
            .contains(&hwnd)
        {
            return false;
        }
        if message.message == WM_KEYDOWN && message.wParam == VK_ESCAPE as usize {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
            return true;
        }
        if hwnd == self.settings
            && message.message == WM_KEYDOWN
            && message.wParam == VK_RETURN as usize
            && [TIMER_MINUTES, WATER_MINUTES].contains(&GetDlgCtrlID(message.hwnd))
        {
            PostMessageW(self.owner, super::REMINDER_COMMAND, APPLY as usize, 0);
            return true;
        }
        IsDialogMessageW(hwnd, message) != 0
    }

    pub unsafe fn language_changed(&mut self, language: Language) {
        for (hwnd, kind) in [
            (self.settings, Kind::Settings),
            (self.timer, Kind::Timer),
            (self.timer_alert, Kind::TimerAlert),
            (self.water_alert, Kind::WaterAlert),
        ] {
            if !hwnd.is_null() {
                localize(hwnd, kind, language);
            }
        }
        self.update(language);
    }

    pub unsafe fn update(&mut self, language: Language) {
        let now = Instant::now();
        self.state.update(now);
        if IsWindowVisible(self.settings) != 0 {
            let status = match self.state.water_remaining(now) {
                Some(remaining) => format!(
                    "{} {}",
                    language.text("Next reminder in"),
                    clock_text(remaining)
                ),
                None => language.text("Off").to_owned(),
            };
            set_text(self.settings, WATER_STATUS, &status);
        }
        if IsWindowVisible(self.timer) != 0 {
            let remaining = self.state.timer_remaining(now, self.timer_duration());
            set_text(self.timer, CLOCK, &clock_text(remaining));
            let (action, status) = match self.state.countdown {
                Countdown::Idle => ("Start", "Ready to start"),
                Countdown::Running(_) => ("Pause", "Running"),
                Countdown::Paused(_) => ("Resume", "Paused"),
                Countdown::Finished => ("Restart timer", "Time is up"),
            };
            set_text(self.timer, TIMER_ACTION, language.text(action));
            set_text(self.timer, TIMER_STATUS, language.text(status));
            let progress = if self.state.timer_length.is_zero() {
                1000
            } else {
                (1000.0 * remaining.as_secs_f64() / self.state.timer_length.as_secs_f64()) as usize
            };
            if SendDlgItemMessageW(self.timer, PROGRESS, PBM_GETPOS, 0, 0) != progress as isize {
                SendDlgItemMessageW(self.timer, PROGRESS, PBM_SETPOS, progress, 0);
            }
        }
        self.update_alerts(language);
    }

    unsafe fn update_alerts(&mut self, language: Language) {
        if !self.state.timer_alert && !self.state.water_alert {
            self.alert_monitor = null_mut();
        } else if work_area(self.alert_monitor).is_none() {
            self.alert_monitor = cursor_monitor();
        }
        let area = work_area(self.alert_monitor);
        let mut bottom = area.map_or(0, |rect| rect.bottom);
        for (shown, hwnd, kind) in [
            (
                self.state.timer_alert,
                &mut self.timer_alert,
                Kind::TimerAlert,
            ),
            (
                self.state.water_alert,
                &mut self.water_alert,
                Kind::WaterAlert,
            ),
        ] {
            if shown {
                let Some(area) = area else { continue };
                if hwnd.is_null() {
                    *hwnd = create(self.owner, kind, language, self.alert_monitor);
                }
                if !hwnd.is_null() {
                    let dpi = GetDpiForWindow(*hwnd) as i32;
                    let margin = scale(14, dpi);
                    let rect = bounds(*hwnd);
                    let height = rect.bottom - rect.top;
                    let x = (area.right - (rect.right - rect.left) - margin).max(area.left);
                    let y = (bottom - height - margin).max(area.top);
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
            } else if IsWindowVisible(*hwnd) != 0 {
                ShowWindow(*hwnd, SW_HIDE);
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
    if monitor.is_null() {
        return None;
    }
    let mut information = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..zeroed()
    };
    (GetMonitorInfoW(monitor, &mut information) != 0).then_some(information.rcWork)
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

unsafe fn show_floating(hwnd: HWND) {
    if !hwnd.is_null() {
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
}

unsafe fn create(owner: HWND, kind: Kind, language: Language, monitor: HMONITOR) -> HWND {
    let area = work_area(monitor).unwrap_or_default();
    let mut ex_style = WS_EX_TOOLWINDOW | WS_EX_CONTROLPARENT;
    if kind != Kind::Settings {
        ex_style |= WS_EX_TOPMOST;
    }
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
    let instance = GetModuleHandleW(null());
    let hwnd = CreateWindowExW(
        ex_style,
        wide(CLASS).as_ptr(),
        wide(language.text(kind.title())).as_ptr(),
        style,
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
    let dpi = GetDpiForWindow(hwnd).max(96);
    let (width, height) = kind.size();
    let mut rect = RECT {
        right: scale(width, dpi as i32),
        bottom: scale(height, dpi as i32),
        ..zeroed()
    };
    AdjustWindowRectExForDpi(&mut rect, style, 0, ex_style, dpi);
    SetWindowPos(
        hwnd,
        null_mut(),
        0,
        0,
        rect.right - rect.left,
        rect.bottom - rect.top,
        SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
    );
    for &(id, _) in kind.controls() {
        let (class, style, ex_style) = match id {
            TIMER_ENABLED | WATER_ENABLED => (
                windows_sys::core::w!("BUTTON"),
                BS_AUTOCHECKBOX as u32 | WS_TABSTOP,
                0,
            ),
            TIMER_MINUTES | WATER_MINUTES => (
                windows_sys::core::w!("EDIT"),
                ES_NUMBER as u32 | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                WS_EX_CLIENTEDGE,
            ),
            SHOW_TIMER | APPLY | TIMER_ACTION | RESET | DISMISS_ALERT => {
                (windows_sys::core::w!("BUTTON"), WS_TABSTOP, 0)
            }
            PROGRESS => (PROGRESS_CLASSW, 0, 0),
            _ => (windows_sys::core::w!("STATIC"), 0, 0),
        };
        CreateWindowExW(
            ex_style,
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
    for id in [TIMER_MINUTES, WATER_MINUTES] {
        SendDlgItemMessageW(hwnd, id, EM_SETLIMITTEXT, 12, 0);
    }
    SendDlgItemMessageW(hwnd, PROGRESS, PBM_SETRANGE32, 0, 1000);
    layout(hwnd, kind, dpi);
    localize(hwnd, kind, language);
    hwnd
}

unsafe fn layout(hwnd: HWND, kind: Kind, dpi: u32) {
    let mut metrics: NONCLIENTMETRICSW = zeroed();
    metrics.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
    let has_metrics = SystemParametersInfoForDpi(
        SPI_GETNONCLIENTMETRICS,
        metrics.cbSize,
        (&mut metrics as *mut NONCLIENTMETRICSW).cast(),
        0,
        dpi,
    ) != 0;
    let mut font = null_mut();
    let mut large = null_mut();
    if has_metrics {
        font = CreateFontIndirectW(&metrics.lfMessageFont);
        if kind != Kind::Settings {
            let mut face = metrics.lfMessageFont;
            face.lfHeight = -scale(if kind == Kind::Timer { 38 } else { 18 }, dpi as i32);
            face.lfWeight = FW_SEMIBOLD as i32;
            large = CreateFontIndirectW(&face);
        }
    }
    for &(id, rect) in kind.controls() {
        let control = GetDlgItem(hwnd, id);
        let [x, y, width, height] = rect.map(|value| scale(value, dpi as i32));
        MoveWindow(control, x, y, width, height, 1);
        let selected = if (id == CLOCK || id == HEADING) && !large.is_null() {
            large
        } else {
            font
        };
        SendMessageW(control, WM_SETFONT, selected as usize, 1);
    }
    for (slot, replacement) in [(FONT_SLOT, font), (LARGE_FONT_SLOT, large)] {
        let old = SetWindowLongPtrW(hwnd, slot, replacement as isize);
        if old != 0 {
            DeleteObject(old as HGDIOBJ);
        }
    }
}

unsafe fn localize(hwnd: HWND, kind: Kind, language: Language) {
    SetWindowTextW(hwnd, wide(language.text(kind.title())).as_ptr());
    let labels: &[(i32, &'static str)] = match kind {
        Kind::Settings => &[
            (TIMER_ENABLED, "Enable floating timer"),
            (TIMER_LABEL, "Duration in minutes"),
            (SHOW_TIMER, "Show floating timer"),
            (WATER_ENABLED, "Enable water reminders"),
            (WATER_LABEL, "Interval in minutes"),
            (APPLY, "Apply"),
        ],
        Kind::Timer => &[(RESET, "Reset")],
        Kind::TimerAlert => &[
            (HEADING, "Time is up"),
            (DETAIL, "The countdown has ended."),
            (DISMISS_ALERT, "OK"),
        ],
        Kind::WaterAlert => &[
            (HEADING, "Time to drink water"),
            (DETAIL, "Take a break to hydrate."),
            (DISMISS_ALERT, "I drank"),
        ],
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

unsafe fn checked(hwnd: HWND, id: i32) -> bool {
    SendDlgItemMessageW(hwnd, id, BM_GETCHECK, 0, 0) == 1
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
            let id = if id == DISMISS_ALERT {
                kind.dismiss_id()
            } else {
                id
            };
            if w >> 16 == 0 && (SHOW_TIMER..=DISMISS_WATER).contains(&id) {
                PostMessageW(
                    GetWindow(hwnd, GW_OWNER),
                    super::REMINDER_COMMAND,
                    id as usize,
                    0,
                );
            }
            0
        }
        WM_CLOSE => {
            if kind.dismiss_id() == 0 {
                ShowWindow(hwnd, SW_HIDE);
            } else {
                PostMessageW(
                    GetWindow(hwnd, GW_OWNER),
                    super::REMINDER_COMMAND,
                    kind.dismiss_id() as usize,
                    0,
                );
            }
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
            layout(hwnd, kind, (w & 0xffff) as u32);
            0
        }
        WM_CTLCOLORSTATIC if GetDlgCtrlID(l as HWND) == HEADING => {
            let brush = GetSysColorBrush(COLOR_BTNFACE);
            let color = match kind {
                Kind::TimerAlert => 0x0000449b, // Orange on the native light panel.
                Kind::WaterAlert => 0x009f5810, // Blue on the native light panel.
                _ => GetSysColor(COLOR_BTNTEXT),
            };
            SetTextColor(w as HDC, color);
            SetBkColor(w as HDC, GetSysColor(COLOR_BTNFACE));
            brush as isize
        }
        WM_NCDESTROY => {
            for slot in [FONT_SLOT, LARGE_FONT_SLOT] {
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
