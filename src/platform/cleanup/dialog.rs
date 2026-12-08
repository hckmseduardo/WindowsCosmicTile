//! A modeless Win32 dialog. Dialog units and DS_SETFONT let Windows size the
//! controls for the user's display, font and keyboard settings.
use super::{files::LABELS, *};
use windows_sys::Win32::{Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW};
pub const CATEGORY: i32 = 300;
pub const BAR: i32 = 310;
pub const SIZE: i32 = 320;
pub const FOLDERS: i32 = 330;
pub const ADD: i32 = 331;
pub const PROTECT: i32 = 332;
pub const FORGET: i32 = 333;
pub const WEEKLY: i32 = 334;
pub const ANALYZE: i32 = 335;
pub const CLEAN: i32 = 336;
pub const TOTAL: i32 = 337;
pub const STATUS: i32 = 338;

const BUTTON: u16 = 0x80;
const STATIC: u16 = 0x82;
const LISTBOX: u16 = 0x83;
const OWNER_DRAW: u32 = 0x0d; // SS_OWNERDRAW
struct Template {
    words: Vec<u16>,
    count: u16,
}
impl Template {
    fn item(&mut self, id: i32, class: u16, style: u32, rect: [u16; 4], title: &str) {
        if self.words.len() % 2 != 0 {
            self.words.push(0);
        }
        let style = style | WS_VISIBLE | WS_CHILD;
        self.words
            .extend([style as u16, (style >> 16) as u16, 0, 0]);
        self.words.extend(rect);
        self.words.extend([id as u16, 0xffff, class]);
        self.words.extend(title.encode_utf16().chain([0, 0]));
        self.count += 1;
    }
}
pub unsafe fn create(owner: HWND, lang: Language) -> HWND {
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | (DS_SETFONT | DS_CENTER) as u32;
    let mut t = Template {
        words: vec![
            style as u16,
            (style >> 16) as u16,
            WS_EX_TOOLWINDOW as u16,
            0,
            0,
            0,
            0,
            350,
            307,
            0,
            0,
        ],
        count: 0,
    };
    t.words
        .extend(lang.text("Developer cleanup").encode_utf16().chain([0, 9]));
    t.words.extend("Segoe UI".encode_utf16().chain([0]));
    t.item(TOTAL, STATIC, 0, [12, 9, 326, 14], "");
    for (i, key) in LABELS.iter().enumerate() {
        let row = 30 + 17 * i as u16;
        t.item(
            CATEGORY + i as i32,
            BUTTON,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            [12, row, 152, 14],
            lang.text(key),
        );
        t.item(
            BAR + i as i32,
            STATIC,
            OWNER_DRAW,
            [168, row + 5, 111, 4],
            "",
        );
        t.item(SIZE + i as i32, STATIC, 2, [282, row + 1, 55, 13], ""); // SS_RIGHT
    }
    t.item(-1, STATIC, 0, [12, 139, 326, 12], lang.text("Folder rules"));
    t.item(
        FOLDERS,
        LISTBOX,
        WS_TABSTOP
            | WS_BORDER
            | WS_VSCROLL
            | WS_HSCROLL
            | (LBS_NOTIFY | LBS_NOINTEGRALHEIGHT) as u32,
        [12, 153, 325, 43],
        "",
    );
    let button = WS_TABSTOP | BS_PUSHBUTTON as u32;
    t.item(
        ADD,
        BUTTON,
        button,
        [12, 200, 106, 16],
        lang.text("Add cleanup folder…"),
    );
    t.item(
        PROTECT,
        BUTTON,
        button,
        [122, 200, 106, 16],
        lang.text("Protect a folder…"),
    );
    t.item(
        FORGET,
        BUTTON,
        button,
        [232, 200, 105, 16],
        lang.text("Remove rule"),
    );
    t.item(
        WEEKLY,
        BUTTON,
        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
        [12, 226, 326, 15],
        lang.text("Clean selected built-in categories weekly while CosmicTile is running"),
    );
    t.item(STATUS, STATIC, 0, [12, 248, 326, 28], "");
    t.item(
        ANALYZE,
        BUTTON,
        button,
        [158, 280, 86, 18],
        lang.text("Analyze"),
    );
    t.item(
        CLEAN,
        BUTTON,
        button,
        [250, 280, 87, 18],
        lang.text("Clean selected"),
    );
    t.words[4] = t.count;
    if t.words.len() % 2 != 0 {
        t.words.push(0);
    }
    // DLGTEMPLATE and each DLGITEMTEMPLATE must start on a DWORD boundary.
    let aligned: Vec<u32> = t
        .words
        .chunks_exact(2)
        .map(|w| u32::from(w[0]) | (u32::from(w[1]) << 16))
        .collect();
    CreateDialogIndirectParamW(
        GetModuleHandleW(std::ptr::null()),
        aligned.as_ptr().cast(),
        owner,
        Some(procedure),
        0,
    )
}
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => 1,
        WM_COMMAND => {
            let id = (w & 0xffff) as i32;
            if id == IDCANCEL {
                ShowWindow(hwnd, SW_HIDE);
            } else if w >> 16 == BN_CLICKED as usize
                || (id == FOLDERS && w >> 16 == LBN_SELCHANGE as usize)
            {
                PostMessageW(hwnd, WM_APP + 1, id as usize, 0);
            }
            1
        }
        m if m == WM_APP + 1 => {
            UI.with(|s| {
                if let Ok(mut ui) = s.try_borrow_mut() {
                    ui.command(w as i32);
                }
            });
            1
        }
        WM_CLOSE => {
            ShowWindow(hwnd, SW_HIDE);
            1
        }
        WM_DRAWITEM if (BAR..BAR + LABELS.len() as i32).contains(&(w as i32)) => {
            let draw = &*(l as *const DRAWITEMSTRUCT);
            let mut rect = draw.rcItem;
            FillRect(draw.hDC, &rect, GetSysColorBrush(COLOR_3DSHADOW));
            let proportion = GetWindowLongPtrW(draw.hwndItem, GWLP_USERDATA) as i32;
            rect.right = rect.left + (rect.right - rect.left) * proportion / 1000;
            FillRect(draw.hDC, &rect, GetSysColorBrush(COLOR_HIGHLIGHT));
            1
        }
        _ => 0,
    }
}
