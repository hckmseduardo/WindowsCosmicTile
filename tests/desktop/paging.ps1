param(
    [Parameter(Mandatory)][string] $Executable,
    [switch] $SingleDisplaySmoke
)

$ErrorActionPreference = 'Stop'
if (-not [Environment]::UserInteractive -or (Get-Process -Id $PID).SessionId -eq 0) {
    throw 'Start the runner interactively with run.cmd in an unlocked test desktop.'
}
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

public static class PagingDesktop {
    [StructLayout(LayoutKind.Sequential)]
    public struct Rect { public int Left, Top, Right, Bottom; }

    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string className, string title);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr window,
        System.Text.StringBuilder name, int capacity);
    [DllImport("user32.dll")] public static extern IntPtr GetLastActivePopup(IntPtr window);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out Rect rect);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
    [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
    [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr window, int command);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr window, int x, int y, int w, int h, bool repaint);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr window, uint message, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
    [DllImport("user32.dll")] public static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] public static extern bool GetUserObjectInformation(IntPtr handle,
        int index, System.Text.StringBuilder buffer, uint size, out uint needed);
}
'@
[void][PagingDesktop]::SetProcessDpiAwarenessContext([IntPtr](-4))
Add-Type -AssemblyName System.Windows.Forms

$desktop = [PagingDesktop]::OpenInputDesktop(0, $false, 1)
if ($desktop -eq [IntPtr]::Zero) { throw 'The input desktop is unavailable or locked.' }
try {
    $desktopName = [Text.StringBuilder]::new(64)
    [uint32]$needed = 0
    if (-not [PagingDesktop]::GetUserObjectInformation($desktop, 2, $desktopName, 128, [ref]$needed) -or
        $desktopName.ToString() -ne 'Default') { throw 'The default desktop must be active and unlocked.' }
} finally {
    [void][PagingDesktop]::CloseDesktop($desktop)
}

$screens = @([Windows.Forms.Screen]::AllScreens | Sort-Object Primary -Descending)
$minimum = if ($SingleDisplaySmoke) { 1 } else { 2 }
if ($screens.Count -ne $minimum) { throw "Expected $minimum extended displays, got $($screens.Count)." }
if ($screens[0].WorkingArea.Width -lt 1440 -or $screens[0].WorkingArea.Height -lt 850) {
    throw 'The primary work area must be at least 1440 x 850.'
}
if (Get-Process WindowsCosmicTile, notepad, mspaint, charmap -ErrorAction SilentlyContinue) {
    throw 'Close CosmicTile, Notepad, Paint and Character Map before running on the test account.'
}
Write-Output "Windows $([Environment]::OSVersion.Version), $([Runtime.InteropServices.RuntimeInformation]::OSArchitecture)"
foreach ($screen in $screens) { Write-Output "Display $($screen.Bounds) / work area $($screen.WorkingArea)" }
if ($SingleDisplaySmoke) { Write-Output 'Single-display smoke run. Secondary scenarios are skipped.' }

function Wait-Desktop($Description, [scriptblock]$Condition) {
    $deadline = (Get-Date).AddSeconds(10)
    do {
        $result = & $Condition
        if ($result) { return $result }
        Start-Sleep -Milliseconds 150
    } while ((Get-Date) -lt $deadline)
    throw "Timed out: $Description"
}

function Get-Frame([IntPtr]$Window) {
    $rect = [PagingDesktop+Rect]::new()
    if (-not [PagingDesktop]::GetWindowRect($Window, [ref]$rect)) { throw "Cannot read window bounds: $Window" }
    return $rect
}

function Get-FrameKey([IntPtr]$Window) {
    $rect = Get-Frame $Window
    return "$($rect.Left),$($rect.Top),$($rect.Right),$($rect.Bottom)"
}

function Test-Shown([IntPtr]$Window) {
    return [PagingDesktop]::IsWindowVisible($Window) -and -not [PagingDesktop]::IsIconic($Window)
}

