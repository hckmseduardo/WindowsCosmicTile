# Changelog

## Unreleased

- Enabling tiling eases managed windows from their current rectangles into the computed tile frames over about 0.7 seconds. Turning tiling off eases them back toward the saved frames. Windows with client-area animation turned off in Windows skip the motion.
- While windows are tiled, a click-through overlay draws a rounded outline around each display's cluster and a bridge across facing edges that are close together. Other apps' windows stay rectangular; DWM still composites each HWND as a box.

## 0.2.24

- See each timer’s live countdown in the timer list, even when its card is hidden. Click a saved URL in the list to open it in your default browser.

## 0.2.23

- After clicking **I drank**, the message with your daily water total closes automatically after five seconds. You can also close it manually.

## 0.2.22

- Click **I drank** to log one serving and see a congratulatory message with the total water logged today in milliliters.

## 0.2.21

- Edit **Timer name** to name each countdown. The name is saved and appears on the card and in the timer list.
- When the countdown finishes, the card comes forward with an amber border and a highlighted completion banner. If a URL is saved, click **Open link** on the finished card to open it.

## 0.2.20

- Run multiple countdowns and hide each card independently. A hidden card reappears when its countdown finishes, even if CosmicTile was closed and is reopened after the deadline.
- Paste an optional URL or use **Use current page** to capture the active tab from a supported browser. Click **Open link** on the finished card to open the page in your default browser.

## 0.2.19

- Hydration statistics now opens full screen with colorful gradient bars and clearer volume totals. Browse by day, week, or month, and press Escape to close.

## 0.2.18

- Open **Hydration statistics** to see how much water you logged. The day view shows milliliters by hour. The week and month views show daily totals. Choose a date in the calendar or use the arrows to browse earlier periods. **Today** returns to the current period.

## 0.2.17

- On a display with tiling enabled, press **Ctrl + Alt + L** to cycle to the next layout or **Ctrl + Alt + Shift + L** to go back. A floating strip highlights the selected layout between thumbnails of the previous and next options. It stays visible for three seconds after the last change and keeps keyboard focus in your window.

## 0.2.16

- Choose **Already drank** to record the time and serving size, or **Skip** to dismiss a hydration reminder. View your local history and totals for today, the last seven days and all time in Hydration statistics. Each logged drink keeps its original volume.

## 0.2.15

- The daily update prompt offers separate actions to update, skip the version, or be reminded at the next daily check.

- Browse layouts by window count with native tray thumbnails. Choose from six two-window layouts, six three-window layouts and 25 four-window layouts per display.

## 0.2.14

- Choose a two-, three-, or four-window page layout for each display from **Window positions**. The menu also lets you swap the focused tile with a neighbor.
- Keep the focused window visible when switching layouts and finish placing tiles that Windows restores asynchronously.

## 0.2.13

- Group tiled windows into pages of up to four on each enabled display. Selecting a window brings its page forward. Use Ctrl + Alt + Page Up or Page Down to turn pages.

## 0.2.12

- Optionally install verified updates in place and restart CosmicTile automatically. The tray keeps your choice across launches.

## 0.2.11

- Remember the Keep awake setting across app and computer restarts. Quitting releases the power request until the next launch.

## 0.2.10

- Resume an active countdown after quitting CosmicTile or restarting Windows. Paused timers stay paused, and a timer that expired while the app was closed shows its alert on reopening.
- Remember the last hydration notification and the next scheduled reminder. Multiple missed intervals produce one alert and keep the original cadence.

## 0.2.9

- Add Developer cleanup to the tray. Analyze disk usage by category, choose files by category or folder, and see how much space the cleanup released.
- Protect folders from cleanup and optionally schedule a weekly cleanup of selected built-in categories while CosmicTile is running.

## 0.2.8

- Give the floating timer and water reminder separate tray menu entries and settings.
- Match the approved preview with a dark timer card, cyan countdown and progress bar, and separate orange and blue alerts.

## 0.2.7

