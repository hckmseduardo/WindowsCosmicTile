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

pub(super) const CONTROLS: &[(i32, [i32; 4])] = &[
    (HEADING, [66, 30, 344, 25]),
    (CLOSE, [435, 23, 28, 28]),
    (DAY, [16, 72, 146, 28]),
    (WEEK, [167, 72, 146, 28]),
    (MONTH, [318, 72, 146, 28]),
    (PREVIOUS, [16, 109, 88, 27]),
    (DATE, [110, 109, 150, 27]),
    (NEXT, [266, 109, 96, 27]),
    (TODAY, [368, 109, 96, 27]),
    (PERIOD_TOTAL, [16, 150, 448, 22]),
    (CHART, [16, 175, 448, 128]),
    (BUCKETS, [16, 314, 448, 86]),
];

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
    let list = GetDlgItem(hwnd, BUCKETS);
    let count = SendMessageW(list, LB_GETCOUNT, 0, 0).clamp(0, 31) as usize;
    appearance::fill(dc, &area, 0x0e151e);
    if count == 0 {
        return;
    }
    let values: Vec<_> = (0..count)
        .map(|i| SendMessageW(list, LB_GETITEMDATA, i, 0).max(0) as u64)
        .collect();
    let max = *values.iter().max().unwrap();
    let old = SelectObject(dc, GetWindowLongPtrW(hwnd, FONT_SLOT) as HFONT);
    SetTextColor(dc, appearance::color(0xb7c7d7));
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
    let height = area.bottom - scale(36, dpi);
    let bottom = area.bottom - scale(23, dpi);
    let mut measure = RECT::default();
    DrawTextW(
        dc,
        wide(&format!("{max} mL")).as_ptr(),
        -1,
        &mut measure,
        DT_CALCRECT | DT_SINGLELINE,
    );
    let left = measure.right + scale(12, dpi);
    let width = area.right - left - scale(10, dpi);
    for ml in [0, max.div_ceil(2), max] {
        let y = bottom - (ml as f64 / max.max(1) as f64 * f64::from(height)).round() as i32;
        appearance::fill(
            dc,
            &RECT {
                left,
                top: y,
                right: left + width,
                bottom: y + 1,
            },
            0x344554,
        );
        caption(
            &format!("{ml} mL"),
            RECT {
                left: 0,
                right: left - scale(4, dpi),
                top: y - scale(10, dpi),
                bottom: y + scale(10, dpi),
            },
            DT_RIGHT,
        );
        if max == 0 {
            break;
        }
    }
    let step = match count {
        7 => 1,
        24 => 4,
        _ => 5,
    };
    for (i, ml) in values.iter().enumerate() {
        let x = left + width * i as i32 / count as i32;
        let next = left + width * (i + 1) as i32 / count as i32;
        if *ml > 0 {
            let h = (*ml as f64 / max as f64 * f64::from(height)).round() as i32;
            appearance::fill(
                dc,
                &RECT {
                    left: x + scale(1, dpi),
                    right: next - scale(1, dpi),
                    top: bottom - h.max(1),
                    bottom,
                },
                0x97b7ff,
            );
        }
        if i % step == 0 {
            let length = SendMessageW(list, LB_GETTEXTLEN, i, 0);
            if length <= 0 {
                continue;
            }
            let mut row = vec![0u16; length as usize + 1];
            SendMessageW(list, LB_GETTEXT, i, row.as_mut_ptr() as isize);
            let row = String::from_utf16_lossy(&row[..length as usize]);
            let label = row.split_whitespace().next().unwrap_or("");
            let middle = ((x + next) / 2).min(area.right - scale(20, dpi));
            caption(
                label,
                RECT {
                    left: middle - scale(23, dpi),
                    right: middle + scale(23, dpi),
                    top: bottom + 1,
                    bottom: area.bottom,
                },
                DT_CENTER,
            );
        }
    }
    if max == 0 {
        caption(&text(hwnd, CHART), area, DT_CENTER);
    }
    SelectObject(dc, old);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reminders::Drink;
    use chrono::TimeZone;
    use std::rc::Rc;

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
