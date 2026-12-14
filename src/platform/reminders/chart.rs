use super::*;
use crate::reminders::{chart::Period, Hydration};
use chrono::{Datelike, Days};
use windows_sys::Win32::UI::Controls::{
    InitCommonControlsEx, BST_CHECKED, BST_UNCHECKED, DTM_GETSYSTEMTIME, DTM_SETRANGE,
    DTM_SETSYSTEMTIME, GDTR_MAX, GDTR_MIN, GDT_VALID, ICC_DATE_CLASSES, INITCOMMONCONTROLSEX,
};

pub(super) const DAY: i32 = 360;
pub(super) const WEEK: i32 = 361;
pub(super) const MONTH: i32 = 362;
pub(super) const PREVIOUS: i32 = 363;
pub(super) const DATE: i32 = 364;
pub(super) const NEXT: i32 = 365;
pub(super) const TODAY: i32 = 366;
pub(super) const PERIOD_TOTAL: i32 = 367;
pub(super) const CHART: i32 = 368;
pub(super) const BUCKETS: i32 = 369;
pub(super) const BREAKDOWN: i32 = 370;

pub(super) const CONTROLS: &[i32] = &[
    HEADING,
    DAY,
    WEEK,
    MONTH,
    PREVIOUS,
    DATE,
    NEXT,
    TODAY,
    PERIOD_TOTAL,
    CHART,
    BREAKDOWN,
    BUCKETS,
    CLOSE,
];

pub(super) const SURFACE: u32 = 0x101a2c;
const TOP: u32 = 0x172941;
const EDGE: u32 = 0x354964;
const AXIS: u32 = 0xb9cada;
const GRID: u32 = 0x31405a;
const PALETTE: [(u32, u32); 4] = [
    (0x5bdcfb, 0x216b98),
    (0x51e7bb, 0x1b796c),
    (0x75a8ff, 0x344d9a),
    (0xbe99ff, 0x6144a1),
];

