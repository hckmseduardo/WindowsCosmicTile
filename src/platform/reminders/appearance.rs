//! Win32 rendering for the reminder cards. The child buttons and edit keep
//! native focus, keyboard navigation, and localized accessibility names.

use super::*;
use windows_sys::Win32::UI::Controls::{ODS_DISABLED, ODS_FOCUS, ODS_SELECTED};

const PANEL: u32 = 0x131a23;
const TIMER_SURFACE: u32 = 0x13202c;
const CYAN: u32 = 0x78e4ed;
const BLUE: u32 = 0xb0c2ff;
const AMBER: u32 = 0xffc887;
const FINISHED_BANNER: u32 = 0x49301d;
const TEXT: u32 = 0xf3f6fa;
const MUTED: u32 = 0xa7b4c3;
const LINE: u32 = 0x293441;
const INPUT: u32 = 0x0e151e;

struct Colors {
    surface: u32,
    edge: u32,
    accent: u32,
    tint: u32,
    pressed: u32,
}

fn colors(kind: Kind, visual: isize) -> Colors {
    match kind {
        Kind::WaterAlert => Colors {
            surface: 0x1c273d,
            edge: 0x5a6caa,
            accent: BLUE,
            tint: 0x313c59,
            pressed: 0x404e71,
        },
        Kind::Statistics => Colors {
            surface: chart::SURFACE,
            edge: 0x38526d,
            accent: CYAN,
            tint: 0x203651,
            pressed: 0x2c4866,
        },
        Kind::WaterSettings => Colors {
            surface: PANEL,
            edge: LINE,
            accent: BLUE,
            tint: 0x242e4e,
            pressed: 0x344564,
        },
        Kind::Timer if visual == FINISHED => Colors {
            surface: 0x251e1b,
            edge: AMBER,
            accent: AMBER,
            tint: 0x202f3e,
            pressed: 0x32475a,
        },
        Kind::Timer => Colors {
            surface: TIMER_SURFACE,
            edge: 0x3e5a6b,
            accent: CYAN,
            tint: 0x202f3e,
            pressed: 0x32475a,
        },
        Kind::TimerSettings => Colors {
            surface: PANEL,
            edge: LINE,
            accent: CYAN,
            tint: 0x15313a,
            pressed: 0xacf2f7,
        },
    }
}

pub(super) fn color(rgb: u32) -> COLORREF {
    ((rgb >> 16) & 0xff) | (rgb & 0xff00) | ((rgb & 0xff) << 16)
}

fn rect(dpi: i32, x: i32, y: i32, width: i32, height: i32) -> RECT {
    RECT {
        left: scale(x, dpi),
        top: scale(y, dpi),
        right: scale(x + width, dpi),
        bottom: scale(y + height, dpi),
    }
}

fn inset(rect: RECT, amount: i32) -> RECT {
    RECT {
        left: rect.left + amount,
        top: rect.top + amount,
        right: rect.right - amount,
        bottom: rect.bottom - amount,
    }
}

pub(super) unsafe fn fill(dc: HDC, area: &RECT, rgb: u32) {
    SetDCBrushColor(dc, color(rgb));
    FillRect(dc, area, GetStockObject(DC_BRUSH) as HBRUSH);
}

pub(super) unsafe fn rounded(dc: HDC, area: RECT, radius: i32, rgb: u32) {
    let pen = SelectObject(dc, GetStockObject(NULL_PEN));
    let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
    SetDCBrushColor(dc, color(rgb));
    RoundRect(
        dc,
        area.left,
        area.top,
        area.right,
        area.bottom,
        radius * 2,
        radius * 2,
    );
    SelectObject(dc, brush);
    SelectObject(dc, pen);
}

pub(super) unsafe fn bordered(dc: HDC, area: RECT, radius: i32, edge: u32, surface: u32) {
    rounded(dc, area, radius, edge);
    rounded(dc, inset(area, 1), (radius - 1).max(1), surface);
}

