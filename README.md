<div align="center">

<img src="assets/brand/app-icon.png" width="96" alt="CosmicTile app icon">

# CosmicTile for Windows

**Every display, your own flow.**

A native **Rust + Win32** tiling window manager inspired by COSMIC.<br>
Independent monitors · Visible focus · Keyboard resizing · No web runtime

[![Windows builds](https://github.com/hckmseduardo/WindowsCosmicTile/actions/workflows/build.yml/badge.svg)](https://github.com/hckmseduardo/WindowsCosmicTile/actions/workflows/build.yml)

[Official website](https://cosmictile.app.amazing-ai.tools) · [Download preview](https://github.com/hckmseduardo/WindowsCosmicTile/releases/tag/v0.2.24) · [Quick start](docs/QUICKSTART.md) · [Shortcuts](#keyboard-shortcuts) · [Report a bug](https://github.com/hckmseduardo/WindowsCosmicTile/issues/new?template=bug_report.md)

</div>

> **v0.2.24 preview.** Independent project, not affiliated with System76. Native builds are provided for **x64** and **ARM64**. This is a first Windows implementation, not a claim of complete COSMIC feature parity or compatibility with every application.

## Choose your download

| Your computer | Native package |
| --- | --- |
| Intel / AMD 64-bit Windows | [Windows x64 ZIP](https://github.com/hckmseduardo/WindowsCosmicTile/releases/download/v0.2.24/WindowsCosmicTile-v0.2.24-windows-x64.zip) |
| Windows on ARM, including Snapdragon | [Windows ARM64 ZIP](https://github.com/hckmseduardo/WindowsCosmicTile/releases/download/v0.2.24/WindowsCosmicTile-v0.2.24-windows-arm64.zip) |

The ARM64 file is built for `aarch64-pc-windows-msvc`; it is not a renamed x64 executable. Both are 64-bit builds. The app targets current Windows 10/11 desktop systems; Windows 11 is recommended, particularly on ARM. Windows 10 application compatibility has not been interactively validated.

## Features

| Feature | Behavior |
| --- | --- |
| **Independent display switches** | Tile one monitor while leaving another floating. New monitors start off. |
| **Automatic placement** | Horizontal/vertical splits, previous-focus placement, and preference for larger regions when a focused tile is crowded. |
| **Active-window hint** | A transparent, nonactivating outline follows the focused managed window, with cyan, violet and orange colors. |
| **Tile motion and cluster chrome** | Managed windows ease between their current frames and the computed tiles in about 0.7 seconds. A click-through overlay draws a rounded outline and, while windows are close, bridges between facing edges. The windows themselves stay rectangular. |
| **Keyboard layout control** | Focus, swap, resize, rotate a split, float a window and transfer it between displays. |
| **Dialogs stay floating** | Owned modal windows, Save/Open dialog classes, tool windows and fixed-size auxiliary windows are excluded structurally. |
| **Native tray controls** | Notification-area menu, per-display checkmarks, gap controls and keyboard help. |
| **Language choice** | English by default; French and Brazilian Portuguese are available from the tray menu. |
| **Restoration** | Best-effort original placement restoration on disable or normal quit. |
| **No web runtime** | Rust with direct Win32 APIs; the MSVC runtime is linked statically for release builds. |

```mermaid
flowchart LR
  A[Tray controls and global hotkeys] --> B[Per-display tiling manager]
  B --> C[Display 1 · tiling ON]
  B --> D[Display 2 · floating]
  C --> E[Layout tree and active hint]
  D --> F[Windows keep their positions]
```

*The diagram explains the architecture; it is not a Windows screenshot. Live Windows UI screenshots will be added after interactive validation. The separate [Mac version](https://github.com/hckmseduardo/MacCosmicTile) includes native macOS screenshots.*

## Install and first use

1. Download and extract the ZIP matching your CPU architecture.
2. Launch **WindowsCosmicTile.exe**. No installer or administrator permission is required for ordinary apps.
3. Find **CosmicTile** in the notification area; Windows may place it under the hidden-icons arrow.
4. Open its tray menu and enable the displays you want to tile. Startup defaults to **all displays off**.
5. Press **Ctrl + Alt + T** to toggle the monitor containing the focused window.

The executable is **not Authenticode signed**. SmartScreen can warn about an unknown application. Review the source, build workflow and SHA-256 checksum before deciding whether to run it; the project does not require disabling Windows security features.

### Verify a download

Every release ZIP has a matching `.sha256` file:

```powershell
Get-FileHash .\WindowsCosmicTile-v0.2.24-windows-x64.zip -Algorithm SHA256
```

Compare the hash with the text in the corresponding checksum file.

## Everyday workflows

### Independent monitors

The tray menu lists each connected display by its Windows device ID. Its checkmark means tiling is on.

- **Ctrl + Alt + T** or **Ctrl + Alt + Y** toggles only the focused display.
- If no focused window is available, the monitor under the pointer is used.
- **Ctrl + Alt + Shift + T** enables all displays, or disables all when every connected display is already active.
- Disabling one display restores its managed windows while the others remain active.
- Sending a window to an inactive monitor leaves it floating there.
- Newly attached displays start disabled. Existing enabled displays remain enabled when another is removed.

### Window pages

Open **Window positions** in the tray menu for the focused display. Choose a window count, then pick a layout by its thumbnail. The menu marks the current choice.

- **2 windows** — equal rows or columns, or give either window two thirds of the width or height.
- **3 windows** — equal rows, equal columns, or a main pane on any side with two windows sharing the other side.
- **4 windows** — rows, columns, a 2 × 2 grid, a main pane with three smaller tiles, a divided row or column, a subdivided corner, or a staggered grid. The submenus include mirrored and rotated arrangements.

Extra windows move to other pages. The focused tile stays visible when you change layouts and the last page uses all the available space even when partly filled. CosmicTile remembers the preset for each display. **Automatic (up to 4 windows)** is the default. Use resize mode to adjust the proportions on the current page.

To exchange two tiles on the visible page, focus one and choose a swap direction in **Window positions**, or press **Ctrl + Alt + Shift + an arrow key**. Each page keeps its arrangement as you navigate.

- Select a window with **Alt + Tab** or the taskbar to show its page. Windows on other pages stay minimized and keep running.
- Press **Ctrl + Alt + Page Down** for the next page or **Ctrl + Alt + Page Up** for the previous one. The shortcuts wrap in both directions. The tray also shows each display’s page number and has both commands.
- **Ctrl + Alt + arrow** continues to focus the nearest window in that direction. From a tiled window with no directional neighbor, it continues to the next or previous page.
- Floating windows and dialogs are outside the page limit. Disabling tiling or quitting normally brings back windows parked by CosmicTile. Windows you minimized yourself stay minimized.

### Resize with the keyboard

1. Focus a tiled window.
2. Press **Ctrl + Alt + R**.
3. Use **← / →** to reduce/increase width, and **↑ / ↓** to reduce/increase height.
4. Press **Escape**, **Enter**, or **Ctrl + Alt + R** again to exit.

Unmodified arrow keys are captured only while resize mode is active, and are unregistered on exit. Neighboring tiles adjust with the split. If no split exists on an axis, resizing on that axis has no effect.

### Save/Open dialogs

Owned windows and the standard Win32 dialog class `#32770` are excluded, alongside utility, nonresizable, minimized and DWM-cloaked windows. No English-only title matching is used. A custom application's incorrectly exposed dialog may still require manual floating.

### Floating timers and water reminders

Open **Timers → New timer** from the tray for each countdown you need. Set its duration in minutes and start it on the floating card. Drag the card by its header, pause or reset it, or hide it while it counts down. An orange card appears when time runs out. Select a timer in the **Timers** list to show or remove it.

In **URL when finished**, paste an optional HTTP or HTTPS link, or switch to your browser tab and click **Use current page** on the timer card. Page capture depends on the browser. When the timer finishes, click **Open link** on its card to open the page in your default browser.

Set how often the blue **Water reminder** appears. Choose **I drank** to log the time and the configured serving (initially 250 mL), or **Skip** to dismiss it. Both keep the next reminder on schedule. **Water reminder → Hydration statistics** shows the timestamp and volume of each confirmed drink, with totals for today, the last seven calendar days, and all time. Use the chart to view a day by hour, a Monday–Sunday week by day, or a calendar month by day. Use the calendar or the previous and next buttons to browse past periods. The log is stored on this computer.

Running timers count the time spent away when you reopen CosmicTile after quitting or rebooting. Paused timers stay paused. If a timer ended while the app was closed, its card appears on relaunch with **Open link** if a valid URL was saved. Missed water reminders produce one alert, and the next one keeps its original schedule.

### Developer cleanup

Open **Developer cleanup** from the tray to scan your local disk. Each row shows the allocated space of eligible files and a bar scaled to the largest category. Check the categories to include, then choose **Clean selected** and confirm. The result shows allocated space released, files removed and items skipped. **Analyze** refreshes the inventory without deleting anything.

| Category | Included files |
| --- | --- |
| Temporary files | `.tmp` and `.temp` files in the standard per-user Windows Temp folder, last modified at least seven days ago |
| Developer logs | `.log` files at least seven days old in npm’s default log folder and VS Code’s per-user logs |
| npm and NuGet | npm’s default `_cacache` and NuGet’s default HTTP `v3-cache`; a later build may need to download cached data again |
| Visual Studio | Each local instance’s `ComponentModelCache`, when Visual Studio is closed |
| Custom folders | Eligible files inside dedicated folders you add, including their subfolders |

Use **Add cleanup folder** for disposable output, or **Protect a folder** to exclude an entire subtree. Removing a rule changes the selection only. Cleanup preserves the folder structure and skips reparse points, source-control roots, files in use, files with multiple hard links, and files changed since the scan.

Optional **weekly cleanup** runs the selected built-in categories after seven days, when CosmicTile is running and the cleanup window is closed. Protected folders apply to both manual and weekly jobs. Custom folders require manual confirmation. Folder rules, selection, schedule and the last result are stored locally in `%APPDATA%\WindowsCosmicTile\cleanup.json`.

### Appearance and language

Use the tray menu to change **Gap**, **Hint color**, or **Active window hint**. Choose **Language → English / Français / Português** for the app's tray labels and action descriptions. Keyboard key names and Windows-provided buttons may follow system conventions.

Gap, hint state/color and language are stored in:

```text
%APPDATA%\WindowsCosmicTile\settings.conf
```

Layout trees and floating-window state are session-only. An in-app update keeps tiling enabled for the displays that were already active. The app does not install a startup entry or send window metadata over the network.

## Updates

The tray menu checks GitHub releases automatically at startup and at most once per day. Turn **Check for updates daily** off to stop scheduled checks, or choose **Check for updates** for a manual check. Preview releases are included. English remains the default UI, with French and Portuguese options.

Enable **Automatically install updates and restart CosmicTile** in the tray menu to install future versions automatically. This preference is off by default and is saved across launches.

With the default settings, a newer compatible release shows its version and release notes. Choose **Update and restart** to download and install it. The app verifies the size, GitHub SHA-256 digest and CPU architecture, then closes, updates the executable in the same location and reopens. Your saved preferences and shortcuts still work after the update. **Remind me later** defers the offer until the next daily check. **Skip this version** silences automatic offers until a newer compatible release is available, even after a restart. Use **Check for updates** to reconsider.

If you use v0.2.2 or earlier, install the current preview manually to get in-app installation for future updates. Run CosmicTile as a regular user from a folder you can write to. See [update behavior and integrity](docs/UPDATES.md).

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + Alt + T / Y` | Toggle focused display |
| `Ctrl + Alt + Shift + T` | Toggle all displays |
| `Ctrl + Alt + F / G` | Toggle focused window floating |
| `Ctrl + Alt + arrows` | Focus a window in that direction, including across displays with tiling off |
| `Ctrl + Alt + Page Up / Page Down` | Previous / next page on the focused display |
| `Ctrl + Alt + Shift + arrows` | Swap with a tiled window in that direction on the same display |
| `Ctrl + Alt + R` | Enter/exit resize mode |
| `Left / Right` in resize mode | Reduce/increase width |
| `Up / Down` in resize mode | Reduce/increase height |
| `Escape / Enter` in resize mode | Exit resize mode |
| `Ctrl + Alt + = / -` | Increase/decrease width |
| `Ctrl + Alt + Shift + = / -` | Increase/decrease height |
| `Ctrl + Alt + L / Ctrl + Alt + Shift + L` | Next / previous layout on the active display. A three-second overlay highlights your choice between the neighboring layouts. |
| `Ctrl + Alt + O` | Rotate the focused window's split |
| `Ctrl + Alt + M` | Move to the next display |
| `Ctrl + Alt + H` | Toggle the active-window hint |

Shortcut registration conflicts are shown in the tray menu. On some keyboard layouts `Ctrl + Alt` is also used by AltGr; configurable shortcuts are planned.

## Build from source

Install a current stable Rust **MSVC** toolchain and Visual Studio Build Tools with the C++ workload and Windows SDK.

```powershell
git clone https://github.com/hckmseduardo/WindowsCosmicTile.git
cd WindowsCosmicTile
cargo test --locked
cargo build --locked --release
.\target\release\WindowsCosmicTile.exe
```

Explicit architecture builds:

```powershell
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
cargo build --locked --release --target x86_64-pc-windows-msvc
cargo build --locked --release --target aarch64-pc-windows-msvc
```

Cross-building requires the matching MSVC architecture tools and SDK. The GitHub workflow uses native Windows jobs for x64 and ARM64, runs tests/lint, and checks PE machine types before packaging.

The portable engine can also be tested on macOS/Linux with `cargo test`; the application itself runs only on Windows.

## Architecture

| File | Responsibility |
| --- | --- |
| `src/core.rs` | Pure layout tree, geometry, placement and monitor state |
| `src/i18n.rs` | English canonical UI keys and French/Portuguese translations |
| `src/platform/desktop.rs` | Window discovery, work areas, DWM bounds, placement and restoration |
| `src/platform/manager.rs` | Reconciliation, commands, settings and per-monitor lifecycle |
| `src/motion.rs` | Portable ease-out interpolation for tile and restore frames |
| `src/overlay.rs` | Portable cluster outline and proximity-bridge geometry |
| `src/platform/indicator.rs` | Click-through outline window and GDI region ownership |
| `src/platform/cluster_overlay.rs` | Click-through decorative outline and bridges around tiled rectangles |
| `src/platform/hotkeys.rs` | Permanent and temporary global hotkeys |
| `src/platform/mod.rs` | Win32 message loop, tray menu and focus-event hook |

The process is per-monitor DPI aware. Geometry comes from `MONITORINFO.rcWork`, and DWM visible bounds compensate for invisible resize borders. A foreground-event hook refreshes state, with roughly 360 ms reconciliation and 120 ms hint polling as fallback. Cross-process positioning is asynchronous. CosmicTile restores maximized windows before measuring borders and can retry a failed move and resize separately. When it observes a stable minimum size, it adjusts the split and can regroup a three-window layout if the existing arrangement is too small. Reconciliation watches for windows that move after placement and pauses during mouse dragging.

## Troubleshooting and limitations

| Symptom | Explanation / next step |
| --- | --- |
| A monitor stays floating | Enable its individual tray switch. New monitors start off. |
| A window refuses movement | Elevated apps may be protected by Windows privilege boundaries; application-specific constraints also apply. |
| Windows overlap | The available layout may be too small for every app's minimum size. Reduce window count or gaps, rotate a split, or float an affected window. |
| Arrow keys resize instead of typing | Exit resize mode with Escape or Ctrl + Alt + R. |
| The hint disappears | It hides when focus belongs to an unmanaged window or disabled display. |
| A dialog still tiles | Report its application and reproduction steps; custom dialogs may not expose standard owner/class metadata. |
| A shortcut conflicts | The tray shows registration failures. Check Windows/other-app shortcuts and AltGr behavior. |

No tabbed stacks, drag previews, per-virtual-desktop layout persistence, arbitrary minimum-size constraint solving, or automatic startup installation yet. Minimized/cloaked windows are removed from the active tree and may re-enter at a new position when restored. Manual mouse resizing does not update stored ratios. Forced termination or a crash cannot guarantee restoration. Application compatibility and real multi-monitor/DPI behavior need interactive testing beyond CI compilation.

## Validation and releases

The suite covers negative-coordinate geometry, gaps, insertion of newly focused windows, removal, directional resizing, rotation, swaps, independent display activation, display removal, restoration bounds, dialog exclusions, placement, cross-display focus and language fallback. Windows-specific checks cover custom window styles, restoration and resources. Both Windows targets are type-checked before publication.

The [build workflow](.github/workflows/build.yml) runs formatting, unit tests, native lint, release builds, and a restart and rollback smoke test on x64 and ARM64. A push to `main` bumps the patch version, tags `vX.Y.Z`, and publishes portable ZIPs, the executables used for in-app updates, and checksums after both architecture jobs succeed. The version-bump commit does not start a second release. Tagging `v*` still publishes that tag. To rebuild an existing release, run **Windows builds → Run workflow** with its existing `release_tag`. The workflow builds that tag, verifies the checksums, and retains the release metadata. Pull requests build only and do not publish. Successful hosted builds do not establish interactive desktop behavior on your hardware.

See [CHANGELOG.md](CHANGELOG.md), [CONTRIBUTING.md](CONTRIBUTING.md), [design notes](docs/DESIGN.md), and [release notes](docs/RELEASE_NOTES.md).

## Shared identity

CosmicTile uses the same application artwork on macOS and Windows. The macOS menu bar uses an OS-tinted template rendition; Windows embeds the color icon in the executable and notification-area icon. See the [brand guide](assets/brand/BRAND.md) and [identity board](assets/brand/brand-board.png).

## Keep awake

Toggle **Keep awake** in the menu to keep the display and computer awake while CosmicTile is running. It starts off the first time. CosmicTile remembers your choice and reapplies it whenever the app opens, including after a restart. Quitting releases the power request. To keep it off on future launches, uncheck the option. Manual locking remains available. Screen-saver locks and organization-enforced inactivity locks may still apply.
