use crate::reminders::web_url;
use std::{
    collections::VecDeque,
    path::Path,
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};
use windows::core::Interface;
use windows::Win32::{
    Foundation::HWND as AutomationHwnd,
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    },
    UI::Accessibility::{
        CUIAutomation, IUIAutomation, IUIAutomation2, IUIAutomationElement,
        IUIAutomationValuePattern, UIA_DocumentControlTypeId as DOCUMENT,
        UIA_EditControlTypeId as EDIT, UIA_ValuePatternId,
    },
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND},
    System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW,
        PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::WindowsAndMessaging::{GetClassNameW, GetWindowThreadProcessId},
};

#[derive(Clone, Copy)]
pub(super) struct BrowserTarget {
    hwnd: isize,
    pid: u32,
}

impl BrowserTarget {
    pub(super) unsafe fn from_foreground(hwnd: HWND) -> Option<Self> {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let mut name = [0; 64];
        let len = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
        if matches!(
            String::from_utf16_lossy(&name[..len]).as_str(),
            "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "NotifyIconOverflowWindow"
                | "TopLevelWindowForOverflowXamlIsland"
                | "Progman"
                | "WorkerW"
        ) {
            return None;
        }
        Some(Self {
            hwnd: hwnd as isize,
            pid,
        })
    }

    pub(super) fn capture(self) -> Receiver<Option<String>> {
        let (send, receive) = mpsc::channel();
        let _ = std::thread::Builder::new().spawn(move || {
            let _ = send.send(unsafe { self.page() });
        });
        receive
    }

    unsafe fn page(self) -> Option<String> {
        let mut pid = 0;
        GetWindowThreadProcessId(self.hwnd as HWND, &mut pid);
        if pid != self.pid || !browser_process(pid) {
            return None;
        }
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().ok()?;
        let result = automation_page(AutomationHwnd(self.hwnd as _));
        CoUninitialize();
        result
    }
}

unsafe fn browser_process(pid: u32) -> bool {
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if process.is_null() {
        return false;
    }
    let mut path = [0u16; 4096];
    let mut length = path.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length);
    CloseHandle(process);
    if ok == 0 {
        return false;
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    let file = Path::new(&path).file_name().and_then(|file| file.to_str());
    matches!(
        file.map(str::to_ascii_lowercase).as_deref(),
        Some(
            "chrome.exe"
                | "msedge.exe"
                | "firefox.exe"
                | "brave.exe"
                | "vivaldi.exe"
                | "chromium.exe"
        )
    )
}

unsafe fn automation_page(hwnd: AutomationHwnd) -> Option<String> {
    let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
    if let Ok(options) = ui.cast::<IUIAutomation2>() {
        let _ = options.SetConnectionTimeout(400);
        let _ = options.SetTransactionTimeout(300);
    }
    let root = ui.ElementFromHandle(hwnd).ok()?;
    let walker = ui.ControlViewWalker().ok()?;
    let mut queue = VecDeque::from([root]);
    let timeout = Instant::now() + Duration::from_millis(900);
    let mut address = None;
    for _ in 0..180 {
        if Instant::now() >= timeout {
            break;
        }
        let Some(element) = queue.pop_front() else {
            break;
        };
        if element
            .CurrentIsOffscreen()
            .is_ok_and(|value| value.as_bool())
        {
            continue;
        }
        match element.CurrentControlType().ok() {
            Some(DOCUMENT) => {
                // Do not descend into a page or its embedded frames.
                if let Some(url) = element_url(&element) {
                    return Some(url);
                }
                continue;
            }
            Some(EDIT) => {
                let id = element
                    .CurrentAutomationId()
                    .unwrap_or_default()
                    .to_string();
                let name = element.CurrentName().unwrap_or_default().to_string();
                if matches!(id.as_str(), "addressEditBox" | "urlbar-input")
                    || matches!(
                        name.as_str(),
                        "Address and search bar"
                            | "Barre d’adresse et de recherche"
                            | "Barra de endereço e pesquisa"
                    )
                {
                    address = element_url(&element);
                }
            }
            _ => {}
        }
        let mut child = walker.GetFirstChildElement(&element).ok();
        while let Some(element) = child {
            if queue.len() >= 180 || Instant::now() >= timeout {
                break;
            }
            child = walker.GetNextSiblingElement(&element).ok();
            queue.push_back(element);
        }
    }
    address
}

unsafe fn element_url(element: &IUIAutomationElement) -> Option<String> {
    let value: IUIAutomationValuePattern = element.GetCurrentPatternAs(UIA_ValuePatternId).ok()?;
    web_url(&value.CurrentValue().ok()?.to_string())
}
