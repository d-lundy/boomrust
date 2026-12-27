# Uses the finished program with real key presses, over a test pattern:
#   pwsh tools/check-keys.ps1 <program> [<folder for a picture of the menu>]
# The default shortcut opens the capture screen. A selection is then saved, pinned and recorded.
# Runs only while nobody uses the PC. The clipboard and the mouse stay as they are.
param([Parameter(Mandatory)][string]$program, [string]$pictures)
. "$PSScriptRoot\desktop.ps1"
Add-Type @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Keys {
    [StructLayout(LayoutKind.Explicit, Size = 40)] struct INPUT { [FieldOffset(0)] public uint type; [FieldOffset(8)] public ushort key; [FieldOffset(12)] public uint flags; }
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll")] static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out RECT rect);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool RegisterHotKey(IntPtr window, int id, uint held, uint key);
    [DllImport("user32.dll")] static extern bool UnregisterHotKey(IntPtr window, int id);
    // Ctrl+Shift+X, given back at once.
    public static bool IsFree() => RegisterHotKey(IntPtr.Zero, 1, 6, 0x58) && UnregisterHotKey(IntPtr.Zero, 1);
    static void One(ushort key, bool up) {
        var one = new INPUT { type = 1, key = key, flags = up ? 2u : 0 };
        if (SendInput(1, new[] { one }, 40) != 1) throw new Exception("Windows does not take the key");
        Thread.Sleep(15);
    }
    public static void Press(params ushort[] keys) {
        foreach (var key in keys) One(key, false);
        for (int n = keys.Length - 1; n >= 0; n--) One(keys[n], true);
    }
}
'@
$program = (Resolve-Path $program).Path
Assert-Free
if (-not [Keys]::IsFree()) { throw 'Another program has Ctrl+Shift+X, maybe a boomrust that runs. Close it and try again. Nothing was done.' }
$folder = Join-Path ([IO.Path]::GetTempPath()) "boomrust-keys-$PID"
New-Item -ItemType Directory $folder | Out-Null
$data = New-Data "confirmations = false`n[save]`nfolder = '$folder'`n"
# Without a shortcut in the file, boomrust takes its default.
(Get-Content "$data\settings.toml") -notmatch '^shortcut = ' | Set-Content "$data\settings.toml"
$none = [IntPtr]::Zero
function Wait-For([scriptblock]$what, [int]$tenths = 40) { foreach ($try in 1..$tenths) { $found = & $what; if ($found) { return $found }; Start-Sleep -Milliseconds 100 } }
function Assert($well, [string]$what) { if ($well) { "ok: $what" } else { throw "FAILED: $what. Windows: $([Desktop]::Above(0) -join ', ')" } }
function Select-Area {
    [Keys]::Press(0x11, 0x10, 0x58) # Ctrl+Shift+X
    $window = Wait-For { $one = [Desktop]::Find('boomrust.capture'); if ($one -ne $none) { $one } }
    if (-not $window) { throw 'FAILED: the shortcut did not open the capture screen' }
    Start-Sleep -Milliseconds 250
    if ([Keys]::GetForegroundWindow() -ne $window) { throw 'FAILED: the capture screen does not get the keys' }
    [Desktop]::Post($window, 0x201, 1, 40, 40)
    [Desktop]::Post($window, 0x200, 1, 300, 300)
    [Desktop]::Post($window, 0x200, 1, 439, 339)
    [Desktop]::Post($window, 0x202, 0, 439, 339)
    Start-Sleep -Milliseconds 250
}
$app = $null
try {
    $app = Start-Boomrust $program $data
    Start-Sleep 1
    if ($app.HasExited) { throw "boomrust ended: $($app.StandardError.ReadToEnd())" }
    [Desktop]::Cover()
    Assert-Covered
    Select-Area
    'ok: Ctrl+Shift+X opens the capture screen, in front'
    [Keys]::Press(0x11, 0x53) # Ctrl+S
    $file = Wait-For { Get-ChildItem $folder -Filter *.png }
    Assert $file 'Ctrl+S saves without a question'
    Assert ([Desktop]::Find('boomrust.capture') -eq $none) 'and closes the capture screen'

    Select-Area
    [Keys]::Press(0x1B)
    Assert (Wait-For { [Desktop]::Find('boomrust.capture') -eq $none }) 'Esc cancels'

    Select-Area
    [Keys]::Press(0x11, 0x50) # Ctrl+P
    $pin = Wait-For { $one = [Desktop]::Find('boomrust.pin'); if ($one -ne $none) { $one } }
    Assert $pin 'Ctrl+P pins'
    $null = [Keys]::SetThreadDpiAwarenessContext(-4)
    $at = [Keys+RECT]::new()
    $null = [Keys]::GetWindowRect($pin, [ref]$at)
    "    the pin is at $($at.L), $($at.T) and $($at.R - $at.L) x $($at.B - $at.T)"
    [Desktop]::Post($pin, 0x10, 0, 0, 0)
    Assert (Wait-For { [Desktop]::Find('boomrust.pin') -eq $none }) 'a pin closes'

    Select-Area
    [Keys]::Press(0x11, 0x52) # Ctrl+R
    $recorder = Wait-For { Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" | Where-Object CommandLine -match '--record' }
    Assert $recorder 'Ctrl+R records, in a process of its own'
    Start-Sleep 3
    '    memory while recording: {0:n1} MB in the taskbar process, {1:n1} MB in the recorder' -f [Desktop]::Memory($app.Id)[0], [Desktop]::Memory($recorder.ProcessId)[0]
    [Keys]::Press(0x11, 0x10, 0x58)
    $video = Wait-For { Get-ChildItem $folder -Filter *.mp4 | Where-Object Length }
    Assert $video "the shortcut stops the recording and it is saved ($($video.Length) bytes)"
    Assert (Wait-For { -not (Get-Process -Id $recorder.ProcessId -ErrorAction SilentlyContinue) }) 'the recorder ends'
    Assert ([Desktop]::Find('boomrust.capture') -eq $none) 'and no new capture starts'

    # The menu, as after a click on the icon.
    [Desktop]::Post([Desktop]::Find('boomrust.events'), 0x8001, (1400 -bor (900 -shl 16)), 0x7B, 1) # WM_CONTEXTMENU of icon 1
    $menu = Wait-For { $one = [Desktop]::Find('#32768'); if ($one -ne $none) { $one } }
    Assert $menu 'a click on the icon opens the menu'
    Start-Sleep -Milliseconds 400
    if ($pictures) {
        $null = [Keys]::GetWindowRect($menu, [ref]$at)
        $picture = [Drawing.Bitmap]::new($at.R - $at.L, $at.B - $at.T)
        $draw = [Drawing.Graphics]::FromImage($picture)
        $draw.CopyFromScreen($at.L, $at.T, 0, 0, $picture.Size)
        $picture.Save("$pictures\menu.png")
        $draw.Dispose(); $picture.Dispose()
    }
    # Simulated keys don't reach menus, not even in a tiny program without boomrust.
    [Desktop]::Post([Desktop]::Find('boomrust.events'), 0x1F, 0, 0, 0) # WM_CANCELMODE
    Assert (Wait-For { [Desktop]::Find('#32768') -eq $none }) 'the menu closes'
    Assert (-not $app.HasExited) 'boomrust still runs'
} finally {
    [Desktop]::Uncover()
    if ($app -and -not $app.HasExited) { $app.Kill($true); $app.WaitForExit() }
    Remove-Item -Recurse -Force $folder, $data
}