pub(super) unsafe fn fit_monitor(hwnd: HWND, monitor: HMONITOR) {
    if let Some(info) = monitor_info(monitor) {
        let area = info.rcMonitor;
        SetWindowPos(
            hwnd,
            null_mut(),
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub(super) unsafe fn layout(hwnd: HWND, dpi: i32) {
    let mut client = RECT::default();
    GetClientRect(hwnd, &mut client);
    if client.right <= 0 || client.bottom <= 0 {
        return;
    }
    let s = |value| scale(value, dpi);
    let move_control = |id, x, y, width: i32, height: i32| {
        MoveWindow(GetDlgItem(hwnd, id), x, y, width.max(1), height.max(1), 1);
    };
    let margin = (client.right / 26).clamp(s(12), s(42));
    let top = s(22);
    let right = client.right - margin;
    let width = right - margin;
    let close_width = s(92);
    move_control(HEADING, margin + s(50), top, width - s(154), s(42));
    move_control(CLOSE, right - close_width, top + s(4), close_width, s(34));

    let controls_y = top + s(56);
    let compact = width < s(718);
    let segments = (width / if compact { 1 } else { 2 }).min(s(268));
    let tab_width = (segments - s(12)) / 3;
    for (index, id) in [DAY, WEEK, MONTH].into_iter().enumerate() {
        move_control(
            id,
            margin + index as i32 * (tab_width + s(6)),
            controls_y,
            tab_width,
            s(34),
        );
    }

    let date_width = width.min(s(424));
    let date_y = controls_y + if compact { s(42) } else { 0 };
    let mut x = if compact { margin } else { right - date_width };
    let control_width = date_width - s(6) * 3;
    for (id, share) in [(PREVIOUS, 22), (DATE, 35), (NEXT, 20), (TODAY, 23)] {
        let width = control_width * share / 100;
        move_control(id, x, date_y, width, s(34));
        x += width + s(6);
    }

    let summary_y = date_y + s(48);
    move_control(PERIOD_TOTAL, margin, summary_y, width, s(36));
    let chart_y = summary_y + s(42);
    let sidebar = width >= s(850);
    let gap = s(16);
    let sidebar_width = s(220);
    let plot_width = if sidebar {
        width - sidebar_width - gap
    } else {
        width
    };
    let bottom = client.bottom - margin;
    let available = bottom - chart_y;
    let plot_height = if sidebar {
        available
    } else {
        available - (available / 4).clamp(s(60), s(136))
    };
    move_control(CHART, margin, chart_y, plot_width, plot_height);
    let (list_x, list_y, list_width) = if sidebar {
        (right - sidebar_width, chart_y, sidebar_width)
    } else {
        (margin, chart_y + plot_height + s(6), width)
    };
    move_control(BREAKDOWN, list_x, list_y, list_width, s(24));
    move_control(
        BUCKETS,
        list_x,
        list_y + s(24),
        list_width,
        bottom - list_y - s(24),
    );
    InvalidateRect(hwnd, null(), 0);
}

pub(super) unsafe fn gradient(dc: HDC, area: RECT, top: u32, bottom: u32) {
    let vertex = |x, y, rgb| TRIVERTEX {
        x,
        y,
        Red: ((rgb >> 16) as u16 & 0xff) << 8,
        Green: ((rgb >> 8) as u16 & 0xff) << 8,
        Blue: (rgb as u16 & 0xff) << 8,
        Alpha: 0,
    };
    let corners = [
        vertex(area.left, area.top, top),
        vertex(area.right, area.bottom, bottom),
    ];
    let rectangle = GRADIENT_RECT {
        UpperLeft: 0,
        LowerRight: 1,
    };
    if GdiGradientFill(
        dc,
        corners.as_ptr(),
        2,
        &rectangle as *const _ as *const _,
        1,
        GRADIENT_FILL_RECT_V,
    ) == 0
    {
        appearance::fill(dc, &area, top);
    }
}

pub(super) unsafe fn init_date_control() {
    InitCommonControlsEx(&INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_DATE_CLASSES,
    });
}

fn system_date(date: NaiveDate) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: date.year() as u16,
        wMonth: date.month() as u16,
        wDay: date.day() as u16,
        ..Default::default()
    }
}

unsafe fn picker_date(hwnd: HWND) -> Option<NaiveDate> {
    let mut value = SYSTEMTIME::default();
    let valid = SendDlgItemMessageW(
        hwnd,
        DATE,
        DTM_GETSYSTEMTIME,
        0,
        &mut value as *mut _ as isize,
    );
    (valid == GDT_VALID as isize)
        .then(|| {
            NaiveDate::from_ymd_opt(value.wYear.into(), value.wMonth.into(), value.wDay.into())
        })
        .flatten()
}

#[derive(Default)]
pub(super) struct ChartView {
    period: Period,
    selection: Option<NaiveDate>,
    displayed: Option<(NaiveDate, NaiveDate, Period, usize, Language, i32)>,
}

impl ChartView {
    pub(super) fn invalidate(&mut self) {
        self.displayed = None;
    }

    fn earliest() -> NaiveDate {
        // Supported by the Windows common date picker.
        NaiveDate::from_ymd_opt(1753, 1, 1).unwrap()
    }

    pub(super) unsafe fn command(&mut self, hwnd: HWND, id: i32) {
        let today = Local::now().date_naive();
        let range = self.period.range(self.selection.unwrap_or(today));
        let date = match id {
            DAY | WEEK | MONTH => {
                self.period = match id {
                    WEEK => Period::Week,
                    MONTH => Period::Month,
                    _ => Period::Day,
                };
                return;
            }
            PREVIOUS => self.period.range(range.start - Days::new(1)).start,
            NEXT if range.end <= today => {
                if self.period.range(today).contains(&range.end) {
                    today
                } else {
                    range.end
                }
            }
            TODAY => today,
            DATE => {
                let Some(date) = picker_date(hwnd) else {
                    return;
                };
                date
            }
            _ => return,
        }
        .clamp(Self::earliest(), today);
        self.selection = (date != today).then_some(date);
    }

