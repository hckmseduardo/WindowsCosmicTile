use super::*;
use windows_sys::Win32::UI::Controls::*;

const URL_COLUMN: i32 = 2;
const COLUMNS: [(&str, i32); 3] = [("Timer name", 138), ("Time left", 108), ("URL", 208)];

pub(super) struct Row {
    pub id: u64,
    cells: [String; COLUMNS.len()],
}

pub(super) unsafe fn init_control() {
    InitCommonControlsEx(&INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_LISTVIEW_CLASSES,
    });
}

pub(super) unsafe fn init_columns(list: HWND) {
    let styles = (LVS_EX_FULLROWSELECT | LVS_EX_LABELTIP | LVS_EX_DOUBLEBUFFER) as usize;
    SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, styles, styles as isize);
    for index in 0..COLUMNS.len() {
        let column = LVCOLUMNW {
            mask: LVCF_SUBITEM,
            iSubItem: index as i32,
            ..Default::default()
        };
        SendMessageW(list, LVM_INSERTCOLUMNW, index, &column as *const _ as isize);
    }
}

pub(super) unsafe fn resize_columns(list: HWND, dpi: i32) {
    for (index, &(_, width)) in COLUMNS.iter().enumerate() {
        SendMessageW(list, LVM_SETCOLUMNWIDTH, index, scale(width, dpi) as isize);
    }
}

pub(super) unsafe fn localize(list: HWND, language: Language) {
    for (index, &(title, _)) in COLUMNS.iter().enumerate() {
        let mut title = wide(language.text(title));
        let column = LVCOLUMNW {
            mask: LVCF_TEXT,
            pszText: title.as_mut_ptr(),
            ..Default::default()
        };
        SendMessageW(list, LVM_SETCOLUMNW, index, &column as *const _ as isize);
    }
}

unsafe fn selected_row(list: HWND) -> i32 {
    SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) as i32
}

unsafe fn timer_id(list: HWND, row: i32) -> Option<u64> {
    let mut item = LVITEMW {
        mask: LVIF_PARAM,
        iItem: row,
        ..Default::default()
    };
    (row >= 0 && SendMessageW(list, LVM_GETITEMW, 0, &mut item as *mut _ as isize) != 0)
        .then_some(item.lParam as u64)
}

pub(super) unsafe fn selected_id(list: HWND) -> Option<u64> {
    timer_id(list, selected_row(list))
}

pub(super) unsafe fn select(list: HWND, index: usize) {
    let state = LVITEMW {
        state: LVIS_SELECTED | LVIS_FOCUSED,
        stateMask: LVIS_SELECTED | LVIS_FOCUSED,
        ..Default::default()
    };
    SendMessageW(list, LVM_SETITEMSTATE, index, &state as *const _ as isize);
    SendMessageW(list, LVM_ENSUREVISIBLE, index, 0);
}

pub(super) unsafe fn refresh(
    list: HWND,
    rows: &mut Vec<Row>,
    timers: &[ReminderTimer],
    language: Language,
    now: SystemTime,
) {
    let structure_changed = rows
        .iter()
        .map(|row| row.id)
        .ne(timers.iter().map(|timer| timer.id));
    let previous_selection = structure_changed.then(|| {
        let row = selected_row(list);
        let id = timer_id(list, row);
        SendMessageW(list, LVM_DELETEALLITEMS, 0, 0);
        rows.clear();
        (row, id)
    });

    for (index, timer) in timers.iter().enumerate() {
        let cells = [
            timer_title(timer, language),
            clock_text(timer.remaining(now)),
            web_url(&timer.link).unwrap_or_default(),
        ];
        if structure_changed {
            let item = LVITEMW {
                mask: LVIF_PARAM,
                iItem: index as i32,
                lParam: timer.id as isize,
                ..Default::default()
            };
            SendMessageW(list, LVM_INSERTITEMW, 0, &item as *const _ as isize);
        }
        for (column, value) in cells.iter().enumerate() {
            if structure_changed || rows[index].cells[column] != *value {
                let mut text = wide(value);
                let item = LVITEMW {
                    iSubItem: column as i32,
                    pszText: text.as_mut_ptr(),
                    ..Default::default()
                };
                SendMessageW(list, LVM_SETITEMTEXTW, index, &item as *const _ as isize);
            }
        }
        if structure_changed {
            rows.push(Row {
                id: timer.id,
                cells,
            });
        } else {
            rows[index].cells = cells;
        }
    }
    if let Some((previous_row, selected)) = previous_selection.filter(|_| !rows.is_empty()) {
        let index = rows
            .iter()
            .position(|row| Some(row.id) == selected)
            .unwrap_or_else(|| (previous_row.max(0) as usize).min(rows.len() - 1));
        select(list, index);
    }
}

unsafe fn activate(hwnd: HWND, id: Option<u64>) {
    if let Some(id) = id {
        PostMessageW(
            GetWindow(hwnd, GW_OWNER),
            super::super::REMINDER_COMMAND,
            OPEN_LIST_LINK as usize,
            id as isize,
        );
    }
}

pub(super) unsafe fn activate_selected(hwnd: HWND, list: HWND) {
    activate(hwnd, selected_id(list));
}

pub(super) unsafe fn notify(hwnd: HWND, data: LPARAM) -> LRESULT {
    let notification = &*(data as *const NMHDR);
    if notification.idFrom != TIMER_LIST as usize {
        return 0;
    }
    let list = notification.hwndFrom;
    match notification.code {
        NM_CLICK => {
            let click = &*(data as *const NMITEMACTIVATE);
            let mut hit = LVHITTESTINFO {
                pt: click.ptAction,
                ..Default::default()
            };
            let row = SendMessageW(list, LVM_SUBITEMHITTEST, 0, &mut hit as *mut _ as isize) as i32;
            if hit.iSubItem == URL_COLUMN {
                activate(hwnd, timer_id(list, row));
            }
            0
        }
        NM_CUSTOMDRAW => {
            let draw = &mut *(data as *mut NMLVCUSTOMDRAW);
            let stage = draw.nmcd.dwDrawStage;
            if stage == CDDS_PREPAINT {
                return CDRF_NOTIFYITEMDRAW as isize;
            }
            if stage == CDDS_ITEMPREPAINT {
                return CDRF_NOTIFYSUBITEMDRAW as isize;
            }
            if stage == (CDDS_ITEMPREPAINT | CDDS_SUBITEM)
                && draw.iSubItem == URL_COLUMN
                && draw.nmcd.uItemState & CDIS_SELECTED == 0
            {
                draw.clrText = GetSysColor(COLOR_HOTLIGHT);
            }
            CDRF_DODEFAULT as isize
        }
        _ => 0,
    }
}
