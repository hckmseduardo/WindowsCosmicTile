use super::{desktop::*, hotkeys, indicator::Indicator};
use cosmitile::{
    core::{neighbor, neighbor_from, Axis, MonitorState, Rect, Size, Transfers},
    i18n::Language,
    pages::{PageLayout, Pages},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Write},
    path::PathBuf,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{GetAsyncKeyState, IsWindowEnabled},
        WindowsAndMessaging::*,
    },
};

unsafe fn foreground_owner(hwnd: HWND) -> Option<isize> {
    let owner = GetAncestor(hwnd, GA_ROOTOWNER);
    (!owner.is_null()).then_some(owner as isize)
}

unsafe fn visible_foreground(hwnd: HWND) -> bool {
    !hwnd.is_null() && hwnd != GetShellWindow() && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0
}

const POSITION_TIMEOUT: Duration = Duration::from_secs(2);
const POSITION_SETTLE_TIME: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, PartialEq, Eq)]
enum PositionKind {
    Tile,
    Transfer,
}
struct PendingPosition {
    frame: Rect,
    deadline: Instant,
    pid: u32,
    kind: PositionKind,
    // None while waiting for a maximized window to restore.
    check_after: Option<Instant>,
    before_correction: Option<Rect>,
}
struct TilePosition {
    frame: Rect,
    pid: u32,
    repaired_from: Option<Rect>,
    refused: Option<Rect>,
}
impl TilePosition {
    fn repair_if_drifted(&mut self, window: &Window) -> bool {
        if window.pid != self.pid {
            return false;
        }
        if self.frame.matches_placement(window.frame) {
            self.refused = None;
            return false;
        }
        if [self.repaired_from, self.refused]
            .into_iter()
            .flatten()
            .any(|frame| frame.matches_placement(window.frame))
        {
            self.refused = Some(window.frame);
            return false;
        }
        self.repaired_from = Some(window.frame);
        true
    }
}
struct WindowMinimum {
    pid: u32,
    dpi: u32,
    monitor: String,
    size: Size,
}
#[derive(Clone, Copy)]
enum PageWindow {
    Minimizing(Instant),
    Minimized,
    AwaitingActivation(Instant),
    Returning(Instant),
}

// Some apps activate one of their other windows while restoring it. Return
// focus to the requested window once, after its page finishes showing.
struct PageFocus {
    hwnd: HWND,
    pid: u32,
    display: String,
    restoring: Vec<isize>,
    displaced: HWND,
    attempted_while_returning: Option<bool>,
    deadline: Instant,
}

