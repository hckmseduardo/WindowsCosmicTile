//! A click-through preview on the display whose layout just changed.
use super::desktop::wide;
use cosmitile::{
    core::{Layout, Rect},
    i18n::Language,
    pages::PageLayout,
};
use std::{
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            HiDpi::*,
            WindowsAndMessaging::*,
        },
    },
};

const DURATION: Duration = Duration::from_secs(3);
const CLASS: *const u16 = w!("WindowsCosmicTile.LayoutPreview");

struct Preview {
    icons: Vec<Option<Layout>>,
    selected: usize,
    caption: Vec<u16>,
    expires: Instant,
}

pub(super) struct LayoutOverlay(HWND);

impl LayoutOverlay {
    pub unsafe fn new(owner: HWND) -> Self {
        let instance = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW {
            hInstance: instance,
            lpfnWndProc: Some(procedure),
            lpszClassName: CLASS,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            CLASS,
            null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            owner,
            null_mut(),
            instance,
            null(),
        );
        if !hwnd.is_null() {
            SetLayeredWindowAttributes(hwnd, 0, 250, LWA_ALPHA);
        }
        Self(hwnd)
    }

    pub unsafe fn preset(&self, work: Rect, choice: PageLayout, language: Language) {
        let name = language.text(choice.label());
        let caption = if choice == PageLayout::Automatic {
            name.to_owned()
        } else {
            let count = match choice.capacity() {
                2 => "2 windows",
                3 => "3 windows",
                _ => "4 windows",
            };
            format!("{} · {name}", language.text(count))
        };
        let icons = [choice.adjacent(false), choice, choice.adjacent(true)]
            .into_iter()
            .map(PageLayout::preview)
            .collect();
        self.show(work, icons, 1, &caption);
    }

    pub unsafe fn rotation(&self, work: Rect, before: Layout, after: Layout, language: Language) {
        self.show(
            work,
            vec![Some(before), Some(after)],
            1,
            language.text("Rotate split"),
        );
    }