function Select-Window([IntPtr]$Window) {
    if ([PagingDesktop]::IsIconic($Window) -or [PagingDesktop]::IsZoomed($Window)) {
        [void][PagingDesktop]::ShowWindowAsync($Window, 9)
        $null = Wait-Desktop 'restore requested window' { Test-Shown $Window }
    }
    [void][PagingDesktop]::SetForegroundWindow($Window)
    if ([PagingDesktop]::GetForegroundWindow() -ne $Window) {
        $rect = Get-Frame $Window
        [void][PagingDesktop]::SetCursorPos($rect.Left + 130, $rect.Top + 15)
        [PagingDesktop]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero)
        [PagingDesktop]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero)
    }
    $null = Wait-Desktop 'visible foreground on selected window' {
        [PagingDesktop]::GetForegroundWindow() -eq $Window -and (Test-Shown $Window)
    }
}

function Send-Keys([string]$Keys) {
    [Windows.Forms.SendKeys]::SendWait($Keys)
}

function Place-Window([IntPtr]$Window, $Screen) {
    $area = $Screen.WorkingArea
    if (-not [PagingDesktop]::MoveWindow($Window, $area.Left + 100, $area.Top + 100, 670, 440, $true)) {
        throw 'Cannot place the test window on its starting display.'
    }
}

function Get-Window([Diagnostics.Process]$Process) {
    return Wait-Desktop 'real application window' {
        $Process.Refresh()
        if ($Process.HasExited) { throw 'The application reused another process. Use classic multi-window system apps.' }
        if ($Process.MainWindowHandle -ne [IntPtr]::Zero) { $Process.MainWindowHandle }
    }
}

function Get-VisibleNotepads {
    $windows | Where-Object { Test-Shown $_ }
}

function Assert-Page([int]$Count, [string]$Scenario, [IntPtr]$Expected = [IntPtr]::Zero) {
    $null = Wait-Desktop $Scenario {
        $focus = [PagingDesktop]::GetForegroundWindow()
        $visible = @(Get-VisibleNotepads)
        $visible.Count -eq $Count -and $focus -in $visible -and
            ($Expected -eq [IntPtr]::Zero -or $focus -eq $Expected)
    }
    Start-Sleep -Milliseconds 550
    $visible = @(Get-VisibleNotepads)
    $focus = [PagingDesktop]::GetForegroundWindow()
    if ($visible.Count -ne $Count -or $focus -notin $visible -or
        ($Expected -ne [IntPtr]::Zero -and $focus -ne $Expected)) {
        throw "Page or keyboard focus changed after settling: $Scenario"
    }
    Write-Output "PASS $Scenario ($Count Notepad windows, visible foreground)"
}