pub struct Manager {
    pub keep_awake: super::keep_awake::KeepAwake,
    pub reminders: super::reminders::ReminderUi,
    saved_reminders: crate::reminders::Reminders,
    pub hwnd: HWND,
    pub brand_icon: HICON,
    pub monitors: Vec<Monitor>,
    pub policy: MonitorState,
    pub layouts: BTreeMap<String, Pages>,
    page_preferences: BTreeMap<String, PageLayout>,
    // Only windows minimized by CosmicTile may be brought back automatically.
    page_windows: BTreeMap<isize, PageWindow>,
    page_focus: Option<PageFocus>,
    pub windows: BTreeMap<isize, Window>,
    pub originals: BTreeMap<isize, Original>,
    pub floating: BTreeSet<isize>,
    pub pending_transfers: Transfers,
    pending_positions: BTreeMap<isize, PendingPosition>,
    tile_positions: BTreeMap<isize, TilePosition>,
    minimum_sizes: BTreeMap<isize, WindowMinimum>,
    pub previous_focus: Option<isize>,
    pub command_target: Option<isize>,
    pub hint: Indicator,
    layout_overlay: super::layout_overlay::LayoutOverlay,
    pub hint_enabled: bool,
    pub resize: bool,
    pub gap: i32,
    pub language: Language,
    pub conflicts: usize,
    transfer_failures: usize,
    pub updater: cosmitile::updates::Updater,
    pub auto_updates: bool,
    pub auto_install_updates: bool,
    pub last_update_check: u64,
    pub declined_update: String,
}
impl Manager {
    pub unsafe fn new(hwnd: HWND) -> Self {
        let instance =
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        let brand_icon = LoadImageW(
            instance,
            APP_ICON_RESOURCE,
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_SHARED,
        ) as HICON;
        let mut result = Self {
            keep_awake: super::keep_awake::KeepAwake::default(),
            reminders: super::reminders::ReminderUi::new(hwnd),
            saved_reminders: crate::reminders::Reminders::default(),
            hwnd,
            brand_icon,
            monitors: monitors(),
            policy: MonitorState::default(),
            layouts: BTreeMap::new(),
            page_preferences: BTreeMap::new(),
            page_windows: BTreeMap::new(),
            page_focus: None,
            windows: BTreeMap::new(),
            originals: BTreeMap::new(),
            floating: BTreeSet::new(),
            pending_transfers: Transfers::default(),
            pending_positions: BTreeMap::new(),
            tile_positions: BTreeMap::new(),
            minimum_sizes: BTreeMap::new(),
            previous_focus: None,
            command_target: None,
            hint: Indicator::new(),
            layout_overlay: super::layout_overlay::LayoutOverlay::new(hwnd),
            hint_enabled: true,
            resize: false,
            gap: 10,
            language: Language::English,
            conflicts: 0,
            transfer_failures: 0,
            updater: cosmitile::updates::Updater::default(),
            auto_updates: true,
            auto_install_updates: false,
            last_update_check: 0,
            declined_update: String::new(),
        };
        result.load_settings();
        result.conflicts = hotkeys::register(hwnd);
        result
    }
    fn settings_path() -> Option<PathBuf> {
        std::env::var_os("APPDATA").map(|root| {
            PathBuf::from(root)
                .join("WindowsCosmicTile")
                .join("settings.conf")
        })
    }
    fn load_settings(&mut self) {
        let mut keep_awake = false;
        let content = Self::settings_path()
            .and_then(|path| fs::read_to_string(path).ok())
            .unwrap_or_default();
        for line in content.lines() {
            if let Some((key, value)) = line.split_once('=') {
                match key {
                    "keep_awake" => keep_awake = value == "true",
                    "auto_updates" => self.auto_updates = value != "false",
                    "auto_install_updates" => self.auto_install_updates = value == "true",
                    "last_update_check" => self.last_update_check = value.parse().unwrap_or(0),
                    "declined_update" => self.declined_update = value.to_string(),
                    "reminder_state_v1" => {
                        self.saved_reminders = serde_json::from_str(value).unwrap_or_default();
                        self.reminders.state = self.saved_reminders.clone();
                    }
                    "timer_enabled" => self.reminders.legacy_timer_enabled = value == "true",
                    "water_enabled" => self.reminders.water_enabled = value == "true",
                    "timer_minutes" => {
                        self.reminders.legacy_timer_minutes =
                            super::reminders::ReminderUi::minutes(value, 5)
                    }
                    "water_minutes" => {
                        self.reminders.water_minutes =
                            super::reminders::ReminderUi::minutes(value, 30)
                    }
                    "language" => self.language = Language::from_code(value),
                    "page_layouts" => {
                        self.page_preferences = serde_json::from_str(value).unwrap_or_default()
                    }
                    "gap" => self.gap = value.parse::<i32>().unwrap_or(10).clamp(0, 40),
                    "hint" => self.hint_enabled = value != "false",
                    "color" => {
                        if let Ok(color) = value.parse::<u32>() {
                            unsafe {
                                self.hint.set_color(color);
                            }
                        }
                    }
                    _ => (),
                }
            }
        }
        self.auto_install_updates &= self.auto_updates;
        self.keep_awake = super::keep_awake::KeepAwake::from_preference(keep_awake);
    }
    pub fn save_changed_reminders(&mut self) {
        if self.reminders.state != self.saved_reminders {
            self.save_settings();
        }
    }
    pub fn save_settings(&mut self) {
        if self.write_settings().is_ok() {
            self.saved_reminders = self.reminders.state.clone();
        }
    }
    fn write_settings(&self) -> io::Result<()> {
        let path = Self::settings_path().ok_or(io::ErrorKind::NotFound)?;
        let parent = path.parent().ok_or(io::ErrorKind::NotFound)?;
        fs::create_dir_all(parent)?;
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        let session = serde_json::to_string(&self.reminders.state)?;
        let page_layouts = serde_json::to_string(&self.page_preferences)?;
        let settings = format!(
            "language={}\ngap={}\nhint={}\ncolor={}\nkeep_awake={}\nauto_updates={}\nauto_install_updates={}\nlast_update_check={}\ndeclined_update={}\nwater_enabled={}\nwater_minutes={}\nreminder_state_v1={session}\npage_layouts={page_layouts}\n",
            self.language.code(), self.gap, self.hint_enabled, self.hint.color, self.keep_awake.preferred(),
            self.auto_updates, self.auto_install_updates, self.last_update_check, self.declined_update,
            self.reminders.water_enabled, self.reminders.water_minutes
        );
        file.write_all(settings.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
    pub unsafe fn focused_id(&self) -> Option<isize> {
        self.command_target.or_else(|| {
            let hwnd = GetForegroundWindow();
            if hwnd.is_null() {
                None
            } else {
                Some(hwnd as isize)
            }
        })
    }
    pub unsafe fn tray_target(&self, foreground: HWND) -> Option<isize> {
        // The notification area can take foreground before its callback arrives.
        let mut class = [0u16; 128];
        let len = GetClassNameW(foreground, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        if foreground.is_null()
            || foreground == self.hwnd
            || foreground == GetShellWindow()
            || matches!(
                String::from_utf16_lossy(&class[..len]).as_str(),
                "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "NotifyIconOverflowWindow"
                    | "TopLevelWindowForOverflowXamlIsland"
            )
        {
            return self.previous_focus.filter(|id| {
                self.windows.get(id).is_some_and(|window| {
                    pid(*id as HWND) == window.pid && IsIconic(*id as HWND) == 0
                })
            });
        }
        Some(foreground as isize)
    }
    pub unsafe fn focused_monitor(&self) -> Option<String> {
        if let Some(rect) = self.focused_id().and_then(|id| visible_frame(id as HWND)) {
            return monitor_for(&self.monitors, rect);
        }
        let mut point: POINT = std::mem::zeroed();
        GetCursorPos(&mut point);
        self.monitors
            .iter()
            .find(|monitor| {
                point.x >= monitor.work.x
                    && point.x < monitor.work.right()
                    && point.y >= monitor.work.y
                    && point.y < monitor.work.bottom()
            })
            .map(|m| m.id.clone())
            .or_else(|| self.monitors.first().map(|m| m.id.clone()))
    }
    pub unsafe fn toggle_monitor(&mut self, key: String) {
        if !self.monitors.iter().any(|monitor| monitor.id == key) {
            return;
        }
        let previous = self.policy.enabled(&key);
        self.policy.toggle(key.clone());
        if previous {
            self.release_monitor(&key);
        }
        self.set_resize(false);
        self.reconcile();
        self.refresh_hint();
    }
    pub unsafe fn toggle_all(&mut self) {
        let connected: Vec<_> = self.monitors.iter().map(|m| m.id.clone()).collect();
        if connected.iter().all(|key| self.policy.enabled(key)) {
            self.restore_all();
        } else {
            self.policy.toggle_all(&connected);
            self.reconcile();
        }
    }
    pub unsafe fn release_monitor(&mut self, key: &str) {
        if self
            .page_focus
            .as_ref()
            .is_some_and(|request| request.display == key)
        {
            self.page_focus = None;
        }
        self.minimum_sizes
            .retain(|_, minimum| minimum.monitor != key);
        let ids: Vec<_> = self
            .originals
            .iter()
            .filter(|(_, original)| original.monitor == key)
            .map(|(id, _)| *id)
            .collect();
        if let Some(tree) = self.layouts.remove(key) {
            for (id, _) in tree.members() {
                self.pending_positions.remove(&id);
                self.tile_positions.remove(&id);
            }
        }
        for id in ids {
            self.pending_positions.remove(&id);
            if let Some(original) = self.originals.remove(&id) {
                let parked = self.page_windows.remove(&id).is_some();
                let hwnd = id as HWND;
                let same_display = monitor_id(hwnd)
                    .as_deref()
                    .map_or_else(|| IsIconic(hwnd) != 0, |current| current == key);
                if same_display && self.monitors.iter().any(|monitor| monitor.id == key) {
                    restore(id, &original, &self.monitors, parked);
                } else if parked && pid(id as HWND) == original.pid {
                    // Windows may already have moved the window off an unplugged display.
                    ShowWindowAsync(id as HWND, SW_SHOWNOACTIVATE);
                }
            }
            self.floating.remove(&id);
        }
    }
    pub unsafe fn restore_all(&mut self) {
        self.set_resize(false);
        self.pending_positions.clear();
        self.tile_positions.clear();
        self.minimum_sizes.clear();
        self.pending_transfers = Transfers::default();
        let owners: BTreeSet<_> = self
            .originals
            .values()
            .map(|original| original.monitor.clone())
            .collect();
        for key in owners {
            self.release_monitor(&key);
        }
        self.layouts.clear();
        self.policy.active.clear();
        self.hint.hide();
    }
    pub unsafe fn reconcile(&mut self) {
        if GetAsyncKeyState(1) < 0 {
            self.page_focus = None;
            return;
        }
        let mut reflow = self.retry_positions();
        let old_monitors = self.monitors.clone();
        self.monitors = monitors();
        self.policy.retain_connected(
            &self
                .monitors
                .iter()
                .map(|m| m.id.clone())
                .collect::<Vec<_>>(),
        );
        let previous = self.layouts.clone();
        // A tray command can have a saved target. Page activation follows the
        // real foreground, including the owner of a focused modal dialog.
        let foreground = GetForegroundWindow();
        let focused_owner = foreground_owner(foreground);
        let current_focus = (!foreground.is_null()).then_some(foreground as isize);
        let mut discovered = windows();
        // Keep the foreground app (including the owner of a modal) on the initial page.
        if let Some(index) = discovered.iter().position(|w| Some(w.id) == focused_owner) {
            discovered[..=index].rotate_right(1);
        }
        self.windows = discovered.iter().map(|w| (w.id, w.clone())).collect();
        self.originals
            .retain(|id, original| pid(*id as HWND) == original.pid);
        self.floating.retain(|id| self.originals.contains_key(id));
        self.page_windows
            .retain(|id, _| self.originals.contains_key(id));

        let now = Instant::now();
        self.pending_transfers.expire(now);
        self.reconcile_page_members(now);
        let minimum_count = self.minimum_sizes.len();
        self.minimum_sizes.retain(|id, minimum| {
            self.originals
                .get(id)
                .is_some_and(|original| original.pid == minimum.pid)
                && GetDpiForWindow(*id as HWND) == minimum.dpi
                && (self.page_windows.contains_key(id)
                    || self.windows.get(id).is_some_and(|w| {
                        monitor_for(&self.monitors, w.frame).as_deref() == Some(&minimum.monitor)
                    }))
        });
        reflow |= self.minimum_sizes.len() != minimum_count;
        for window in discovered {
            if self.floating.contains(&window.id) {
                continue;
            }
            let Some(key) = monitor_for(&self.monitors, window.frame) else {
                continue;
            };
            if self.pending_transfers.defer(window.id, &key, now) {
                continue;
            }
            if !self.policy.enabled(&key) {
                if self
                    .originals
                    .get(&window.id)
                    .is_some_and(|original| original.monitor != key)
                {
                    self.originals.remove(&window.id);
                }
                continue;
            }
            if self
                .layouts
                .get(&key)
                .is_some_and(|pages| pages.contains(window.id))
            {
                continue;
            }
            let Some(monitor) = self.monitors.iter().find(|m| m.id == key) else {
                continue;
            };
            if self
                .originals
                .get(&window.id)
                .map(|original| &original.monitor)
                != Some(&key)
            {
                let Some(original) = snapshot(&window, key.clone()) else {
                    continue;
                };
                self.originals.insert(window.id, original);
            }
            let minimums = self.monitor_minimums(&key);
            let layout = self.page_layout(&key);
            let pages = self
                .layouts
                .entry(key.clone())
                .or_insert_with(|| Pages::new(layout));
            let preferred = current_focus
                .filter(|id| pages.current().is_some_and(|tree| tree.contains(*id)))
                .or(self.previous_focus);
            pages.insert(window.id, preferred, monitor.work, self.gap, &minimums);
        }
        self.follow_foreground(foreground, focused_owner);
        if !visible_foreground(foreground) && self.page_focus.is_none() {
            // Closing the only window on a page can leave the shell in front.
            // Focus a tile on the replacement page if Windows picked no window.
            if let Some((key, id, closed_last_tile)) = self.previous_focus.and_then(|old| {
                previous.iter().find_map(|(key, pages)| {
                    let old_page = pages.current()?;
                    let replacement = self.layouts.get(key)?;
                    if !old_page.contains(old) || replacement.contains(old) {
                        return None;
                    }
                    let closed_last_tile =
                        old_page.ids().len() == 1 && IsWindowVisible(old as HWND) == 0;
                    Some((
                        key.clone(),
                        *replacement.current()?.ids().first()?,
                        closed_last_tile,
                    ))
                })
            }) {
                self.remember_page_focus(key, id, foreground);
                let hwnd = id as HWND;
                // Windows can deny a separate foreground request once its desktop
                // has focus. Activate one parked tile as part of restoring it.
                if closed_last_tile
                    && self.page_windows.contains_key(&id)
                    && IsIconic(hwnd) != 0
                    && !visible_foreground(GetForegroundWindow())
                    && ShowWindowAsync(hwnd, SW_RESTORE) != 0
                {
                    self.page_windows.insert(id, PageWindow::Returning(now));
                }
            }
        }
        reflow |= self.sync_page_windows();
        if reflow || previous != self.layouts || old_monitors != self.monitors {
            self.apply();
        } else {
            self.repair_tile_positions();
        }
        if focused_owner.is_some_and(|id| self.windows.contains_key(&id)) {
            self.previous_focus = focused_owner;
        }
        self.refresh_hint();
    }
    unsafe fn reconcile_page_members(&mut self, now: Instant) {
        let keys: Vec<_> = self.layouts.keys().cloned().collect();
        for key in keys {
            if !self.policy.enabled(&key) {
                self.release_monitor(&key);
                continue;
            }
            let Some(pages) = self.layouts.get_mut(&key) else {
                continue;
            };
            let members: Vec<_> = pages.members().collect();
            for (id, _) in members {
                let hwnd = id as HWND;
                let iconic = IsIconic(hwnd) != 0;
                let parked = self.page_windows.get_mut(&id);
                // Minimized HWNDs can have no current monitor. Keep their saved
                // membership until they can be measured at a normal position.
                let changing = matches!(parked.as_deref(), Some(PageWindow::Returning(sent)) if now - *sent < POSITION_TIMEOUT);
                let keep_minimized = (iconic || changing)
                    && parked.is_some()
                    && IsWindowVisible(hwnd) != 0
                    && !is_cloaked(hwnd)
                    && monitor_id(hwnd)
                        .as_deref()
                        .is_none_or(|current| current == key);
                if let Some(state) = parked {
                    if matches!(state, PageWindow::Minimizing(_)) && iconic {
                        *state = PageWindow::Minimized;
                    }
                }
                let on_display = self.windows.get(&id).is_some_and(|window| {
                    monitor_for(&self.monitors, window.frame).as_deref() == Some(&key)
                });
                if !(on_display || keep_minimized)
                    || self.floating.contains(&id)
                    || !self.originals.contains_key(&id)
                {
                    pages.remove(id);
                    if self.page_windows.remove(&id).is_some() && self.originals.contains_key(&id) {
                        // Release a minimized window transferred to another display/virtual desktop.
                        if IsWindowVisible(hwnd) != 0 {
                            ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE);
                        }
                    }
                }
            }
        }
    }

    unsafe fn follow_foreground(&mut self, foreground: HWND, owner: Option<isize>) {
        if let Some(request) = &mut self.page_focus {
            if Instant::now() >= request.deadline || pid(request.hwnd) != request.pid {
                self.page_focus = None;
            } else if foreground == request.hwnd {
                request.displaced = std::ptr::null_mut();
                return;
            } else if foreground == request.displaced
                || !visible_foreground(foreground)
                || owner.is_some_and(|id| {
                    request.restoring.contains(&id) && self.page_windows.contains_key(&id)
                })
            {
                return;
            } else {
                self.page_focus = None;
            }
        }
        // Select after both pruning and insertion. This also handles a brand
        // new foreground window and a focused tile transferred across displays.
        let Some(id) =
            owner.filter(|id| IsIconic(*id as HWND) == 0 || self.page_windows.contains_key(id))
        else {
            return;
        };
        if let Some((key, pages)) = self
            .layouts
            .iter_mut()
            .find(|(_, pages)| pages.contains(id))
        {
            if !pages.current().is_some_and(|tree| tree.contains(id)) {
                let key = key.clone();
                pages.select_window(id);
                self.remember_page_focus(key, foreground as isize, foreground);
            }
        }
    }

    /// Show the current page without focusing its other windows. Win32 queues
    /// cross-thread show requests, so retain ownership until each one settles.
    unsafe fn sync_page_windows(&mut self) -> bool {
        let now = Instant::now();
        let mut returned = false;
        for pages in self.layouts.values() {
            for (id, visible) in pages.members() {
                let hwnd = id as HWND;
                if self
                    .originals
                    .get(&id)
                    .is_none_or(|original| original.pid != pid(hwnd))
                {
                    continue;
                }
                let iconic = IsIconic(hwnd) != 0;
                let state = self.page_windows.get(&id).copied();
                if !visible {
                    continue;
                }
                match state {
                    None => (),
                    Some(
                        PageWindow::Minimized
                        | PageWindow::AwaitingActivation(_)
                        | PageWindow::Returning(_),
                    ) if !iconic => {
                        // Restore may finish after EnumWindows. Wait until the
                        // tile can also be positioned before dropping ownership.
                        if self.windows.contains_key(&id) {
                            self.page_windows.remove(&id);
                            returned = true;
                        }
                    }
                    Some(PageWindow::Returning(sent)) if now - sent < POSITION_TIMEOUT => (),
                    Some(_) if ShowWindowAsync(hwnd, SW_SHOWNOACTIVATE) != 0 => {
                        self.page_windows.insert(id, PageWindow::Returning(now));
                    }
                    Some(_) => (),
                }
            }
        }
        self.finish_page_focus();
        for pages in self.layouts.values() {
            for (id, visible) in pages.members() {
                // Read the live foreground again: another app can activate
                // while we enumerate windows or while an incoming page shows.
                let hwnd = id as HWND;
                if visible
                    || foreground_owner(GetForegroundWindow()) == Some(id)
                    || self
                        .originals
                        .get(&id)
                        .is_none_or(|original| original.pid != pid(hwnd))
                {
                    continue;
                }
                let iconic = IsIconic(hwnd) != 0;
                match self.page_windows.get(&id).copied() {
                    Some(PageWindow::Minimized) if !iconic => {
                        // The shell may restore an Alt+Tab target before activating it.
                        self.page_windows
                            .insert(id, PageWindow::AwaitingActivation(now));
                    }
                    Some(PageWindow::AwaitingActivation(since))
                        if now - since < POSITION_SETTLE_TIME => {}
                    Some(PageWindow::Minimized) => (),
                    Some(PageWindow::Minimizing(sent)) if now - sent < POSITION_TIMEOUT => (),
                    None if iconic => (), // Already minimized by the user.
                    _ => {
                        if ShowWindowAsync(hwnd, SW_SHOWMINNOACTIVE) != 0 {
                            self.page_windows.insert(id, PageWindow::Minimizing(now));
                        }
                    }
                }
            }
        }
        returned
    }

    unsafe fn remember_page_focus(&mut self, display: String, id: isize, displaced: HWND) {
        let hwnd = id as HWND;
        let restoring = self
            .layouts
            .get(&display)
            .and_then(Pages::current)
            .into_iter()
            .flat_map(|tree| tree.ids())
            .filter(|id| self.page_windows.contains_key(id))
            .collect();
        self.page_focus = Some(PageFocus {
            hwnd,
            pid: pid(hwnd),
            display,
            restoring,
            displaced,
            attempted_while_returning: None,
            deadline: Instant::now() + POSITION_TIMEOUT,
        });
    }

    unsafe fn finish_page_focus(&mut self) {
        let Some(request) = &mut self.page_focus else {
            return;
        };
        let owner = foreground_owner(request.hwnd);
        let Some(tree) = self.layouts.get(&request.display).and_then(Pages::current) else {
            self.page_focus = None;
            return;
        };
        if !owner.is_some_and(|id| tree.contains(id)) || pid(request.hwnd) != request.pid {
            self.page_focus = None;
            return;
        }
        let foreground = GetForegroundWindow();
        let returning = tree
            .ids()
            .iter()
            .any(|id| self.page_windows.contains_key(id));
        if foreground == request.hwnd {
            request.displaced = std::ptr::null_mut();
            if !returning {
                self.page_focus = None;
            }
        } else if visible_foreground(request.hwnd)
            && request.attempted_while_returning != Some(returning)
            && (foreground == request.displaced
                || !visible_foreground(foreground)
                || foreground_owner(foreground).is_some_and(|id| request.restoring.contains(&id)))
        {
            focus(request.hwnd as isize);
            request.attempted_while_returning = Some(returning);
            if !returning
                && (GetForegroundWindow() == request.hwnd || Instant::now() >= request.deadline)
            {
                self.page_focus = None;
            }
        }
    }

    pub unsafe fn turn_page(&mut self, key: &str, forward: bool) {
        let Some(id) = self
            .layouts
            .get_mut(key)
            .and_then(|pages| pages.turn(forward))
        else {
            return;
        };
        self.set_resize(false);
        self.remember_page_focus(key.to_owned(), id, GetForegroundWindow());
        self.sync_page_windows();
        self.apply();
    }

    pub fn page_layout(&self, key: &str) -> PageLayout {
        self.page_preferences.get(key).copied().unwrap_or_default()
    }

    pub unsafe fn select_layout(&mut self, key: &str, layout: PageLayout) {
        self.set_page_layout(key, layout);
        if let Some(display) = self
            .monitors
            .iter()
            .find(|m| m.id == key && self.policy.enabled(key))
        {
            self.layout_overlay
                .preset(display.work, layout, self.language);
        }
    }

    unsafe fn set_page_layout(&mut self, key: &str, layout: PageLayout) {
        if self.page_layout(key) == layout {
            return;
        }
        let Some(work) = self.monitors.iter().find(|m| m.id == key).map(|m| m.work) else {
            return;
        };
        if layout == PageLayout::Automatic {
            self.page_preferences.remove(key);
        } else {
            self.page_preferences.insert(key.to_owned(), layout);
        }
        let target = self.focused_id();
        let owner = target.map(|id| GetAncestor(id as HWND, GA_ROOTOWNER) as isize);
        let minimums = self.monitor_minimums(key);
        if let Some(pages) = self.layouts.get_mut(key) {
            pages.set_layout(layout, owner, work, self.gap, &minimums);
            if let Some(id) = target.filter(|_| owner.is_some_and(|id| pages.contains(id))) {
                self.remember_page_focus(key.to_owned(), id, GetForegroundWindow());
            }
            self.sync_page_windows();
            self.apply();
        }
    }

    unsafe fn queue_position(&mut self, id: isize, frame: Rect, kind: PositionKind) -> bool {
        let Some(window) = self.windows.get(&id) else {
            return false;
        };
        let process = window.pid;
        let now = Instant::now();
        if let Some(pending) = self.pending_positions.get_mut(&id) {
            if pending.pid == process && pending.kind == kind && now < pending.deadline {
                if pending.check_after.is_none() {
                    pending.frame = frame;
                    return true;
                }
                if pending.frame == frame {
                    return true;
                }
            }
        }
        let check_after = match set_frame(id, frame, PositionMode::Standard) {
            PositionStatus::Queued => Some(now + POSITION_SETTLE_TIME),
            PositionStatus::Restoring => None,
            PositionStatus::Failed => {
                self.pending_positions.remove(&id);
                return false;
            }
        };
        self.pending_positions.insert(
            id,
            PendingPosition {
                frame,
                deadline: now + POSITION_TIMEOUT,
                pid: process,
                kind,
                check_after,
                before_correction: None,
            },
        );
        true
    }
    unsafe fn repair_tile_positions(&mut self) {
        // Recheck windows that move after placement settles. Skip the same
        // off-tile frame after a repair attempt to avoid fighting the app.
        let requests: Vec<_> = self
            .tile_positions
            .iter_mut()
            .filter_map(|(id, tile)| {
                let window = self.windows.get(id)?;
                (!self.pending_positions.contains_key(id) && tile.repair_if_drifted(window))
                    .then_some((*id, tile.frame, window.frame))
            })
            .collect();
        for (id, frame, actual) in requests {
            if !self.queue_position(id, frame, PositionKind::Tile) {
                self.tile_positions
                    .get_mut(&id)
                    .expect("repair requests belong to tracked tiles")
                    .refused = Some(actual);
            }
        }
    }
    unsafe fn retry_positions(&mut self) -> bool {
        let now = Instant::now();
        let mut reflow = false;
        self.pending_positions.retain(|id, request| {
            let hwnd = *id as HWND;
            if pid(hwnd) != request.pid
                || IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
                || is_cloaked(hwnd)
            {
                return false;
            }
            let tile = match request.kind {
                PositionKind::Tile => self.tile_positions.get_mut(id),
                PositionKind::Transfer => None,
            };
            let mut refuse = |tile: Option<&mut TilePosition>, actual: Option<Rect>| {
                if let Some(tile) = tile {
                    tile.refused = actual;
                } else if request.kind == PositionKind::Transfer {
                    self.transfer_failures += 1;
                }
                false
            };
            if now >= request.deadline {
                return refuse(tile, visible_frame(hwnd));
            }
            if IsZoomed(hwnd) != 0 {
                return true;
            }
            if let Some(check_after) = request.check_after {
                if now < check_after {
                    return true;
                }
                let Some(actual) = visible_frame(hwnd) else {
                    return false;
                };
                let Some(monitor) = monitor_for(&self.monitors, actual) else {
                    return false;
                };
                if request.frame.matches_placement(actual) {
                    if let Some(tile) = tile {
                        tile.refused = None;
                    }
                    return false;
                }
                if monitor_for(&self.monitors, request.frame).as_deref() != Some(&monitor) {
                    return false;
                }
                if let Some(before) = request.before_correction {
                    let observed = request.frame.observed_minimum(before, actual);
                    if request.kind == PositionKind::Tile
                        && observed != Size::default()
                        && self
                            .layouts
                            .get(&monitor)
                            .and_then(Pages::current)
                            .is_some_and(|tree| tree.contains(*id))
                    {
                        let dpi = GetDpiForWindow(hwnd);
                        let previous = self
                            .minimum_sizes
                            .get(id)
                            .filter(|m| {
                                m.pid == request.pid && m.dpi == dpi && m.monitor == monitor
                            })
                            .map(|m| m.size)
                            .unwrap_or_default();
                        // Learn once per axis so the layout cannot grow repeatedly
                        // when an app adds padding to every request.
                        let size = Size {
                            w: if previous.w == 0 {
                                observed.w
                            } else {
                                previous.w
                            },
                            h: if previous.h == 0 {
                                observed.h
                            } else {
                                previous.h
                            },
                        };
                        if size != previous {
                            self.minimum_sizes.insert(
                                *id,
                                WindowMinimum {
                                    pid: request.pid,
                                    dpi,
                                    monitor,
                                    size,
                                },
                            );
                            reflow = true;
                            return false;
                        }
                    }
                    return refuse(tile, Some(actual));
                }
                // Recalculate invisible borders after the first placement settles.
                let mode = if request.kind == PositionKind::Tile {
                    PositionMode::CorrectTile
                } else {
                    PositionMode::Standard
                };
                return match set_frame(*id, request.frame, mode) {
                    PositionStatus::Queued => {
                        request.before_correction = Some(actual);
                        request.check_after = Some(now + POSITION_SETTLE_TIME);
                        request.deadline = now + POSITION_TIMEOUT;
                        true
                    }
                    PositionStatus::Restoring => {
                        request.check_after = None;
                        true
                    }
                    PositionStatus::Failed => refuse(tile, Some(actual)),
                };
            }
            match set_frame(*id, request.frame, PositionMode::Standard) {
                PositionStatus::Queued => {
                    request.check_after = Some(now + POSITION_SETTLE_TIME);
                    request.deadline = now + POSITION_TIMEOUT;
                    true
                }
                PositionStatus::Failed => refuse(tile, visible_frame(hwnd)),
                PositionStatus::Restoring => true,
            }
        });
        reflow
    }
    fn monitor_minimums(&self, monitor: &str) -> BTreeMap<isize, Size> {
        self.minimum_sizes
            .iter()
            .filter(|(_, minimum)| minimum.monitor == monitor)
            .map(|(id, minimum)| (*id, minimum.size))
            .collect()
    }
    pub fn movement_failures(&self) -> usize {
        self.transfer_failures
            + self
                .tile_positions
                .values()
                .filter(|tile| tile.refused.is_some())
                .count()
    }
    pub unsafe fn apply(&mut self) {
        self.transfer_failures = 0;
        let mut requests = Vec::new();
        for monitor in &self.monitors {
            if !self.policy.enabled(&monitor.id) {
                continue;
            }
            let minimums = self.monitor_minimums(&monitor.id);
            if let Some(tree) = self
                .layouts
                .get_mut(&monitor.id)
                .and_then(Pages::current_mut)
            {
                let area = monitor.work.inset(self.gap);
                if let Some(fitted) = tree.regroup_for_minimums(area, self.gap, &minimums) {
                    *tree = fitted;
                }
                requests.extend(tree.frames_with_minimums(area, self.gap, &minimums));
            }
        }
        let mut previous = std::mem::take(&mut self.tile_positions);
        for (id, frame) in requests {
            let Some(window) = self.windows.get(&id) else {
                continue;
            };
            let process = window.pid;
            let known_frame = window.frame;
            if pid(id as HWND) != process {
                continue;
            }
            if let Some(tile) = previous
                .remove(&id)
                .filter(|tile| tile.pid == process && tile.frame == frame)
            {
                self.tile_positions.insert(id, tile);
                continue;
            }
            let actual = visible_frame(id as HWND);
            let mut tile = TilePosition {
                frame,
                pid: process,
                repaired_from: None,
                refused: None,
            };
            let needs_position = self.pending_positions.contains_key(&id)
                || IsZoomed(id as HWND) != 0
                || actual.is_none_or(|actual| !frame.matches_placement(actual));
            if needs_position && !self.queue_position(id, frame, PositionKind::Tile) {
                tile.refused = Some(actual.unwrap_or(known_frame));
            }
            self.tile_positions.insert(id, tile);
        }
        self.pending_positions.retain(|id, request| {
            request.kind == PositionKind::Transfer || self.tile_positions.contains_key(id)
        });
        self.refresh_hint();
    }
    pub unsafe fn current(&self) -> Option<(isize, String)> {
        let id = self.focused_id()?;
        let window = self.windows.get(&id)?;
        Some((id, monitor_for(&self.monitors, window.frame)?))
    }
    fn is_visible_tile(&self, display: &str, id: isize) -> bool {
        self.layouts
            .get(display)
            .and_then(Pages::current)
            .is_some_and(|tree| tree.contains(id))
    }
    pub unsafe fn refresh_hint(&mut self) {
        let tiled_focus = self
            .current()
            .is_some_and(|(id, key)| self.is_visible_tile(&key, id));
        if self.resize && !tiled_focus {
            self.set_resize(false);
        }
        if self.hint_enabled {
            if let Some((id, key)) = self.current() {
                if self.policy.enabled(&key)
                    && (self.is_visible_tile(&key, id) || self.floating.contains(&id))
                {
                    if let Some(frame) = visible_frame(id as HWND) {
                        self.hint.show(frame, id as HWND);
                        return;
                    }
                }
            }
        }
        self.hint.hide();
    }
    pub unsafe fn set_resize(&mut self, active: bool) {
        self.resize = active;
        self.conflicts += hotkeys::resize_mode(self.hwnd, active);
    }
    pub unsafe fn toggle_resize(&mut self) {
        if self.resize {
            self.set_resize(false);
            return;
        }
        if let Some((id, key)) = self.current() {
            if self.is_visible_tile(&key, id) {
                self.set_resize(true);
            }
        }
    }
    pub unsafe fn focus_direction(&mut self, dx: i32, dy: i32) {
        self.page_focus = None;
        let Some(id) = self.focused_id() else {
            return;
        };
        let Some(origin) = visible_frame(id as HWND) else {
            return;
        };
        // Use live desktop geometry, including floating windows and displays
        // where tiling is disabled. At an outer edge, continue onto another page.
        let candidates = windows().into_iter().filter_map(|window| {
            (window.id != id
                && !self.page_windows.contains_key(&window.id)
                && IsWindowEnabled(window.id as HWND) != 0
                && monitor_id(window.id as HWND).is_some())
            .then_some((window.id, window.frame))
        });
        if let Some(other) = neighbor_from(origin, candidates, dx, dy) {
            focus(other);
        } else if let Some((_, key)) = self.current() {
            if self.is_visible_tile(&key, id) {
                self.turn_page(&key, dx + dy > 0);
            }
        }
    }
    pub unsafe fn swap_pair(&self, dx: i32, dy: i32) -> Option<(String, isize, isize)> {
        let (id, key) = self.current()?;
        let tree = self.layouts.get(&key)?.current()?;
        let frames = tree
            .ids()
            .into_iter()
            .filter_map(|id| self.windows.get(&id).map(|window| (id, window.frame)))
            .collect();
        let other = neighbor(&frames, id, dx, dy)?;
        Some((key, id, other))
    }
    pub unsafe fn swap_direction(&mut self, dx: i32, dy: i32) {
        let Some((key, id, other)) = self.swap_pair(dx, dy) else {
            return;
        };
        if let Some(tree) = self.layouts.get_mut(&key).and_then(Pages::current_mut) {
            *tree = tree.swapped(id, other);
            self.apply();
        }
    }
    pub unsafe fn resize_axis(&mut self, axis: Axis, delta: f64) {
        if let Some((id, key)) = self.current() {
            if let Some(tree) = self.layouts.get_mut(&key).and_then(Pages::current_mut) {
                *tree = tree.resized(id, axis, delta);
                self.apply();
            }
        }
    }
    pub unsafe fn rotate(&mut self) {
        if let Some((id, key)) = self.current() {
            if let Some(tree) = self.layouts.get_mut(&key).and_then(Pages::current_mut) {
                let rotated = tree.rotated(id);
                if rotated == *tree {
                    return;
                }
                let previous = std::mem::replace(tree, rotated);
                if let Some(display) = self.monitors.iter().find(|m| m.id == key) {
                    self.layout_overlay.rotation(
                        display.work,
                        previous,
                        tree.clone(),
                        self.language,
                    );
                }
                self.apply();
            }
        }
    }
    pub unsafe fn float_focused(&mut self) {
        let Some((id, key)) = self.current() else {
            return;
        };
        if !self.policy.enabled(&key) {
            return;
        }
        if !self.floating.remove(&id) {
            if !self.is_visible_tile(&key, id) {
                return;
            }
            self.pending_positions.remove(&id);
            self.tile_positions.remove(&id);
            self.floating.insert(id);
            if let Some(pages) = self.layouts.get_mut(&key) {
                pages.remove(id);
            }
            if let Some(original) = self.originals.get(&id) {
                restore(id, original, &self.monitors, false);
            }
        }
        self.reconcile();
        self.apply();
    }
    pub unsafe fn next_monitor(&mut self) {
        let Some((id, key)) = self.current() else {
            return;
        };
        if self.monitors.len() < 2 {
            return;
        }
        let Some(index) = self.monitors.iter().position(|monitor| monitor.id == key) else {
            return;
        };
        let destination = self.monitors[(index + 1) % self.monitors.len()].clone();
        let Some(window) = self.windows.get(&id) else {
            return;
        };
        let mut frame = window.frame.clamped(destination.work.inset(self.gap));
        frame.x = destination.work.x + self.gap;
        frame.y = destination.work.y + self.gap;
        if !self.queue_position(id, frame, PositionKind::Transfer) {
            self.transfer_failures += 1;
            return;
        }
        if let Some(pages) = self.layouts.get_mut(&key) {
            pages.remove(id);
        }
        self.floating.remove(&id);
        self.pending_transfers
            .request(id, destination.id, std::time::Instant::now());
        // Do not rescan immediately: SWP_ASYNCWINDOWPOS queues the move on the
        // target thread. Rejoin only after observing its destination (or timeout).
        self.sync_page_windows();
        self.apply();
        focus(id);
    }
    pub unsafe fn destroy(&mut self) {
        self.restore_all();
        hotkeys::unregister(self.hwnd);
        self.hint.destroy();
        self.save_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_settled_tile_can_be_repaired_without_repeating_a_rejected_move() {
        let frame = Rect::new(8, 552, 994, 536);
        let mut tile = TilePosition {
            frame,
            pid: 12,
            repaired_from: None,
            refused: None,
        };
        let mut window = Window {
            id: 1,
            frame,
            pid: 12,
        };
        assert!(!tile.repair_if_drifted(&window));

        window.frame = Rect::new(120, 149, 1030, 840);
        assert!(tile.repair_if_drifted(&window));
        assert!(!tile.repair_if_drifted(&window));
        assert_eq!(tile.refused, Some(window.frame));

        window.frame = Rect::new(8, 552, 1030, 840);
        assert!(tile.repair_if_drifted(&window));
        tile.refused = Some(window.frame);
        assert!(!tile.repair_if_drifted(&window));

        window.frame = frame;
        assert!(!tile.repair_if_drifted(&window));
        assert_eq!(tile.refused, None);
    }
}