unsafe fn font(height: i32, weight: u32) -> HFONT {
    CreateFontW(
        -height,
        0,
        0,
        0,
        weight as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        DEFAULT_PITCH as u32,
        windows_sys::core::w!("Segoe UI"),
    )
}

pub(super) unsafe fn layout(hwnd: HWND, kind: Kind, dpi: i32) {
    let (font_size, title_size) = match kind {
        Kind::Timer => (12, 53),
        Kind::WaterAlert => (12, 14),
        Kind::Statistics => (15, 25),
        _ => (13, 16),
    };
    let regular = font(scale(font_size, dpi), FW_NORMAL);
    let heading = font(scale(title_size, dpi), FW_SEMIBOLD);
    for &(id, [x, y, width, height]) in kind.controls() {
        let control = GetDlgItem(hwnd, id);
        MoveWindow(
            control,
            scale(x, dpi),
            scale(y, dpi),
            scale(width, dpi),
            scale(height, dpi),
            1,
        );
    }
    for id in kind.control_ids() {
        let selected = if matches!(id, CLOCK | STATISTICS | chart::PERIOD_TOTAL)
            || (id == HEADING && kind != Kind::Timer)
        {
            heading
        } else {
            regular
        };
        SendMessageW(GetDlgItem(hwnd, id), WM_SETFONT, selected as usize, 1);
    }
    if kind == Kind::TimerSettings {
        timer_list::resize_columns(GetDlgItem(hwnd, TIMER_LIST), dpi);
    }
    for (slot, replacement) in [(FONT_SLOT, regular), (HEADING_FONT_SLOT, heading)] {
        let old = SetWindowLongPtrW(hwnd, slot, replacement as isize);
        if old != 0 {
            DeleteObject(old as HGDIOBJ);
        }
    }
    if kind == Kind::Statistics {
        chart::layout(hwnd, dpi);
        return;
    }
    let (width, height) = kind.size();
    let corner = scale(if kind.alert() { 20 } else { 26 }, dpi);
    let region = CreateRoundRectRgn(
        0,
        0,
        scale(width, dpi) + 1,
        scale(height, dpi) + 1,
        corner,
        corner,
    );
    if !region.is_null() && SetWindowRgn(hwnd, region, 1) == 0 {
        DeleteObject(region as HGDIOBJ);
    }
    InvalidateRect(hwnd, null(), 0);
}

pub(super) fn track(dpi: i32) -> RECT {
    rect(dpi, 16, 111, 372, 3)
}

