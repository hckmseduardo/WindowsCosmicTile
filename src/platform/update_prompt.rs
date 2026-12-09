//! A modeless offer keeps tiling and reminders running while the user decides.
use super::{wide, with_state};
use cosmitile::i18n::Language;
use std::{cell::Cell, ptr::null};
use windows_sys::Win32::{
    Foundation::*, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*,
};

thread_local! { static WINDOW: Cell<HWND> = const { Cell::new(std::ptr::null_mut()) }; }

struct Offer<'a> {
    language: Language,
    version: &'a str,
    notes: &'a str,
}

pub unsafe fn focus() -> bool {
    WINDOW.with(|window| {
        let hwnd = window.get();
        if hwnd.is_null() {
            return false;
        }
        SetForegroundWindow(hwnd);
        true
    })
}

pub unsafe fn translate(message: &MSG) -> bool {
    WINDOW.with(|window| !window.get().is_null() && IsDialogMessageW(window.get(), message) != 0)
}

pub unsafe fn show(owner: HWND, language: Language, version: &str, notes: &str) -> bool {
    let offer = Offer {
        language,
        version,
        notes,
    };
    // The template uses the offer only during synchronous WM_INITDIALOG.
    let hwnd = CreateDialogParamW(
        GetModuleHandleW(null()),
        400 as *const u16,
        owner,
        Some(procedure),
        &offer as *const Offer as LPARAM,
    );
    if hwnd.is_null() {
        return false;
    }
    WINDOW.with(|window| window.set(hwnd));
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
    true
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    match msg {
        WM_INITDIALOG => {
            let offer = &*(l as *const Offer);
            let lang = offer.language;
            SetWindowTextW(hwnd, wide(lang.text("Update available")).as_ptr());
            SetDlgItemTextW(
                hwnd,
                10,
                wide(&format!("CosmicTile v{}", offer.version)).as_ptr(),
            );
            let notes = cosmitile::updates::note_summary(offer.notes)
                .lines()
                .collect::<Vec<_>>()
                .join("\r\n");
            SetDlgItemTextW(hwnd, 11, wide(&notes).as_ptr());
            for (id, key) in [
                (
                    12,
                    "Skipping this version silences reminders until a newer release.",
                ),
                (IDYES, "Update and restart"),
                (IDNO, "Skip this version"),
                (IDCANCEL, "Remind me later"),
            ] {
                SetDlgItemTextW(hwnd, id, wide(lang.text(key)).as_ptr());
            }
            windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(GetDlgItem(hwnd, IDCANCEL));
            0
        }
        WM_COMMAND | WM_CLOSE => {
            let id = if msg == WM_CLOSE {
                IDCANCEL
            } else {
                (w & 0xffff) as i32
            };
            if !matches!(id, IDYES | IDNO | IDCANCEL) {
                return 0;
            }
            DestroyWindow(hwnd);
            with_state(|manager| {
                if id == IDYES {
                    super::install_update(manager, false);
                } else {
                    if id == IDNO {
                        if let Some(version) = manager.updater.pending_version() {
                            manager.declined_update = version.to_string();
                            manager.save_settings();
                        }
                    }
                    manager.updater.consent(None, false);
                }
            });
            1
        }
        WM_NCDESTROY => {
            WINDOW.with(|window| window.set(std::ptr::null_mut()));
            0
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_offer_labels_all_three_choices_and_defaults_to_later() {
        unsafe {
            assert!(show(
                std::ptr::null_mut(),
                Language::Portuguese,
                "1.2.3",
                "Notas"
            ));
            let hwnd = WINDOW.with(Cell::get);
            for (id, expected) in [
                (IDYES, "Atualizar e reiniciar"),
                (IDNO, "Ignorar esta versão"),
                (IDCANCEL, "Lembrar depois"),
            ] {
                let mut text = [0u16; 64];
                let count = GetDlgItemTextW(hwnd, id, text.as_mut_ptr(), text.len() as i32);
                assert_eq!(String::from_utf16_lossy(&text[..count as usize]), expected);
            }
            assert_eq!(
                SendMessageW(hwnd, DM_GETDEFID, 0, 0) & 0xffff,
                IDCANCEL as isize
            );
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
            assert!(WINDOW.with(Cell::get).is_null());
        }
    }
}
