use super::{cluster_overlay::ClusterOverlay, desktop::*, hotkeys, indicator::Indicator};
use cosmitile::{
    core::{neighbor, neighbor_from, Axis, MonitorState, Rect, Size, Transfers},
    i18n::Language,
    motion::{reduced_motion_from_system, should_animate, FrameTween, MotionPlan},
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
struct WindowMotion {
    tween: FrameTween,
    started: Instant,
    restore: bool,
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
    peers: Vec<isize>,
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
    cluster_overlay: ClusterOverlay,
    motions: BTreeMap<isize, WindowMotion>,
    restore_jobs: BTreeMap<isize, (Original, bool)>,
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
            cluster_overlay: ClusterOverlay::new(),
            motions: BTreeMap::new(),
            restore_jobs: BTreeMap::new(),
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
            self.release_monitor(&key, false);
        }
        self.set_resize(false);
        self.reconcile();
        self.refresh_hint();
    }
    pub unsafe fn toggle_all(&mut self) {
        let connected: Vec<_> = self.monitors.iter().map(|m| m.id.clone()).collect();
        if connected.iter().all(|key| self.policy.enabled(key)) {
            self.restore_all_with(false);
        } else {
            self.policy.toggle_all(&connected);
            self.reconcile();
        }
    }
    pub unsafe fn release_monitor(&mut self, key: &str, instant: bool) {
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
            self.motions.remove(&id);
            if let Some(original) = self.originals.get(&id).cloned() {
                let parked = self.page_windows.remove(&id).is_some();
                let hwnd = id as HWND;
                let same_display = monitor_id(hwnd)
                    .as_deref()
                    .map_or_else(|| IsIconic(hwnd) != 0, |current| current == key);
                if same_display && self.monitors.iter().any(|monitor| monitor.id == key) {
                    if instant
                        || parked
                        || !should_animate(reduced_motion_from_system(client_area_animation()))
                        || IsZoomed(hwnd) != 0
                    {
                        self.originals.remove(&id);
                        restore(id, &original, &self.monitors, parked);
                    } else if let Some(from) = visible_frame(hwnd) {
                        let to = Self::original_visible_target(&original);
                        self.restore_jobs.insert(id, (original, parked));
                        self.motions.insert(
                            id,
                            WindowMotion {
                                tween: FrameTween { id, from, to },
                                started: Instant::now(),
                                restore: true,
                            },
                        );
                    } else {
                        self.originals.remove(&id);
                        restore(id, &original, &self.monitors, parked);
                    }
                } else if parked && pid(id as HWND) == original.pid {
                    // Windows may already have moved the window off an unplugged display.
                    self.originals.remove(&id);
                    ShowWindowAsync(id as HWND, SW_SHOWNOACTIVATE);
                } else {
                    self.originals.remove(&id);
                }
            }
            self.floating.remove(&id);
        }
        self.arm_motion_timer();
        self.refresh_cluster_overlay();
    }
    pub unsafe fn restore_all(&mut self) {
        self.restore_all_with(true);
    }
    unsafe fn restore_all_with(&mut self, instant: bool) {
        self.set_resize(false);
        self.pending_positions.clear();
        self.tile_positions.clear();
        self.minimum_sizes.clear();
        self.pending_transfers = Transfers::default();
        if instant {
            self.motions.clear();
            self.restore_jobs.clear();
        }
        let owners: BTreeSet<_> = self
            .originals
            .values()
            .map(|original| original.monitor.clone())
            .collect();
        for key in owners {
            self.release_monitor(&key, instant);
        }
        self.layouts.clear();
        self.policy.active.clear();
        self.hint.hide();
        if instant {
            self.cluster_overlay.hide();
        }
    }
    pub unsafe fn reconcile(&mut self) {
        if GetAsyncKeyState(1) < 0 {
            self.page_focus = None;
            self.refresh_cluster_overlay();
            return;
        }
        self.tick_motions();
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
        let current_focus = self.focused_id();
        let focused_owner = current_focus.map(|id| GetAncestor(id as HWND, GA_ROOTOWNER) as isize);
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
        let mut selected = self.reconcile_page_members(current_focus, focused_owner, now);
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
            let previously_managed = self.originals.contains_key(&window.id);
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
            if previously_managed && focused_owner == Some(window.id) {
                pages.select_window(window.id);
                selected = current_focus.map(|focus| (key, focus));
            }
        }
        if let Some((key, id)) = selected {
            self.remember_page_focus(key, id);
        }
        reflow |= self.sync_page_windows(None);
        self.finish_page_focus();
        if reflow || previous != self.layouts || old_monitors != self.monitors {
            self.apply();
        } else {
            self.repair_tile_positions();
        }
        if current_focus.is_some_and(|id| self.windows.contains_key(&id)) {
            self.previous_focus = current_focus;
        }
        self.refresh_hint();
        self.refresh_cluster_overlay();
    }
    unsafe fn reconcile_page_members(
        &mut self,
        current_focus: Option<isize>,
        focused_owner: Option<isize>,
        now: Instant,
    ) -> Option<(String, isize)> {
        let mut selected = None;
        let keys: Vec<_> = self.layouts.keys().cloned().collect();
        for key in keys {
            if !self.policy.enabled(&key) {
                self.release_monitor(&key, true);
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
                    match *state {
                        PageWindow::Minimizing(_) if iconic => *state = PageWindow::Minimized,
                        PageWindow::Minimized | PageWindow::AwaitingActivation(_)
                            if !iconic && focused_owner == Some(id) =>
                        {
                            pages.select_window(id);
                            selected = current_focus.map(|focus| (key.clone(), focus));
                        }
                        _ => (),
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
        selected
    }

    /// Show the current page without focusing its other windows. Win32 queues
    /// cross-thread show requests, so retain ownership until each one settles.
    unsafe fn sync_page_windows(&mut self, target: Option<isize>) -> bool {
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
                if visible {
                    match state {
                        None => (),
                        Some(
                            PageWindow::Minimized
                            | PageWindow::AwaitingActivation(_)
                            | PageWindow::Returning(_),
                        ) if !iconic => {
                            // A restore can finish between EnumWindows and this
                            // check. apply() can only position discovered windows.
                            if self.windows.contains_key(&id) {
                                self.page_windows.remove(&id);
                                returned = true;
                            }
                        }
                        Some(PageWindow::Returning(sent)) if now - sent < POSITION_TIMEOUT => (),
                        Some(_) => {
                            let cmd = if target == Some(id) {
                                SW_RESTORE
                            } else {
                                SW_SHOWNOACTIVATE
                            };
                            if ShowWindowAsync(hwnd, cmd) != 0 {
                                self.page_windows.insert(id, PageWindow::Returning(now));
                            }
                        }
                    }
                } else {
                    match state {
                        Some(PageWindow::Minimized) if !iconic => {
                            // The shell can restore an Alt+Tab target before activating it.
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
        }
        returned
    }

    unsafe fn remember_page_focus(&mut self, display: String, id: isize) {
        let hwnd = id as HWND;
        let peers = self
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
            peers,
            deadline: Instant::now() + Duration::from_millis(650),
        });
    }

    unsafe fn finish_page_focus(&mut self) {
        let Some(request) = self.page_focus.take() else {
            return;
        };
        if Instant::now() >= request.deadline || pid(request.hwnd) != request.pid {
            return;
        }
        let Some(tree) = self.layouts.get(&request.display).and_then(Pages::current) else {
            return;
        };
        if !tree.contains(GetAncestor(request.hwnd, GA_ROOTOWNER) as isize) {
            return;
        }
        if tree
            .ids()
            .iter()
            .any(|id| self.page_windows.contains_key(id))
        {
            self.page_focus = Some(request);
            return;
        }
        let foreground = GetForegroundWindow();
        if foreground != request.hwnd && request.peers.contains(&(foreground as isize)) {
            focus(request.hwnd as isize);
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
        self.sync_page_windows(Some(id));
        if self
            .originals
            .get(&id)
            .is_some_and(|original| original.pid == pid(id as HWND))
        {
            self.remember_page_focus(key.to_string(), id);
            focus(id);
        }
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
                self.remember_page_focus(key.to_owned(), id);
            }
            self.sync_page_windows(None);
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
        if !self.motions.is_empty() {
            return;
        }
        // Recheck windows that move after placement settles. Skip the same
        // off-tile frame after a repair attempt to avoid fighting the app.
        let requests: Vec<_> = self
            .tile_positions
            .iter_mut()
            .filter_map(|(id, tile)| {
                let window = self.windows.get(id)?;
                (!self.pending_positions.contains_key(id)
                    && !self.motions.contains_key(id)
                    && tile.repair_if_drifted(window))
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
        let moving: BTreeSet<_> = self.motions.keys().copied().collect();
        self.pending_positions.retain(|id, request| {
            let hwnd = *id as HWND;
            if moving.contains(id)
                || pid(hwnd) != request.pid
                || IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
                || is_cloaked(hwnd)
            {
                return moving.contains(id);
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
            let animate = needs_position
                && should_animate(reduced_motion_from_system(client_area_animation()))
                && IsZoomed(id as HWND) == 0
                && actual.is_some();
            if animate {
                let from = actual.unwrap_or(known_frame);
                self.restore_jobs.remove(&id);
                self.pending_positions.remove(&id);
                self.motions.insert(
                    id,
                    WindowMotion {
                        tween: FrameTween {
                            id,
                            from,
                            to: frame,
                        },
                        started: Instant::now(),
                        restore: false,
                    },
                );
            } else if needs_position && !self.queue_position(id, frame, PositionKind::Tile) {
                tile.refused = Some(actual.unwrap_or(known_frame));
            } else {
                self.motions.remove(&id);
            }
            self.tile_positions.insert(id, tile);
        }
        self.pending_positions.retain(|id, request| {
            request.kind == PositionKind::Transfer || self.tile_positions.contains_key(id)
        });
        self.motions
            .retain(|id, motion| motion.restore || self.tile_positions.contains_key(id));
        self.arm_motion_timer();
        self.tick_motions();
        self.refresh_hint();
        self.refresh_cluster_overlay();
    }

    unsafe fn arm_motion_timer(&self) {
        if self.motions.is_empty() {
            KillTimer(self.hwnd, 3);
        } else {
            SetTimer(self.hwnd, 3, 16, None);
        }
    }

    pub unsafe fn tick_motions(&mut self) {
        if self.motions.is_empty() {
            return;
        }
        if GetAsyncKeyState(1) < 0 {
            return;
        }
        let now = Instant::now();
        let ids: Vec<_> = self.motions.keys().copied().collect();
        let mut finished = Vec::new();
        for id in ids {
            let Some(motion) = self.motions.get(&id) else {
                continue;
            };
            let elapsed = now.saturating_duration_since(motion.started);
            let plan = MotionPlan::new(vec![motion.tween], false);
            let frame = plan.frames_at(elapsed)[0].1;
            let restore = motion.restore;
            let target = motion.tween.to;
            let done = plan.finished(elapsed);
            match set_frame_step(id, frame) {
                PositionStatus::Failed => finished.push((id, restore, target)),
                PositionStatus::Restoring => (),
                PositionStatus::Queued => {
                    if done {
                        finished.push((id, restore, target));
                    }
                }
            }
        }
        for (id, restoring, target) in finished {
            self.motions.remove(&id);
            if restoring {
                if let Some((original, parked)) = self.restore_jobs.remove(&id) {
                    self.originals.remove(&id);
                    restore(id, &original, &self.monitors, parked);
                }
            } else {
                let _ = self.queue_position(id, target, PositionKind::Tile);
            }
        }
        self.arm_motion_timer();
        self.refresh_cluster_overlay();
        self.refresh_hint();
    }

    unsafe fn refresh_cluster_overlay(&mut self) {
        let mut groups: Vec<Vec<Rect>> = Vec::new();
        let mut sample: HWND = std::ptr::null_mut();
        for monitor in &self.monitors {
            if !self.policy.enabled(&monitor.id) {
                continue;
            }
            let mut frames = Vec::new();
            if let Some(pages) = self.layouts.get(&monitor.id) {
                for (id, visible) in pages.members() {
                    if !visible || self.page_windows.contains_key(&id) {
                        continue;
                    }
                    if let Some(frame) = visible_frame(id as HWND) {
                        frames.push(frame);
                        if sample.is_null() {
                            sample = id as HWND;
                        }
                    }
                }
            }
            if !frames.is_empty() {
                groups.push(frames);
            }
        }
        let mut restoring = Vec::new();
        for (id, (original, _)) in &self.restore_jobs {
            if let Some(frame) = visible_frame(*id as HWND) {
                restoring.push((original.monitor.clone(), frame, *id));
            }
        }
        for monitor in &self.monitors {
            let frames: Vec<_> = restoring
                .iter()
                .filter(|(key, _, _)| key == &monitor.id)
                .map(|(_, frame, id)| {
                    if sample.is_null() {
                        sample = *id as HWND;
                    }
                    *frame
                })
                .collect();
            if !frames.is_empty() {
                groups.push(frames);
            }
        }
        if groups.is_empty() {
            self.cluster_overlay.hide();
        } else {
            self.cluster_overlay.show_groups(&groups, sample);
        }
    }

    fn original_visible_target(original: &Original) -> Rect {
        original.raw_frame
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
            self.motions.remove(&id);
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
        self.apply();
        focus(id);
    }
    pub unsafe fn destroy(&mut self) {
        self.restore_all();
        hotkeys::unregister(self.hwnd);
        KillTimer(self.hwnd, 3);
        self.hint.destroy();
        self.cluster_overlay.destroy();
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