    unsafe fn show(&self, work: Rect, icons: Vec<Option<Layout>>, selected: usize, caption: &str) {
        let hwnd = self.0;
        if hwnd.is_null() {
            return;
        }
        let cx = work.x + work.w / 2;
        let monitor = MonitorFromPoint(
            POINT {
                x: cx,
                y: work.y + work.h / 2,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let (mut dpi, mut dy) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy);
        let px = |dip: i32| (dip * dpi.max(96) as i32 + 48) / 96;
        let width = px(432).min(work.w);
        let height = px(112).min(work.h);
        let preview = Box::new(Preview {
            icons,
            selected,
            caption: wide(caption),
            expires: Instant::now() + DURATION,
        });
        SetWindowTextW(hwnd, preview.caption.as_ptr());
        replace_preview(hwnd, Box::into_raw(preview));
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            cx - width / 2,
            (work.bottom() - px(32) - height).max(work.y),
            width,
            height,
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
        let corner = px(16);
        let region = CreateRoundRectRgn(0, 0, width + 1, height + 1, corner, corner);
        if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
        InvalidateRect(hwnd, null(), 0);
        if SetTimer(hwnd, 1, DURATION.as_millis() as u32, None) == 0 {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}

// GWLP_USERDATA owns the snapshot until the next change or window destruction.
// The hidden controller owns the popup and Windows destroys them together.
unsafe fn replace_preview(hwnd: HWND, new: *mut Preview) {
    let old = SetWindowLongPtrW(hwnd, GWLP_USERDATA, new as isize) as *mut Preview;
    if !old.is_null() {
        drop(Box::from_raw(old));
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            if let Some(model) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Preview).as_ref()
            {
                draw(hwnd, dc, model);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_TIMER if wp == 1 => {
            let model = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Preview;
            // A previous WM_TIMER can already be queued when the user cycles again.
            if let Some(remaining) = model
                .as_ref()
                .and_then(|p| p.expires.checked_duration_since(Instant::now()))
            {
                if SetTimer(hwnd, 1, remaining.as_millis().max(1) as u32, None) != 0 {
                    return 0;
                }
            }
            KillTimer(hwnd, 1);
            ShowWindow(hwnd, SW_HIDE);
            replace_preview(hwnd, null_mut());
            0
        }
        WM_NCDESTROY => {
            replace_preview(hwnd, null_mut());
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe fn draw(hwnd: HWND, dc: HDC, preview: &Preview) {
    let mut bounds = RECT::default();
    GetClientRect(hwnd, &mut bounds);
    let px = |dip: i32| (dip * bounds.bottom + 56) / 112;
    let mut contrast = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    SystemParametersInfoW(
        SPI_GETHIGHCONTRAST,
        contrast.cbSize,
        (&raw mut contrast).cast(),
        0,
    );
    let color = |rgb: [u8; 3], system| {
        if contrast.dwFlags & HCF_HIGHCONTRASTON != 0 {
            GetSysColor(system)
        } else {
            u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 0])
        }
    };
    let brush = GetStockObject(DC_BRUSH);
    SetDCBrushColor(dc, color([23, 32, 44], COLOR_MENU));
    FillRect(dc, &bounds, brush);
    let font = CreateFontW(
        -px(16),
        0,
        0,
        0,
        FW_SEMIBOLD as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET.into(),
        OUT_DEFAULT_PRECIS.into(),
        CLIP_DEFAULT_PRECIS.into(),
        CLEARTYPE_QUALITY.into(),
        DEFAULT_PITCH.into(),
        w!("Segoe UI"),
    );
    let old_font = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    let count = preview.icons.len() as i32;
    let step = px(94).min(bounds.right / count);
    let start = (bounds.right - count * step) / 2;
    for (index, icon) in preview.icons.iter().enumerate() {
        let center = start + step * index as i32 + step / 2;
        let mut area = RECT {
            left: center - step / 2 + px(4),
            top: px(9),
            right: center + step / 2 - px(4),
            bottom: px(72),
        };
        let selected = index == preview.selected;
        let ink = if selected {
            color([133, 236, 240], COLOR_HIGHLIGHTTEXT)
        } else {
            color([152, 170, 188], COLOR_MENUTEXT)
        };
        if selected {
            SetDCBrushColor(dc, color([37, 68, 80], COLOR_HIGHLIGHT));
            FillRect(dc, &area, brush);
            SetDCBrushColor(dc, ink);
            FrameRect(dc, &area, brush);
        }
        let icon_width = if selected { step * 3 / 4 } else { step * 3 / 5 };
        let height = icon_width * 3 / 5;
        if let Some(tree) = icon {
            let region = Rect::new(
                center - icon_width / 2,
                px(40) - height / 2,
                icon_width,
                height,
            );
            SetDCBrushColor(dc, ink);
            for frame in tree.frames(region, px(3).max(1)).values() {
                FillRect(
                    dc,
                    &RECT {
                        left: frame.x,
                        top: frame.y,
                        right: frame.right(),
                        bottom: frame.bottom(),
                    },
                    brush,
                );
            }
        } else {
            SetTextColor(dc, ink);
            DrawTextW(
                dc,
                w!("Auto"),
                -1,
                &mut area,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }
    SetTextColor(dc, color([238, 245, 249], COLOR_MENUTEXT));
    let mut label = RECT {
        left: px(8),
        top: px(73),
        right: bounds.right - px(8),
        bottom: bounds.bottom - px(4),
    };
    DrawTextW(
        dc,
        preview.caption.as_ptr(),
        -1,
        &mut label,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
    );
    SelectObject(dc, old_font);
    DeleteObject(font);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_replaces_the_preview_without_activating_and_ignores_old_timeouts() {
        unsafe {
            let overlay = LayoutOverlay::new(null_mut());
            let work = Rect::new(40, 40, 900, 620);
            overlay.preset(work, PageLayout::TwoColumns, Language::Portuguese);
            overlay.preset(work, PageLayout::TwoRows, Language::Portuguese);
            let hwnd = overlay.0;
            assert_ne!(IsWindowVisible(hwnd), 0);
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let flags = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW;
            assert_eq!(style & flags, flags);
            assert_eq!(
                SendMessageW(hwnd, WM_NCHITTEST, 0, 0),
                HTTRANSPARENT as LRESULT
            );
            SendMessageW(hwnd, WM_TIMER, 1, 0);
            assert_ne!(IsWindowVisible(hwnd), 0);
            let snapshot = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Preview;
            assert!(!snapshot.is_null());
            assert_eq!(
                (*snapshot).icons,
                [
                    PageLayout::TwoColumns.preview(),
                    PageLayout::TwoRows.preview(),
                    PageLayout::WideLeft.preview()
                ]
            );
            assert_eq!((*snapshot).caption, wide("2 janelas · Linhas iguais"));
            (*snapshot).expires = Instant::now();
            SendMessageW(hwnd, WM_TIMER, 1, 0);
            assert_eq!(IsWindowVisible(hwnd), 0);
            assert_eq!(GetWindowLongPtrW(hwnd, GWLP_USERDATA), 0);
            DestroyWindow(hwnd);
        }
    }
}