pub(super) unsafe fn paint(hwnd: HWND, kind: Kind) {
    let dpi = GetDpiForWindow(hwnd) as i32;
    let visual = GetWindowLongPtrW(hwnd, VISUAL_SLOT);
    let colors = colors(kind, visual);
    let mut paint = PAINTSTRUCT::default();
    let dc = BeginPaint(hwnd, &mut paint);
    if kind == Kind::Statistics {
        let mut area = RECT::default();
        GetClientRect(hwnd, &mut area);
        fill(dc, &area, colors.surface);
        let margin = (area.right / 26).clamp(scale(12, dpi), scale(42, dpi));
        let mut icon = rect(dpi, 0, 22, 42, 42);
        OffsetRect(&mut icon, margin, 0);
        rounded(dc, icon, scale(12, dpi), colors.tint);
        draw_icon(dc, centered_icon(icon, dpi, 25), colors.accent, Icon::Water);
        EndPaint(hwnd, &paint);
        return;
    }
    let (width, height) = kind.size();
    let area = rect(dpi, 0, 0, width, height);
    let radius = scale(if kind.alert() { 10 } else { 13 }, dpi);
    if kind == Kind::Timer && visual == FINISHED {
        let border = scale(3, dpi);
        rounded(dc, area, radius, colors.edge);
        rounded(dc, inset(area, border), radius - border, colors.surface);
    } else {
        bordered(dc, area, radius, colors.edge, colors.surface);
    }

    if kind.settings() {
        rounded(dc, rect(dpi, 16, 23, 38, 38), scale(9, dpi), colors.tint);
        let icon = if kind == Kind::TimerSettings {
            Icon::Timer
        } else {
            Icon::Water
        };
        draw_icon(dc, rect(dpi, 24, 31, 22, 22), colors.accent, icon);
        if kind == Kind::WaterSettings {
            bordered(
                dc,
                rect(dpi, 16, 109, 348, 38),
                scale(8, dpi),
                0x2e3b49,
                INPUT,
            );
        }
    } else if kind == Kind::Timer {
        if visual == FINISHED {
            rounded(
                dc,
                rect(dpi, 10, 118, 384, 36),
                scale(7, dpi),
                FINISHED_BANNER,
            );
        }
        draw_icon(dc, rect(dpi, 10, 11, 15, 15), MUTED, Icon::Grip);
        draw_icon(dc, rect(dpi, 29, 11, 15, 15), colors.accent, Icon::Timer);
        fill(dc, &rect(dpi, 1, 37, width - 2, 1), LINE);
        let mut bar = track(dpi);
        let background = if visual == FINISHED {
            0xbc865a
        } else {
            0x35505f
        };
        rounded(dc, bar, scale(2, dpi), background);
        let fraction = GetWindowLongPtrW(hwnd, PROGRESS_SLOT) as i32;
        bar.right = bar.left + (bar.right - bar.left) * fraction / 1000;
        if bar.right > bar.left {
            rounded(dc, bar, scale(2, dpi), colors.accent);
        }
    } else {
        let stripe = rect(dpi, 0, 0, 3, height);
        fill(dc, &stripe, colors.accent);
        rounded(dc, rect(dpi, 12, 16, 34, 34), scale(8, dpi), colors.tint);
        draw_icon(dc, rect(dpi, 19, 23, 20, 20), colors.accent, Icon::Water);
    }
    EndPaint(hwnd, &paint);
}

pub(super) unsafe fn control_colors(hwnd: HWND, kind: Kind, dc: HDC, id: i32) -> HBRUSH {
    if id == DATE {
        SetTextColor(dc, GetSysColor(COLOR_WINDOWTEXT));
        SetBkColor(dc, GetSysColor(COLOR_WINDOW));
        return GetSysColorBrush(COLOR_WINDOW);
    }
    let visual = GetWindowLongPtrW(hwnd, VISUAL_SLOT);
    let colors = colors(kind, visual);
    let background = match id {
        MINUTES | SERVING | HISTORY | BUCKETS | TIMER_NAME | LINK => INPUT,
        STATUS if visual == FINISHED => FINISHED_BANNER,
        _ => colors.surface,
    };
    let foreground = match id {
        CLOCK => colors.accent,
        HEADING if kind.alert() || visual == FINISHED => colors.accent,
        chart::PERIOD_TOTAL => colors.accent,
        BREAKDOWN => MUTED,
        DETAIL if kind.alert() => 0xd2dce8,
        STATUS if visual == FINISHED || (kind == Kind::WaterSettings && visual == ON) => {
            colors.accent
        }
        LINK_STATUS => AMBER,
        STATUS | DETAIL | MINUTES_LABEL | UNIT | TIMER_NAME_LABEL | LINK_LABEL => MUTED,
        _ => TEXT,
    };
    SetTextColor(dc, color(foreground));
    SetBkColor(dc, color(background));
    SetDCBrushColor(dc, color(background));
    GetStockObject(DC_BRUSH) as HBRUSH
}

