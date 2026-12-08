mod dialog;
mod files;
use super::desktop::wide;
use cosmitile::i18n::Language;
use dialog::*;
use files::{Preferences, Report, Scan, CUSTOM, LABELS};
use std::{
    cell::RefCell,
    ffi::OsString,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::null_mut,
    sync::mpsc::{self, Receiver, TryRecvError},
};
use windows_sys::Win32::{
    Foundation::*,
    System::Com::*,
    UI::{Controls::*, Input::KeyboardAndMouse::EnableWindow, Shell::*, WindowsAndMessaging::*},
};
pub const OPEN: i32 = 202;
thread_local! { static UI: RefCell<Cleanup> = RefCell::new(Cleanup::new()); }
enum ResultData {
    Scanned(Scan),
    Cleaned(Report, Option<Scan>),
}
struct Cleanup {
    hwnd: HWND,
    lang: Language,
    prefs: Preferences,
    config_ok: bool,
    plan: Option<Scan>,
    task: Option<Receiver<ResultData>>,
    status: &'static str,
}
fn bytes(lang: Language, n: u64) -> String {
    let mut v = n as f64;
    for unit in ["B", "KiB", "MiB", "GiB", "TiB"] {
        if v < 1024.0 || unit == "TiB" {
            return if unit == "B" {
                format!("{n} B")
            } else {
                let value = format!("{v:.1} {unit}");
                if lang == Language::English {
                    value
                } else {
                    value.replace('.', ",")
                }
            };
        }
        v /= 1024.0;
    }
    unreachable!()
}
pub unsafe fn open(owner: HWND, lang: Language) {
    UI.with(|s| {
        let Ok(mut ui) = s.try_borrow_mut() else {
            return;
        };
        if ui.hwnd.is_null() || ui.lang != lang {
            if !ui.hwnd.is_null() {
                DestroyWindow(ui.hwnd);
            }
            ui.lang = lang;
            ui.hwnd = dialog::create(owner, lang);
        }
        if ui.hwnd.is_null() {
            return;
        }
        let reopening = IsWindowVisible(ui.hwnd) == 0;
        ui.rules();
        ui.render();
        ShowWindow(ui.hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(ui.hwnd);
        if (reopening || ui.plan.is_none()) && ui.task.is_none() && ui.config_ok {
            ui.analyze();
        }
    });
}
pub unsafe fn language_changed(owner: HWND, lang: Language) {
    let visible = UI.with(|s| {
        s.try_borrow()
            .is_ok_and(|ui| !ui.hwnd.is_null() && IsWindowVisible(ui.hwnd) != 0)
    });
    if visible {
        open(owner, lang);
    }
}
pub unsafe fn translate(message: &mut MSG) -> bool {
    let hwnd = UI.with(|s| s.try_borrow().ok().map_or(null_mut(), |ui| ui.hwnd));
    !hwnd.is_null()
        && (message.hwnd == hwnd || IsChild(hwnd, message.hwnd) != 0)
        && IsDialogMessageW(hwnd, message) != 0
}
pub unsafe fn tick() {
    UI.with(|s| {
        if let Ok(mut ui) = s.try_borrow_mut() {
            ui.poll();
        }
    });
}
impl Cleanup {
    fn new() -> Self {
        let config = Preferences::load();
        Self {
            hwnd: null_mut(),
            lang: Language::English,
            config_ok: config.is_ok(),
            prefs: config.unwrap_or_default(),
            plan: None,
            task: None,
            status: "",
        }
    }
    unsafe fn label(&self, id: i32, s: &str) {
        SetDlgItemTextW(self.hwnd, id, wide(s).as_ptr());
    }
    unsafe fn enable(&self, id: i32, enabled: bool) {
        EnableWindow(GetDlgItem(self.hwnd, id), enabled.into());
    }
    unsafe fn rules(&self) {
        let list = GetDlgItem(self.hwnd, FOLDERS);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        let mut extent = 0;
        for (key, paths) in [
            ("Clean", &self.prefs.folders),
            ("Protect", &self.prefs.excluded),
        ] {
            for path in paths {
                let line = wide(&format!("{}  ·  {}", self.lang.text(key), path.display()));
                SendMessageW(list, LB_ADDSTRING, 0, line.as_ptr() as isize);
                extent = extent.max(line.len());
            }
        }
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(list).max(96);
        SendMessageW(
            list,
            LB_SETHORIZONTALEXTENT,
            extent * 10 * dpi as usize / 96,
            0,
        );
    }
    unsafe fn render(&self) {
        if self.hwnd.is_null() {
            return;
        }
        let editable = self.task.is_none() && self.config_ok;
        let (total, count) = self
            .plan
            .as_ref()
            .map(|p| p.selected(&self.prefs.selected))
            .unwrap_or_default();
        self.label(
            TOTAL,
            &format!(
                "{}   ·   {}   ·   {} {}",
                self.lang.text("Selected space"),
                bytes(self.lang, total),
                count,
                self.lang.text(if count == 1 { "file" } else { "files" })
            ),
        );
        for i in 0..LABELS.len() {
            let id = CATEGORY + i as i32;
            CheckDlgButton(self.hwnd, id, u32::from(self.prefs.selected[i]));
            self.enable(id, editable);
            let bar = GetDlgItem(self.hwnd, BAR + i as i32);
            let mut share = 0;
            let value = if let Some(p) = &self.plan {
                let max = *p.bytes.iter().max().unwrap();
                if p.bytes[i] > 0 {
                    share = ((p.bytes[i] as u128 * 1000 / max as u128) as isize).max(10);
                }
                bytes(self.lang, p.bytes[i])
            } else {
                "—".into()
            };
            SetWindowLongPtrW(bar, GWLP_USERDATA, share);
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(bar, std::ptr::null(), 0);
            self.label(SIZE + i as i32, &value);
        }
        CheckDlgButton(self.hwnd, WEEKLY, u32::from(self.prefs.weekly));
        for id in [ADD, PROTECT, WEEKLY, ANALYZE] {
            self.enable(id, editable);
        }
        self.enable(FORGET, editable && self.rule_index().is_some());
        self.enable(CLEAN, editable && count > 0);
        let msg = if !self.config_ok {
            self.lang
                .text("Could not read cleanup settings. Cleanup is disabled.")
                .to_owned()
        } else if !self.status.is_empty() {
            self.lang.text(self.status).into()
        } else if let Some(r) = &self.prefs.last_result {
            format!(
                "{} {}  ·  {} {}  ·  {} {}",
                self.lang.text("Last cleanup freed"),
                bytes(self.lang, r.freed),
                r.removed,
                self.lang.text(if r.removed == 1 {
                    "file removed"
                } else {
                    "files removed"
                }),
                r.skipped,
                self.lang.text(if r.skipped == 1 {
                    "item skipped"
                } else {
                    "items skipped"
                })
            )
        } else {
            self.lang
                .text("Review the categories and folder rules before cleaning.")
                .into()
        };
        let scan_skips = self.plan.as_ref().map_or(0, |p| p.skipped);
        let msg = if scan_skips > 0 {
            format!(
                "{msg}\r\n{} {scan_skips}",
                self.lang.text("Unavailable during scan:")
            )
        } else {
            msg
        };
        self.label(STATUS, &msg);
    }
    fn launch(&mut self, status: &'static str, f: impl FnOnce() -> ResultData + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new()
            .name("CosmicTile cleanup".into())
            .spawn(move || {
                let _ = tx.send(f());
            }) {
            Ok(_) => {
                self.task = Some(rx);
                self.status = status;
            }
            Err(_) => self.status = "Cleanup job could not finish. Analyze again.",
        }
    }
    unsafe fn analyze(&mut self) {
        let prefs = self.prefs.clone();
        self.plan = None;
        self.launch("Analyzing…", move || {
            ResultData::Scanned(files::scan(&prefs, false))
        });
        self.render();
    }
    unsafe fn poll(&mut self) {
        if let Some(task) = &self.task {
            match task.try_recv() {
                Ok(result) => {
                    self.task = None;
                    self.status = "";
                    match result {
                        ResultData::Scanned(plan) => self.plan = Some(plan),
                        ResultData::Cleaned(report, plan) => {
                            self.plan = plan;
                            self.prefs.last_result = Some(report);
                            if self.prefs.save().is_err() {
                                self.warn("Could not save cleanup settings.");
                            }
                        }
                    }
                    if self.plan.is_none()
                        && !self.hwnd.is_null()
                        && IsWindowVisible(self.hwnd) != 0
                    {
                        self.analyze();
                    } else {
                        self.render();
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.task = None;
                    self.status = "Cleanup job could not finish. Analyze again.";
                    self.render();
                }
                Err(TryRecvError::Empty) => (),
            }
        } else if self.config_ok && (self.hwnd.is_null() || IsWindowVisible(self.hwnd) == 0) {
            let now = cosmitile::updates::now();
            if self.prefs.due(now) {
                self.prefs.last_run = now;
                if self.prefs.save().is_err() {
                    self.config_ok = false;
                    self.render();
                    return;
                }
                self.plan = None;
                let prefs = self.prefs.clone();
                self.launch("Cleaning…", move || {
                    ResultData::Cleaned(files::clean(files::scan(&prefs, true), &prefs), None)
                });
            }
        }
    }
    unsafe fn warn(&self, key: &'static str) {
        MessageBoxW(
            self.hwnd,
            wide(self.lang.text(key)).as_ptr(),
            wide(self.lang.text("Developer cleanup")).as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
    unsafe fn confirm(&self, text: &str) -> bool {
        MessageBoxW(
            self.hwnd,
            wide(text).as_ptr(),
            wide(self.lang.text("Developer cleanup")).as_ptr(),
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2,
        ) == IDYES
    }
    unsafe fn rule_index(&self) -> Option<usize> {
        let index = SendDlgItemMessageW(self.hwnd, FOLDERS, LB_GETCURSEL, 0, 0);
        usize::try_from(index).ok()
    }
    unsafe fn command(&mut self, id: i32) {
        if self.task.is_some() || !self.config_ok {
            return;
        }
        if id == ANALYZE {
            self.analyze();
            return;
        }
        if id == CLEAN {
            let Some(plan) = &self.plan else { return };
            let (size, n) = plan.selected(&self.prefs.selected);
            let mut text = format!(
                "{}\n\n{} · {n} {}",
                self.lang.text("Permanently delete the selected files?"),
                bytes(self.lang, size),
                self.lang.text(if n == 1 { "file" } else { "files" })
            );
            if self.prefs.selected[CUSTOM] && plan.counts[CUSTOM] > 0 {
                for p in &self.prefs.folders {
                    text.push_str(&format!("\n{}", p.display()));
                }
            }
            if n == 0 || !self.confirm(&text) {
                return;
            }
            let prefs = self.prefs.clone();
            let plan = self.plan.take().unwrap();
            self.launch("Cleaning…", move || {
                let report = files::clean(plan, &prefs);
                ResultData::Cleaned(report, Some(files::scan(&prefs, false)))
            });
            self.render();
            return;
        }
        let mut next = self.prefs.clone();
        match id {
            WEEKLY => {
                let on = IsDlgButtonChecked(self.hwnd, id) == BST_CHECKED;
                let prompt = self.lang.text("Every seven days, permanently remove eligible files in the checked built-in categories. Custom folders are manual only. Enable weekly cleanup?");
                next.weekly = on && self.confirm(prompt);
                next.last_run = cosmitile::updates::now();
            }
            ADD | PROTECT => {
                let Some(raw) = pick_folder(
                    self.hwnd,
                    self.lang.text(if id == ADD {
                        "Choose a folder whose contents can be deleted"
                    } else {
                        "Choose a folder to protect"
                    }),
                ) else {
                    return;
                };
                let Ok(path) = files::folder_path(&raw) else {
                    self.warn("Choose a local folder without a junction or symbolic link.");
                    return;
                };
                if id == ADD && !files::custom_allowed(&path) {
                    self.warn("Choose a dedicated folder for disposable files, outside system and project roots.");
                    return;
                }
                let list = if id == ADD {
                    &mut next.folders
                } else {
                    &mut next.excluded
                };
                if list.contains(&path) {
                    return;
                }
                list.push(path);
            }
            FORGET => {
                let Some(i) = self.rule_index() else { return };
                if i < next.folders.len() {
                    next.folders.remove(i);
                } else if let Some(n) = i
                    .checked_sub(next.folders.len())
                    .filter(|n| *n < next.excluded.len())
                {
                    next.excluded.remove(n);
                }
            }
            FOLDERS => {
                self.render();
                return;
            }
            id if (CATEGORY..CATEGORY + LABELS.len() as i32).contains(&id) => {
                next.selected[(id - CATEGORY) as usize] =
                    IsDlgButtonChecked(self.hwnd, id) == BST_CHECKED;
            }
            _ => return,
        }
        if next.save().is_err() {
            self.warn("Could not save cleanup settings.");
            self.render();
            return;
        }
        self.prefs = next;
        if matches!(id, ADD | PROTECT | FORGET) {
            self.rules();
            self.analyze();
        } else {
            self.render();
        }
    }
}
unsafe fn pick_folder(owner: HWND, title: &str) -> Option<PathBuf> {
    let init = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
    let title = wide(title);
    let browse = BROWSEINFOW {
        hwndOwner: owner,
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX | BIF_NONEWFOLDERBUTTON,
        ..Default::default()
    };
    let item = SHBrowseForFolderW(&browse);
    let mut path = vec![0u16; 32768];
    let result = if !item.is_null()
        && SHGetPathFromIDListEx(item, path.as_mut_ptr(), path.len() as u32, 0) != 0
    {
        path.iter()
            .position(|&v| v == 0)
            .map(|end| PathBuf::from(OsString::from_wide(&path[..end])))
    } else {
        None
    };
    CoTaskMemFree(item.cast());
    if init >= 0 {
        CoUninitialize();
    }
    result
}
