//! Click-through decorative chrome around tiled rectangles.
//! DWM still composites each managed HWND as a box; this overlay only draws
//! a shared outline and proximity bridges on top of those rectangles.
use super::desktop::wide;
use cosmitile::{
    core::Rect,
    overlay::{cluster_chrome, ClusterChrome, DEFAULT_METRICS},
};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

const CLASS_NAME: &str = "WindowsCosmicTile.ClusterChrome";
// Warm rim inspired by the reference video; windows underneath stay rectangular.
const RIM_COLOR: u32 = 0x0080B0FF;

pub(super) struct ClusterOverlay {
    hwnd: HWND,
    brush: HBRUSH,
}

unsafe extern "system" fn procedure(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => DefWindowProcW(hwnd, message, w, l),
    }
}

impl ClusterOverlay {
    pub unsafe fn new() -> Self {
        let class = wide(CLASS_NAME);
        let instance = GetModuleHandleW(null());
        let brush = CreateSolidBrush(RIM_COLOR);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hbrBackground: brush,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide("CosmicTile cluster chrome").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if !hwnd.is_null() {
            SetLayeredWindowAttributes(hwnd, 0, 220, LWA_ALPHA);
        }
        Self { hwnd, brush }
    }

    pub unsafe fn show_groups(&self, groups: &[Vec<Rect>], sample: HWND) {
        let dpi = if sample.is_null() {
            96
        } else {
            GetDpiForWindow(sample).max(96)
        };
        let metrics = DEFAULT_METRICS.scaled(dpi);
        let chromes: Vec<_> = groups
            .iter()
            .filter_map(|frames| cluster_chrome(frames, metrics))
            .collect();
        self.show(&chromes);
    }

    unsafe fn show(&self, chromes: &[ClusterChrome]) {
        if self.hwnd.is_null() || chromes.is_empty() {
            self.hide();
            return;
        }
        let Some(bounds) = union_outlines(chromes) else {
            self.hide();
            return;
        };
        if bounds.w < 8 || bounds.h < 8 {
            self.hide();
            return;
        }
        let region = clusters_region(chromes, bounds);
        if region.is_null() {
            self.hide();
            return;
        }
        if SetWindowRgn(self.hwnd, region, 1) == 0 {
            DeleteObject(region);
            self.hide();
            return;
        }
        SetWindowPos(
            self.hwnd,
            HWND_TOPMOST,
            bounds.x,
            bounds.y,
            bounds.w,
            bounds.h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
    }

    pub unsafe fn hide(&self) {
        if !self.hwnd.is_null() {
            ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub unsafe fn destroy(&mut self) {
        if !self.hwnd.is_null() {
            DestroyWindow(self.hwnd);
            UnregisterClassW(wide(CLASS_NAME).as_ptr(), GetModuleHandleW(null()));
            DeleteObject(self.brush);
            self.hwnd = null_mut();
        }
    }
}

fn union_outlines(chromes: &[ClusterChrome]) -> Option<Rect> {
    let first = chromes.first()?.outline;
    let mut x = first.x;
    let mut y = first.y;
    let mut right = first.right();
    let mut bottom = first.bottom();
    for chrome in chromes.iter().skip(1) {
        x = x.min(chrome.outline.x);
        y = y.min(chrome.outline.y);
        right = right.max(chrome.outline.right());
        bottom = bottom.max(chrome.outline.bottom());
    }
    Some(Rect::new(x, y, (right - x).max(0), (bottom - y).max(0)))
}

unsafe fn clusters_region(chromes: &[ClusterChrome], origin: Rect) -> HRGN {
    let combined = CreateRectRgn(0, 0, 0, 0);
    if combined.is_null() {
        return null_mut();
    }
    for chrome in chromes {
        let piece = chrome_region(chrome, origin);
        if piece.is_null() {
            continue;
        }
        CombineRgn(combined, combined, piece, RGN_OR);
        DeleteObject(piece);
    }
    combined
}

unsafe fn chrome_region(chrome: &ClusterChrome, origin: Rect) -> HRGN {
    let local = |frame: Rect| Rect::new(frame.x - origin.x, frame.y - origin.y, frame.w, frame.h);
    let combined = CreateRectRgn(0, 0, 0, 0);
    if combined.is_null() {
        return null_mut();
    }
    let add = |piece: HRGN| {
        if piece.is_null() {
            return;
        }
        CombineRgn(combined, combined, piece, RGN_OR);
        DeleteObject(piece);
    };
    add(hollow_round_rect(local(chrome.outline), chrome.corner, 3));
    for rim in &chrome.rims {
        add(hollow_round_rect(local(*rim), chrome.corner, 3));
    }
    for bridge in &chrome.bridges {
        let bridge = local(*bridge);
        let radius = chrome.corner.min(bridge.w.max(bridge.h));
        add(CreateRoundRectRgn(
            bridge.x,
            bridge.y,
            bridge.right() + 1,
            bridge.bottom() + 1,
            radius,
            radius,
        ));
    }
    combined
}

unsafe fn hollow_round_rect(frame: Rect, corner: i32, thickness: i32) -> HRGN {
    let thickness = thickness.max(1);
    if frame.w <= thickness * 2 || frame.h <= thickness * 2 {
        return CreateRoundRectRgn(
            frame.x,
            frame.y,
            frame.right() + 1,
            frame.bottom() + 1,
            corner,
            corner,
        );
    }
    let outer = CreateRoundRectRgn(
        frame.x,
        frame.y,
        frame.right() + 1,
        frame.bottom() + 1,
        corner,
        corner,
    );
    let inner_corner = (corner - thickness).max(1);
    let inner = CreateRoundRectRgn(
        frame.x + thickness,
        frame.y + thickness,
        frame.right() - thickness + 1,
        frame.bottom() - thickness + 1,
        inner_corner,
        inner_corner,
    );
    if !outer.is_null() && !inner.is_null() {
        CombineRgn(outer, outer, inner, RGN_DIFF);
    }
    if !inner.is_null() {
        DeleteObject(inner);
    }
    outer
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmitile::overlay::OverlayMetrics;

    #[test]
    fn cluster_overlay_is_click_through_and_does_not_activate() {
        unsafe {
            let overlay = ClusterOverlay::new();
            let hwnd = overlay.hwnd;
            assert!(!hwnd.is_null());
            overlay.show_groups(
                &[vec![
                    Rect::new(40, 40, 400, 300),
                    Rect::new(450, 40, 400, 300),
                ]],
                null_mut(),
            );
            assert_ne!(IsWindowVisible(hwnd), 0);
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            let flags = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED;
            assert_eq!(style & flags, flags);
            assert_eq!(
                SendMessageW(hwnd, WM_NCHITTEST, 0, 0),
                HTTRANSPARENT as LRESULT
            );
            overlay.hide();
            assert_eq!(IsWindowVisible(hwnd), 0);
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn overlay_metrics_scale_with_dpi() {
        let scaled = OverlayMetrics {
            rim: 6,
            proximity: 48,
            corner: 14,
        }
        .scaled(192);
        assert_eq!(scaled.rim, 12);
        assert_eq!(scaled.proximity, 96);
        assert_eq!(scaled.corner, 28);
    }
}
