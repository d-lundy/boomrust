# Opens boomrust's windows and saves a picture of each one, without the rest of the screen:
#   pwsh tools/window-pictures.ps1 <program> <folder>
# Runs only while nobody uses the PC.
param([Parameter(Mandatory)][string]$program, [Parameter(Mandatory)][string]$folder)
. "$PSScriptRoot\desktop.ps1"
Add-Type -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Private.Windows.GdiPlus, System.Private.Windows.Core, System.Runtime, System.Collections @'
using System; using System.Drawing; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Shots {
    delegate bool Each(IntPtr window, IntPtr data);
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out RECT rect);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32.dll")] static extern bool PrintWindow(IntPtr window, IntPtr dc, uint how);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    public static bool Front(IntPtr window) => GetForegroundWindow() == window;
    public static IntPtr Of(int process) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((w, d) => { GetWindowThreadProcessId(w, out var p);
            if (p == process && IsWindowVisible(w)) { found = w; return false; } return true; }, IntPtr.Zero);
        return found;
    }
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint how);
    /// Returns the size it had.
    public static int[] Resize(IntPtr window, int width, int height) {
        SetThreadDpiAwarenessContext((IntPtr)(-4));
        GetWindowRect(window, out var r);
        SetWindowPos(window, IntPtr.Zero, 0, 0, width, height, 0x16);
        return new[] { r.R - r.L, r.B - r.T };
    }
    public static string Save(IntPtr window, string path) {
        SetThreadDpiAwarenessContext((IntPtr)(-4));
        GetWindowRect(window, out var r);
        using var picture = new Bitmap(r.R - r.L, r.B - r.T);
        using (var g = Graphics.FromImage(picture)) { var dc = g.GetHdc(); PrintWindow(window, dc, 2); g.ReleaseHdc(dc); }
        picture.Save(path);
        return $"{r.R - r.L} x {r.B - r.T} at {r.L}, {r.T}";
    }
}
'@
$program = (Resolve-Path $program).Path
Assert-Free
New-Item -ItemType Directory -Force $folder | Out-Null
$data = New-Data
$test = Join-Path $data 'test.png'
$picture = [Drawing.Bitmap]::new(892, 632)
for ($y = 0; $y -lt 632; $y++) { for ($x = 0; $x -lt 892; $x++) { $picture.SetPixel($x, $y, [Pattern]::At($x, $y)) } }
$picture.Save($test); $picture.Dispose()
$app = $null
# Asks the window what lies where in its title bar. Windows does the rest by itself: dragging,
# double-click and Alt+Space for the title, the choice of layouts for the button that maximizes.
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Bar {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern IntPtr SendMessageW(IntPtr w, uint m, IntPtr a, IntPtr b);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out RECT r);
    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern bool ScreenToClient(IntPtr w, ref POINT p);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr w);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr w, int i);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    public static bool HasMenu(IntPtr w) => (GetWindowLongW(w, -16) & 0x80000) != 0;
    // Counted from the right end, in points.
    public static int At(IntPtr w, double right, double top) {
        SetThreadDpiAwarenessContext((IntPtr)(-4)); GetWindowRect(w, out var r);
        double s = GetDpiForWindow(w) / 96.0;
        int x = (int)(r.R - 8 * s - right * s), y = (int)(r.T + top * s);
        // GPUI answers for the place where the mouse was last.
        var p = new POINT { X = x, Y = y }; ScreenToClient(w, ref p);
        SendMessageW(w, 0x200, IntPtr.Zero, (IntPtr)((p.X & 0xffff) | (p.Y << 16)));
        return (int)SendMessageW(w, 0x84, IntPtr.Zero, (IntPtr)((x & 0xffff) | (y << 16)));
    }
}
'@
$kinds = @{ 1 = 'content'; 2 = 'title'; 8 = 'minimize'; 9 = 'maximize'; 20 = 'close'; 12 = 'top edge' }
function Test-Bar($window) {
    $buttons = foreach ($right in 23, 69, 115) { $kinds[[Bar]::At($window, $right, 26)] }
    $row = foreach ($step in 32..180) { $kinds[[Bar]::At($window, $step * 5, 26)] }
    $parts = ($row | Group-Object | ForEach-Object { "$($_.Name) $($_.Count)" }) -join ', '
    "  bar from the right: $($buttons -join ', '); rest: $parts; top: $($kinds[[Bar]::At($window, 300, 2)]); Alt+Space: $([Bar]::HasMenu($window))"
}