- Add an optional floating countdown with a visual alert when time runs out.
- Add optional recurring hydration reminders with a visual alert. Configure both features independently from the tray.

## 0.2.6

- Rearrange layouts with three or more windows when a large window needs its own row or column and the other windows can fit beside it.
- Resume tiling on previously enabled displays after an in-app update or rollback. Updating from v0.2.5 or earlier requires re-enabling each display once.

## 0.2.5

- Retry a rejected tile placement with separate move and resize requests when the window also missed its target position.
- Recheck windows that move after tiling.
- Give a tall window a full column in a three-window layout when all three windows fit that arrangement.

## 0.2.4

- Adjust tile sizes when an app repeatedly stops at a larger size than requested.
- Stack windows vertically when their minimum widths prevent a side-by-side layout and the display has enough height.

## 0.2.3

- Install updates from the tray on Windows x64 and ARM64, then restart from the same file path.
- Verify the download and preserve the previous executable until the new app initializes. Restore the previous executable if startup fails.

## 0.2.2

- Extend directional window focus across displays, including displays with tiling turned off.
- Recognize more resizable windows with custom frames and retry placement once when the requested size is not applied.
- Link to the official CosmicTile website from the tray menu and README.

## 0.2.1 — 2026-11-18

- Add a session-only Keep awake menu toggle backed by native power management, with release on disable or exit.

## 0.2.0

### Added
- Consent-gated GitHub release downloads with native x64/ARM64 asset selection and preview support.
- Background startup/daily checks, a manual tray action, and a persistent automatic-check preference.
- Native version/release-note confirmation before asset requests; declined versions stay quiet until a manual retry or newer version.
- Exact byte-length and GitHub SHA-256 verification, unique partial files, cleanup on failure and non-overwriting ZIP publication.
- Download completion reveals Downloads/CosmicTile Updates; installation remains manual, with no executable replacement or launch.
- English, French and Portuguese update UI.

## 0.1.1

### Branding
- Embed the shared CosmicTile icon in Explorer executable resources, the native window class and the notification-area icon.
- Use CosmicTile as the shared product name while retaining platform-specific executable/package names.
- Verify embedded icons at 16, 32, 48 and 256 px on native x64 and ARM64 test jobs.

### Fixed
- Release publishing now updates existing release assets instead of failing when a tag already has a release.
- Manual release rebuilds check out the requested existing tag, verify both architecture packages and checksums, and preserve the existing release metadata.

## 0.1.0

### Added
- Native Rust + Win32 notification-area application with no web runtime.
- x64 and ARM64 Windows builds with independent CI jobs and PE architecture checks.
- Per-monitor tiling activation, automatic layout splits and larger-region placement.
- Directional focus, window swaps, split rotation, floating and monitor transfer.
- Temporary resize-mode arrow shortcuts, Escape/Enter exit, and direct width/height adjustments.
- Click-through active-window hint with cyan, violet and orange accents.
- Persistent gap, hint and language preferences.
- English default with French and Portuguese tray translations.
- Original window placement restoration on normal quit or monitor disable.
- DPI-aware work-area geometry and DWM visible-border compensation.
- Structural exclusion of save/open dialogs, owned modal windows, utility and fixed-size windows.
- Unit tests, dual-architecture build/release workflow and portable ZIP packaging.

### Reliability
- Queue cross-process positioning asynchronously so an unresponsive application does not block the manager UI thread.
- Defer positioning of maximized windows until restoration is observed, then measure normal-window borders.
- Keep bounded pending-transfer state instead of reinserting a queued move on the source display.
- Restore saved normal placement while preserving minimized state and supported restore-to-maximized flags.

### Known limitations
- Initial preview: interactive application compatibility and multi-monitor/DPI scenarios need live Windows validation.
- Minimum-size heuristics do not guarantee non-overlap for all applications.
- No tabbed stacks, drag previews, startup registration or per-virtual-desktop layout persistence.
- Unsigned executable; no Authenticode certificate is configured.