pub(super) unsafe fn button(hwnd: HWND, kind: Kind, draw: &DRAWITEMSTRUCT) {
    let dpi = GetDpiForWindow(hwnd) as i32;
    let visual = GetWindowLongPtrW(hwnd, VISUAL_SLOT);
    let colors = colors(kind, visual);
    let area = draw.rcItem;
    let id = draw.CtlID as i32;
    let dc = draw.hDC;
    let pressed = draw.itemState & ODS_SELECTED != 0;
    let disabled = draw.itemState & ODS_DISABLED != 0;
    let background = match id {
        MINUS | PLUS => INPUT,
        TIMER_ACTION | RESET | OPEN_LINK if visual == FINISHED => FINISHED_BANNER,
        _ => colors.surface,
    };
    fill(dc, &area, background);
    let radius = scale(6, dpi);

    match id {
        TOGGLE => {
            let (surface, edge, knob, x) = if visual == OFF {
                (0x293644, 0x485768, MUTED, 4)
            } else {
                (colors.accent, colors.accent, 0x17303e, 19)
            };
            bordered(dc, area, scale(12, dpi), edge, surface);
            rounded(dc, rect(dpi, x, 4, 15, 15), scale(8, dpi), knob);
        }
        CLOSE if kind == Kind::Statistics => {
            let surface = if pressed { colors.pressed } else { colors.tint };
            bordered(dc, area, radius, colors.edge, surface);
            let label = wide(&text(hwnd, id));
            let mut label_area = area;
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, color(TEXT));
            DrawTextW(
                dc,
                label.as_ptr(),
                -1,
                &mut label_area,
                DT_VCENTER | DT_SINGLELINE | DT_CENTER | DT_NOPREFIX,
            );
        }
        CLOSE | MINUS | PLUS => {
            if pressed {
                rounded(dc, area, radius, 0x2b3a48);
            }
            let icon = match id {
                CLOSE => Icon::Close,
                MINUS => Icon::Minus,
                _ => Icon::Plus,
            };
            draw_icon(
                dc,
                centered_icon(area, dpi, 16),
                if disabled { 0x758596 } else { MUTED },
                icon,
            );
        }
        TIMER_ACTION | RESET if kind == Kind::Timer => {
            let surface = if pressed { colors.pressed } else { colors.tint };
            bordered(dc, area, radius, 0x385267, surface);
            let icon = if id == RESET {
                Icon::Reset
            } else {
                action_icon(visual)
            };
            draw_icon(dc, centered_icon(area, dpi, 15), 0xc1d2e1, icon);
        }
        _ => {
            let (foreground, icon) = match id {
                TIMER_ACTION => {
                    let (surface, edge, foreground) = if disabled {
                        (0x1b2733, LINE, MUTED)
                    } else {
                        (if pressed { colors.pressed } else { CYAN }, CYAN, 0x0f2933)
                    };
                    bordered(dc, area, radius, edge, surface);
                    (foreground, Some(action_icon(visual)))
                }
                DISMISS_ALERT | SKIP_WATER | OPEN_LINK => {
                    let surface = if pressed { colors.pressed } else { colors.tint };
                    bordered(dc, area, radius, colors.edge, surface);
                    let icon =
                        (kind == Kind::WaterAlert && id == DISMISS_ALERT).then_some(Icon::Check);
                    (colors.accent, icon)
                }
                PREVIOUS | NEXT | TODAY | NEW_TIMER | SHOW_TIMER | REMOVE_TIMER | CAPTURE_LINK => {
                    let surface = if pressed { colors.pressed } else { colors.tint };
                    bordered(dc, area, radius, colors.edge, surface);
                    (if disabled { MUTED } else { TEXT }, None)
                }
                _ => {
                    if pressed {
                        rounded(dc, area, radius, 0x263646);
                    }
                    (colors.accent, None)
                }
            };
            let label = wide(&text(hwnd, id));
            let font = GetWindowLongPtrW(hwnd, FONT_SLOT) as HFONT;
            let original = SelectObject(dc, font);
            let extra = icon.map_or(0, |_| scale(18, dpi));
            let mut measured = RECT::default();
            let format = DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
            DrawTextW(
                dc,
                label.as_ptr(),
                -1,
                &mut measured,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            let mut text_area = area;
            text_area.left += (area.right - area.left - measured.right + extra) / 2;
            if let Some(icon) = icon {
                let size = scale(13, dpi);
                let top = (area.bottom - size) / 2;
                let left = text_area.left - extra;
                let icon_area = RECT {
                    left,
                    top,
                    right: left + size,
                    bottom: top + size,
                };
                draw_icon(dc, icon_area, foreground, icon);
            }
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, color(foreground));
            DrawTextW(dc, label.as_ptr(), -1, &mut text_area, format);
            SelectObject(dc, original);
        }
    }
    if draw.itemState & ODS_FOCUS != 0 {
        DrawFocusRect(dc, &inset(area, scale(3, dpi)));
    }
}