# Draws with the arrow for some seconds, as fast as the editor can follow.
function Measure-Drawing($window, $process) {
    $highest = 0; $graphics = 0
    $end = [DateTime]::Now.AddSeconds(5)
    $step = 0
    while ([DateTime]::Now -lt $end) {
        [Desktop]::Post($window, 0x201, 1, 600, 500)
        foreach ($n in 1..30) { [Desktop]::Post($window, 0x200, 1, 600 + $n * 20, 500 + ($n * 37 + $step) % 400); Start-Sleep -Milliseconds 8 }
        [Desktop]::Post($window, 0x202, 0, 1200, 900)
        $step += 60
        $highest = [Math]::Max($highest, [Desktop]::Memory($process)[0])
    }
    $counters = (Get-Counter "\GPU Process Memory(pid_${process}_*)\*" -ErrorAction SilentlyContinue).CounterSamples
    foreach ($one in $counters | Where-Object CookedValue) { '  graphics card, {0}: {1:n1} MB' -f ($one.Path -split '\\')[-1], ($one.CookedValue / 1MB) }
    '  while drawing: highest {0:n1} MB' -f $highest
    Start-Sleep 2
    '  2 s after drawing: {0:n1} MB' -f [Desktop]::Memory($process)[0]
}

function Save-Window([string]$name) {
    $end = [DateTime]::Now.AddSeconds(8)
    do {
        Start-Sleep -Milliseconds 100
        $child = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" | Where-Object Name -eq (Split-Path -Leaf $program)
        $window = if ($child) { [Shots]::Of($child[0].ProcessId) } else { [IntPtr]::Zero }
    } until ($window -ne [IntPtr]::Zero -or [DateTime]::Now -gt $end)
    if ($window -eq [IntPtr]::Zero) { throw "${name}: no window opened" }
    Start-Sleep -Milliseconds 1500
    $memory = [Desktop]::Memory($child[0].ProcessId)
    "{0}: {1}, in front: {2}, memory {3:n1} MB, commit {4:n1} MB" -f $name, [Shots]::Save($window, "$folder\$name.png"), [Shots]::Front($window), $memory[0], $memory[1]
    Test-Bar $window
    if ($name -eq 'editor') {
        $size = [Shots]::Resize($window, 1, 1) # Windows makes it as small as it may be.
        Start-Sleep -Milliseconds 700
        "  smallest: $([Shots]::Save($window, "$folder\smallest.png"))"
        $null = [Shots]::Resize($window, $size[0], $size[1])
        Start-Sleep -Milliseconds 500
        Measure-Drawing $window $child[0].ProcessId
        [Shots]::Save($window, "$folder\drawn.png") | Out-Null
        Stop-Process -Id $child[0].ProcessId # Closing would ask about the changes.
        Start-Sleep -Milliseconds 500
        return
    }
    [Desktop]::Post($window, 0x10, 0, 0, 0)
    Start-Sleep -Milliseconds 700
    if (Get-Process -Id $child[0].ProcessId -ErrorAction SilentlyContinue) { "  it did not close"; Stop-Process -Id $child[0].ProcessId }
}
try {
    $env:BOOMRUST_DATA = $data
    $app = Start-Boomrust $program $data
    Start-Sleep 1
    $memory = [Desktop]::Memory($app.Id)
    'tray: memory {0:n1} MB, commit {1:n1} MB' -f $memory[0], $memory[1]
    & $program settings | Out-Null
    Save-Window 'settings'
    & $program $test | Out-Null
    Save-Window 'editor'
    $app.Kill(); $app.WaitForExit()
    Remove-Item "$data\settings.toml"
    $app = Start-Boomrust $program $data
    Save-Window 'welcome'
} finally {
    if ($app -and -not $app.HasExited) { $app.Kill($true); $app.WaitForExit() }
    $env:BOOMRUST_DATA = $null
    if ($app) { $output = $app.StandardError.ReadToEnd(); if ($output) { "output: $output" } }
    Remove-Item -Recurse -Force $data
}