$work = Join-Path ([IO.Path]::GetTempPath()) "cosmictile-paging-$PID"
$settings = New-Item -ItemType Directory -Force (Join-Path $work 'profile/WindowsCosmicTile')
'auto_updates=false' | Set-Content (Join-Path $settings.FullName 'settings.conf')
$windows = [Collections.Generic.List[IntPtr]]::new()
$processes = [Collections.Generic.List[Diagnostics.Process]]::new()
$focusFailure = $null
$tiler = $null
$controller = [IntPtr]::Zero
$original = [IntPtr]::Zero
try {
    $appData = $env:APPDATA
    try {
        $env:APPDATA = Join-Path $work 'profile'
        $tiler = Start-Process -FilePath $Executable -PassThru
    } finally { $env:APPDATA = $appData }
    $controller = Wait-Desktop 'CosmicTile controller started' {
        if ($tiler.HasExited) { throw 'CosmicTile exited before starting the suite.' }
        $handle = [PagingDesktop]::FindWindow('WindowsCosmicTile.Controller', 'WindowsCosmicTile')
        if ($handle -ne [IntPtr]::Zero) { $handle }
    }

    for ($index = 1; $index -le 9; $index++) {
        $document = Join-Path $work "Paging-$index.txt"
        'CosmicTile desktop test' | Set-Content $document
        $notepad = Start-Process notepad.exe -ArgumentList ('"{0}"' -f $document) -PassThru
        $processes.Add($notepad)
        $window = Get-Window $notepad
        $windows.Add($window)
        if ($index -eq 1) {
            Select-Window $window
            Place-Window $window $screens[0]
            $original = $window
            $originalFrame = Get-FrameKey $window
            Send-Keys '^%t'
            $null = Wait-Desktop 'first window tiled' { (Get-FrameKey $window) -ne $originalFrame }
        }
        Assert-Page ((($index - 1) % 4) + 1) "foreground after opening window $index" $window
    }

    Send-Keys '^%{PGDN}'
    Assert-Page 4 'page wraps to first'
    $firstFrames = @{}
    foreach ($window in @(Get-VisibleNotepads)) { $firstFrames[$window] = Get-FrameKey $window }
    Send-Keys '^%{PGDN}'
    Assert-Page 4 'page advances to second'
    if (@(Get-VisibleNotepads | Where-Object { $firstFrames.ContainsKey($_) }).Count) {
        throw 'The first and second pages show some of the same windows.'
    }
    Send-Keys '^%{PGDN}'
    Assert-Page 1 'page advances to third' $windows[8]
    Send-Keys '^%{PGUP}'
    Assert-Page 4 'previous page'
    Send-Keys '^%{PGUP}'
    Assert-Page 4 'return to first page'
    $null = Wait-Desktop 'first page returns to its original tile frames' {
        $different = @($firstFrames.Keys | Where-Object {
            -not (Test-Shown $_) -or (Get-FrameKey $_) -ne $firstFrames[$_]
        })
        $different.Count -eq 0
    }
    Write-Output 'PASS first page retains its layout'

    Send-Keys '^%{PGDN}'
    Assert-Page 4 'advance from first to second page again'
    Send-Keys '^%{PGDN}'
    Assert-Page 1 'return to the last page before testing floating windows' $windows[8]
    Send-Keys '^o'
    $dialog = Wait-Desktop 'open Notepad file dialog' {
        $popup = [PagingDesktop]::GetLastActivePopup($windows[8])
        if ($popup -ne $windows[8] -and (Test-Shown $popup)) { $popup }
    }
    Start-Sleep -Milliseconds 600
    if (-not (Test-Shown $dialog) -or @(Get-VisibleNotepads).Count -ne 1) {
        throw 'The Notepad Open dialog changed the visible page.'
    }
    Write-Output 'PASS Notepad Open dialog stays floating'
    Send-Keys '{ESC}'
    Assert-Page 1 'focus after dismissing the Open dialog' $windows[8]

    $characterMap = Start-Process charmap.exe -PassThru
    $processes.Add($characterMap)
    $fixed = Get-Window $characterMap
    $fixedFrame = Get-FrameKey $fixed
    Select-Window $fixed
    Start-Sleep -Milliseconds 750
    if (-not (Test-Shown $fixed) -or @(Get-VisibleNotepads).Count -ne 1 -or
        (Get-FrameKey $fixed) -ne $fixedFrame) { throw 'Character Map did not remain floating.' }
    [void][PagingDesktop]::PostMessage($fixed, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    $null = Wait-Desktop 'Character Map closed' { -not (Test-Shown $fixed) }
    Write-Output 'PASS Character Map stays floating'

    Select-Window $windows[8]
    if (-not $SingleDisplaySmoke) {
        # Move to the disabled second display, tile a real Paint window there, then transfer back.
        Send-Keys '^%m'
        $null = Wait-Desktop 'transfer to display with tiling off' {
            (Test-Shown $windows[8]) -and
                [Windows.Forms.Screen]::FromHandle($windows[8]).DeviceName -eq $screens[1].DeviceName
        }
        Write-Output 'PASS transfer to display with tiling off'
        $paint = Start-Process mspaint.exe -PassThru
        $processes.Add($paint)
        $paintWindow = Get-Window $paint
        Select-Window $paintWindow
        Place-Window $paintWindow $screens[1]
        $paintBefore = Get-FrameKey $paintWindow
        Send-Keys '^%t'
        $secondDisplayWindows = @($paintWindow, $windows[8])
        $null = Wait-Desktop 'second display tiling' {
            (Get-FrameKey $paintWindow) -ne $paintBefore -and
                @($secondDisplayWindows | Where-Object {
                    (Test-Shown $_) -and [Windows.Forms.Screen]::FromHandle($_).DeviceName -eq $screens[1].DeviceName
                }).Count -eq 2
        }
        # Let the second layout settle before measuring it or turning a page elsewhere.
        Start-Sleep -Milliseconds 2000
        $secondaryFrames = @{}
        foreach ($window in $secondDisplayWindows) { $secondaryFrames[$window] = Get-FrameKey $window }
        $primaryBefore = @(Get-VisibleNotepads | Where-Object { $_ -ne $windows[8] })
        if ($primaryBefore.Count -ne 4) { throw 'Expected four Notepad windows on the first display.' }
        Select-Window $primaryBefore[0]
        Send-Keys '^%{PGDN}'
        $null = Wait-Desktop 'first display changes pages independently' {
            $primaryAfter = @(Get-VisibleNotepads | Where-Object { $_ -ne $windows[8] })
            $primaryAfter.Count -eq 4 -and [PagingDesktop]::GetForegroundWindow() -in $primaryAfter -and
                @($primaryAfter | Where-Object { $_ -in $primaryBefore }).Count -eq 0
        }
        Start-Sleep -Milliseconds 550
        foreach ($window in $secondDisplayWindows) {
            $frame = Get-FrameKey $window
            if (-not (Test-Shown $window) -or $frame -ne $secondaryFrames[$window]) {
                throw "Paging on the first display changed a window on the second display ($($secondaryFrames[$window]) to $frame)."
            }
        }
        Write-Output 'PASS paging leaves the other display unchanged'
        Select-Window $windows[8]
        Send-Keys '^%m'
        $null = Wait-Desktop 'transfer back to the first display with focus' {
            (Test-Shown $windows[8]) -and [PagingDesktop]::GetForegroundWindow() -eq $windows[8] -and
                [Windows.Forms.Screen]::FromHandle($windows[8]).DeviceName -eq $screens[0].DeviceName
        }
        Assert-Page 1 'transfer back activates the destination page' $windows[8]
        # Leave only Notepad as a focus candidate for the last-tile close check.
        [void][PagingDesktop]::PostMessage($paintWindow, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
        $null = Wait-Desktop 'Paint closed' { -not (Test-Shown $paintWindow) }
        Select-Window $windows[8]
    }
    Send-Keys '%{F4}'
    $null = Wait-Desktop 'close ninth window' { -not [PagingDesktop]::IsWindowVisible($windows[8]) }
    try {
        Assert-Page 4 'focus returns to a visible tile after closing last window on its page'
    } catch {
        $foreground = [PagingDesktop]::GetForegroundWindow()
        $class = [Text.StringBuilder]::new(256)
        [void][PagingDesktop]::GetClassName($foreground, $class, $class.Capacity)
        $visible = @(Get-VisibleNotepads)
        $focusFailure = "Closing the last tile left $($visible.Count) Notepad windows visible and foreground class '$class'."
        Write-Output "FAIL $focusFailure"
        if (-not $visible.Count) { throw }
        Select-Window $visible[0]
    }

    $toMinimize = [PagingDesktop]::GetForegroundWindow()
    if ($toMinimize -eq $original) { $toMinimize = @(Get-VisibleNotepads | Where-Object { $_ -ne $original })[0] }
    [void][PagingDesktop]::ShowWindowAsync($toMinimize, 6)
    $null = Wait-Desktop 'user minimize' { [PagingDesktop]::IsIconic($toMinimize) }
    # The primary monitor may now be on either remaining page. Disable every active display.
    if ($SingleDisplaySmoke) { Send-Keys '^%t' } else { Send-Keys '^%+t' }
    $null = Wait-Desktop 'restore original frame and parked windows' {
        (Get-FrameKey $original) -eq $originalFrame -and @(Get-VisibleNotepads).Count -eq 7
    }
    if (-not [PagingDesktop]::IsIconic($toMinimize)) { throw 'Manual minimization was undone.' }
    Write-Output 'PASS disabling tiling restores parked windows and their placement'

    Select-Window $original
    Send-Keys '^%t'
    Assert-Page 4 'tile restored windows before normal quit' $original
    [void][PagingDesktop]::PostMessage($controller, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
    $null = Wait-Desktop 'normal quit restores window placement and visibility' {
        $tiler.HasExited -and (Get-FrameKey $original) -eq $originalFrame -and
            @(Get-VisibleNotepads).Count -eq 7 -and [PagingDesktop]::IsIconic($toMinimize)
    }
    Write-Output 'PASS normal quit restores placement and preserves manual minimization'
    if ($focusFailure) { throw $focusFailure }
} finally {
    if ($tiler -and -not $tiler.HasExited) {
        if ($controller -ne [IntPtr]::Zero) {
            [void][PagingDesktop]::PostMessage($controller, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
        }
        if (-not $tiler.WaitForExit(3000)) { $tiler.Kill() }
    }
    foreach ($process in $processes) {
        if (-not $process.HasExited -and $process.CloseMainWindow()) {
            $null = $process.WaitForExit(1500)
        }
    }
}