fn centered_icon(area: RECT, dpi: i32, size: i32) -> RECT {
    let size = scale(size, dpi);
    let x = area.left + (area.right - area.left - size) / 2;
    let y = area.top + (area.bottom - area.top - size) / 2;
    RECT {
        left: x,
        top: y,
        right: x + size,
        bottom: y + size,
    }
}

fn action_icon(visual: isize) -> Icon {
    if visual == RUNNING {
        Icon::Pause
    } else {
        Icon::Play
    }
}

#[derive(Clone, Copy)]
enum Icon {
    Timer,
    Water,
    Grip,
    Close,
    Play,
    Pause,
    Reset,
    Check,
    Minus,
    Plus,
}

unsafe fn draw_icon(dc: HDC, area: RECT, rgb: u32, icon: Icon) {
    let size = area.right - area.left;
    let point = |(x, y): (i32, i32)| POINT {
        x: area.left + (size * x + 12) / 24,
        y: area.top + (size * y + 12) / 24,
    };
    let pen = CreatePen(PS_SOLID, ((size + 8) / 13).max(1), color(rgb));
    if pen.is_null() {
        return;
    }
    let old_pen = SelectObject(dc, pen);
    let old_brush = SelectObject(dc, GetStockObject(NULL_BRUSH));
    let line = |points: &[(i32, i32)]| {
        let points: Vec<_> = points.iter().copied().map(point).collect();
        Polyline(dc, points.as_ptr(), points.len() as i32);
    };
    let curve = |points: &[(i32, i32)]| {
        let points: Vec<_> = points.iter().copied().map(point).collect();
        PolyBezier(dc, points.as_ptr(), points.len() as u32);
    };
    let oval = |left, top, right, bottom| {
        let a = point((left, top));
        let b = point((right, bottom));
        Ellipse(dc, a.x, a.y, b.x, b.y);
    };
    match icon {
        Icon::Timer => {
            oval(4, 5, 21, 22);
            line(&[(9, 2), (15, 2)]);
            line(&[(12, 9), (12, 13), (15, 15)]);
            line(&[(17, 6), (20, 3)]);
        }
        Icon::Water => {
            curve(&[
                (12, 3),
                (10, 6),
                (6, 10),
                (6, 14),
                (6, 22),
                (18, 22),
                (18, 14),
                (18, 10),
                (14, 6),
                (12, 3),
            ]);
            curve(&[(9, 14), (9, 16), (10, 17), (12, 17)]);
        }
        Icon::Grip => {
            for x in [10, 14] {
                for y in [5, 9, 13, 17] {
                    let p = point((x, y));
                    fill(
                        dc,
                        &RECT {
                            left: p.x,
                            top: p.y,
                            right: p.x + 1,
                            bottom: p.y + 1,
                        },
                        rgb,
                    );
                }
            }
        }
        Icon::Close => {
            line(&[(6, 6), (18, 18)]);
            line(&[(18, 6), (6, 18)]);
        }
        Icon::Play => line(&[(8, 5), (19, 12), (8, 19), (8, 5)]),
        Icon::Pause => {
            line(&[(9, 5), (9, 19)]);
            line(&[(15, 5), (15, 19)]);
        }
        Icon::Reset => {
            curve(&[
                (4, 10),
                (5, 5),
                (9, 3),
                (12, 4),
                (23, 4),
                (23, 20),
                (12, 20),
                (9, 20),
                (7, 19),
                (5, 17),
            ]);
            line(&[(4, 5), (4, 10), (9, 10)]);
        }
        Icon::Check => line(&[(5, 12), (10, 17), (20, 7)]),
        Icon::Minus | Icon::Plus => {
            line(&[(5, 12), (19, 12)]);
            if matches!(icon, Icon::Plus) {
                line(&[(12, 5), (12, 19)]);
            }
        }
    }
    SelectObject(dc, old_brush);
    SelectObject(dc, old_pen);
    DeleteObject(pen);
}