    pub(super) unsafe fn refresh(&mut self, hwnd: HWND, hydration: &Hydration, language: Language) {
        let now = Local::now();
        let today = now.date_naive();
        let date = self.selection.unwrap_or(today).min(today);
        let key = (
            today,
            date,
            self.period,
            hydration.drinks.len(),
            language,
            now.offset().local_minus_utc(),
        );
        if self.displayed == Some(key) {
            return;
        }
        self.displayed = Some(key);
        let range = self.period.range(date);
        let values = self.period.buckets(hydration, &range);
        let limits = [system_date(Self::earliest()), system_date(today)];
        SendDlgItemMessageW(
            hwnd,
            DATE,
            DTM_SETRANGE,
            (GDTR_MIN | GDTR_MAX) as usize,
            limits.as_ptr() as isize,
        );
        if picker_date(hwnd) != Some(date) {
            SendDlgItemMessageW(
                hwnd,
                DATE,
                DTM_SETSYSTEMTIME,
                GDT_VALID as usize,
                &system_date(date) as *const _ as isize,
            );
        }
        for (id, period) in [
            (DAY, Period::Day),
            (WEEK, Period::Week),
            (MONTH, Period::Month),
        ] {
            let checked = if self.period == period {
                BST_CHECKED
            } else {
                BST_UNCHECKED
            };
            SendDlgItemMessageW(hwnd, id, BM_SETCHECK, checked as usize, 0);
        }
        EnableWindow(GetDlgItem(hwnd, NEXT), (range.end <= today).into());
        EnableWindow(
            GetDlgItem(hwnd, PREVIOUS),
            (range.start > Self::earliest()).into(),
        );
        let date_format = if language == Language::English {
            "%Y-%m-%d"
        } else {
            "%d/%m/%Y"
        };
        let caption = if self.period == Period::Day {
            date.format(date_format).to_string()
        } else {
            format!(
                "{} – {}",
                range.start.format(date_format),
                (range.end - Days::new(1)).format(date_format)
            )
        };
        let total: u64 = values.iter().sum();
        let summary = format!("{caption}    ·    {total} mL");
        set_text(hwnd, PERIOD_TOTAL, &summary);
        set_text(
            hwnd,
            CHART,
            if total == 0 {
                language.text("No drinks in this period")
            } else {
                &summary
            },
        );

        // The keyboard-accessible breakdown also supplies the bar heights and tick labels.
        let list = GetDlgItem(hwnd, BUCKETS);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for (i, &ml) in values.iter().enumerate() {
            let label = if self.period == Period::Day {
                format!("{i:02}h")
            } else {
                let format = if language == Language::English {
                    "%m/%d"
                } else {
                    "%d/%m"
                };
                (range.start + Days::new(i as u64))
                    .format(format)
                    .to_string()
            };
            let row = wide(&format!("{label}    ·    {ml} mL"));
            let index = SendMessageW(list, LB_ADDSTRING, 0, row.as_ptr() as isize);
            if index >= 0 {
                SendMessageW(list, LB_SETITEMDATA, index as usize, ml as isize);
            }
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, null(), 1);
        InvalidateRect(GetDlgItem(hwnd, CHART), null(), 1);
    }
}

pub(super) unsafe fn paint(hwnd: HWND, draw: &DRAWITEMSTRUCT) {
    let dc = draw.hDC;
    let area = draw.rcItem;
    let dpi = GetDpiForWindow(hwnd) as i32;
    let s = |value| scale(value, dpi);
    appearance::fill(dc, &area, SURFACE);
    appearance::bordered(dc, area, s(16), EDGE, SURFACE);

    let list = GetDlgItem(hwnd, BUCKETS);
    let count = SendMessageW(list, LB_GETCOUNT, 0, 0).clamp(0, 31) as usize;
    if count == 0 {
        return;
    }
    let values: Vec<_> = (0..count)
        .map(|i| SendMessageW(list, LB_GETITEMDATA, i, 0).max(0) as u64)
        .collect();
    let peak = values.iter().copied().max().unwrap_or(0);
    let interval = if peak < 100 {
        25
    } else {
        peak.div_ceil(400) * 100
    };
    let ceiling = interval * 4;
    let old = SelectObject(dc, GetWindowLongPtrW(hwnd, FONT_SLOT) as HFONT);
    SetTextColor(dc, appearance::color(AXIS));
    SetBkMode(dc, TRANSPARENT as i32);
    let caption = |value: &str, mut rect: RECT, align| {
        DrawTextW(
            dc,
            wide(value).as_ptr(),
            -1,
            &mut rect,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | align,
        );
    };
    let mut measure = RECT::default();
    DrawTextW(
        dc,
        wide(&format!("{ceiling} mL")).as_ptr(),
        -1,
        &mut measure,
        DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
    );
    let left = area.left + measure.right + s(30);
    let right = area.right - s(20);
    let top = area.top + s(22);
    let bottom = area.bottom - s(33);
    let height = bottom - top;
    let width = right - left;
    if height > 0 && width > 0 {
        gradient(
            dc,
            RECT {
                left,
                top,
                right,
                bottom,
            },
            TOP,
            SURFACE,
        );
        for step in 0..=4 {
            let y = bottom - height * step / 4;
            appearance::fill(
                dc,
                &RECT {
                    left,
                    top: y,
                    right,
                    bottom: y + 1,
                },
                GRID,
            );
            caption(
                &format!("{} mL", interval * step as u64),
                RECT {
                    left: area.left + s(8),
                    right: left - s(10),
                    top: y - s(10),
                    bottom: y + s(10),
                },
                DT_RIGHT,
            );
        }

        let default_stride = match count {
            7 => 1,
            24 => 4,
            _ => 5,
        };
        let stride = default_stride.max((s(46) as usize * count).div_ceil(width as usize));
        for (i, &ml) in values.iter().enumerate() {
            let x = left + width * i as i32 / count as i32;
            let next = left + width * (i + 1) as i32 / count as i32;
            let center = (x + next) / 2;
            if ml > 0 {
                let bar_width = ((next - x) * 7 / 10).clamp(1, s(88));
                let bar_height = (ml * height as u64).div_ceil(ceiling) as i32;
                let bar = RECT {
                    left: center - bar_width / 2,
                    right: center - bar_width / 2 + bar_width,
                    top: bottom - bar_height,
                    bottom,
                };
                let (light, dark) = PALETTE[i * PALETTE.len() / count];
                paint_bar(dc, bar, s(6), light, dark);
            }
            if i % stride == 0 {
                let length = SendMessageW(list, LB_GETTEXTLEN, i, 0);
                if length <= 0 {
                    continue;
                }
                let mut row = vec![0u16; length as usize + 1];
                SendMessageW(list, LB_GETTEXT, i, row.as_mut_ptr() as isize);
                let row = String::from_utf16_lossy(&row[..length as usize]);
                let label = row.split_whitespace().next().unwrap_or("");
                caption(
                    label,
                    RECT {
                        left: center - s(23),
                        right: center + s(23),
                        top: bottom + s(3),
                        bottom: area.bottom - s(4),
                    },
                    DT_CENTER,
                );
            }
        }
        if peak == 0 {
            let message = text(hwnd, CHART);
            let mut label = RECT::default();
            DrawTextW(
                dc,
                wide(&message).as_ptr(),
                -1,
                &mut label,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            let center_x = (left + right) / 2;
            let center_y = (top + bottom) / 2;
            let half_width = (label.right / 2 + s(14)).min(width / 2);
            let chip = RECT {
                left: center_x - half_width,
                right: center_x + half_width,
                top: center_y - s(17),
                bottom: center_y + s(17),
            };
            appearance::bordered(dc, chip, s(12), EDGE, SURFACE);
            caption(&message, chip, DT_CENTER);
        }
    }
    SelectObject(dc, old);
}

unsafe fn paint_bar(dc: HDC, area: RECT, radius: i32, light: u32, dark: u32) {
    let diameter = (radius * 2)
        .min(area.right - area.left)
        .min(area.bottom - area.top);
    if diameter < 2 {
        appearance::fill(dc, &area, light);
        return;
    }
    let saved = SaveDC(dc);
    if saved == 0 {
        gradient(dc, area, light, dark);
        return;
    }
    let clip = CreateRoundRectRgn(
        area.left,
        area.top,
        area.right,
        area.bottom,
        diameter,
        diameter,
    );
    if !clip.is_null() {
        ExtSelectClipRgn(dc, clip, RGN_AND);
        DeleteObject(clip);
    }
    gradient(dc, area, light, dark);
    RestoreDC(dc, saved);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminders::Drink;
    use chrono::TimeZone;
    use std::rc::Rc;

    #[test]
    fn statistics_fills_the_monitor_and_keeps_breakdown_visible() {
        unsafe {
            let _ui = ReminderUi::new(null_mut());
            let monitor = cursor_monitor();
            let hwnd = create(null_mut(), Kind::Statistics, Language::English, monitor);
            assert!(!hwnd.is_null());
            let screen = monitor_info(monitor).unwrap().rcMonitor;
            let window = bounds(hwnd);
            assert_eq!(
                [window.left, window.top, window.right, window.bottom],
                [screen.left, screen.top, screen.right, screen.bottom]
            );

            let dpi = GetDpiForWindow(hwnd) as i32;
            for (width, height, side_by_side) in [(1200, 760, true), (560, 760, false)] {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    scale(width, dpi),
                    scale(height, dpi),
                    SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
                let window = bounds(hwnd);
                let plot = bounds(GetDlgItem(hwnd, CHART));
                let list = bounds(GetDlgItem(hwnd, BUCKETS));
                assert!(plot.bottom - plot.top > scale(height / 2, dpi));
                assert!(list.right <= window.right && list.bottom <= window.bottom);
                if side_by_side {
                    assert!(list.left > plot.right);
                } else {
                    assert!(list.top > plot.bottom);
                }
            }
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn calendar_selection_loads_saved_drinks_and_refreshes_without_losing_the_month() {
        unsafe {
            let mut ui = ReminderUi::new(null_mut());
            let hwnd = create(
                null_mut(),
                Kind::Statistics,
                Language::Portuguese,
                cursor_monitor(),
            );
            assert!(!hwnd.is_null());
            let date = NaiveDate::from_ymd_opt(2024, 2, 29).unwrap();
            let drink = Drink {
                confirmed_at: Local
                    .with_ymd_and_hms(2024, 2, 29, 9, 30, 0)
                    .unwrap()
                    .into(),
                milliliters: 250,
            };
            let mut hydration = Hydration::default();
            ui.chart.refresh(hwnd, &hydration, Language::Portuguese);
            assert_ne!(
                SendDlgItemMessageW(
                    hwnd,
                    DATE,
                    DTM_SETSYSTEMTIME,
                    GDT_VALID as usize,
                    &system_date(date) as *const _ as isize
                ),
                0
            );
            ui.chart.command(hwnd, DATE);
            ui.chart.command(hwnd, MONTH);
            ui.chart.refresh(hwnd, &hydration, Language::Portuguese);
            assert_eq!(SendDlgItemMessageW(hwnd, BUCKETS, LB_GETCOUNT, 0, 0), 29);
            assert_eq!(text(hwnd, CHART), "Nenhuma confirmação neste período");
            Rc::make_mut(&mut hydration.drinks).push(drink);
            ui.chart.refresh(hwnd, &hydration, Language::Portuguese);
            assert_eq!(picker_date(hwnd), Some(date));
            assert_eq!(
                SendDlgItemMessageW(hwnd, BUCKETS, LB_GETITEMDATA, 28, 0),
                250
            );
            assert!(text(hwnd, PERIOD_TOTAL).ends_with("250 mL"));
            ui.chart.command(hwnd, TODAY);
            ui.chart.refresh(hwnd, &hydration, Language::Portuguese);
            assert_eq!(picker_date(hwnd), Some(Local::now().date_naive()));
            DestroyWindow(hwnd);
        }
    }
}
