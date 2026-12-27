# Helpers for the scripts that use the real desktop. Load it with: . "$PSScriptRoot\desktop.ps1"
#
# A pattern covers every display first, so nothing private can get into a picture. The scripts stop
# when another window lies above it, or when somebody touches the mouse or the keyboard.
$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies System.Private.Windows.GdiPlus, System.Private.Windows.Core, System.Windows.Forms, System.Windows.Forms.Primitives, System.Drawing.Common, System.Drawing.Primitives, System.ComponentModel.Primitives, System.Collections, System.Threading, System.Threading.Thread, System.Diagnostics.Process, System.Linq, System.Runtime, System.Runtime.InteropServices, System.Console, Microsoft.Win32.Primitives, System.Text.RegularExpressions @'
using System; using System.Collections.Generic; using System.Drawing; using System.Runtime.InteropServices;
using System.Text; using System.Threading; using System.Windows.Forms;

public class Pattern : Form {
    /// Whether it can be the active window.
    public bool Active;
    protected override bool ShowWithoutActivation => !Active;
    protected override CreateParams CreateParams { get {
        var p = base.CreateParams; p.ExStyle |= Active ? 0x88 : 0x08000088; return p; } } // no activation, tool, topmost
    // The color of a pixel, counted from the display's top left.
    public static Color At(int x, int y) {
        if (x < 900 && y < 640) return Color.FromArgb(40 + x / 10, 90 + y / 10, (x / 16 + y / 16) % 2 == 0 ? 210 : 190);
        return Color.FromArgb(200, 180, 160);
    }
    /// Makes a square at (200, 200) green.
    public bool Flash;
    protected override void OnPaintBackground(PaintEventArgs e) {}
    protected override void OnPaint(PaintEventArgs e) {
        e.Graphics.Clear(At(1000, 1000));
        using var picture = new Bitmap(900, 640);
        for (int y = 0; y < 640; y++) for (int x = 0; x < 900; x++) picture.SetPixel(x, y, At(x, y));
        e.Graphics.DrawImage(picture, new Rectangle(0, 0, 900, 640), 0, 0, 900, 640, GraphicsUnit.Pixel);
        if (Flash) e.Graphics.FillRectangle(Brushes.Lime, 200, 200, 200, 200);
    }
}

public static class Desktop {
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    [StructLayout(LayoutKind.Sequential)] struct LAST { public uint size, time; }
    [StructLayout(LayoutKind.Sequential)] struct MEMORY {
        public uint size, faults; public UIntPtr peakSet, set, a, b, c, d, pagefile, peakPagefile, commit, privateSet; public ulong shared; }
    delegate bool Each(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr data);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out RECT rect);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, [Out] char[] text, int length);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32.dll")] static extern bool GetLayeredWindowAttributes(IntPtr window, out uint key, out byte alpha, out uint flags);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr window, int index);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr window, int what, out int value, int size);
    [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LAST last);
    [DllImport("kernel32.dll")] static extern uint GetTickCount();
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint how);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point at);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, uint which);
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern void keybd_event(byte key, byte code, uint how, IntPtr more);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr window, IntPtr dc);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc, int x, int y);
    [DllImport("kernel32.dll")] static extern bool QueryPerformanceCounter(out long ticks);
    [DllImport("kernel32.dll")] static extern bool QueryPerformanceFrequency(out long each);
    [DllImport("kernel32.dll")] static extern IntPtr OpenProcess(uint access, bool inherit, int process);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("psapi.dll")] static extern bool GetProcessMemoryInfo(IntPtr process, ref MEMORY memory, uint size);
    [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr window, uint message, IntPtr what, IntPtr where);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string kind, string title);

    static readonly List<Pattern> patterns = new();
    static uint lastInput;
    public static Rectangle Main;
    public static readonly List<(long when, string what, int red, int green, int blue)> Seen = new();
    static volatile bool watching;
    // Reading a pixel makes every other program that reads the screen wait, up to 28 ms for a
    // whole display. So `Watch` pauses while boomrust does that.
    static volatile bool follows; static long lookUntil;

    static void Aware() => SetThreadDpiAwarenessContext((IntPtr)(-4));
    public static long Now() { QueryPerformanceCounter(out var t); QueryPerformanceFrequency(out var f); return (long)((Int128)t * 1000000000 / f); }
    static uint LastInput() { var l = new LAST { size = 8 }; GetLastInputInfo(ref l); return l.time; }
    public static double Idle() => (GetTickCount() - LastInput()) / 1000.0;
    // Windows counts a key that these scripts send like one from a person. So the next script finds here
    // when the last one was, and need not wait for it.
    static readonly string note = System.IO.Path.Combine(System.IO.Path.GetTempPath(), "boomrust-last-input");
    public static bool WasMine() {
        try { return System.IO.File.ReadAllText(note) == LastInput().ToString(); } catch { return false; } }
    /// Remembers that the last input so far was not a person's.
    public static void Mine() => lastInput = LastInput();
    public static bool Touched() => LastInput() != lastInput;

    /// If `active`, the pattern is the program that somebody uses, so Windows goes back to it when a window
    /// closes. Otherwise another window comes forward then.
    public static void Cover(bool active = false) {
        Mine();
        var ready = new ManualResetEvent(false);
        var thread = new Thread(() => {
            Aware();
            foreach (var screen in Screen.AllScreens) {
                var form = new Pattern { Active = active && screen.Primary, FormBorderStyle = FormBorderStyle.None, StartPosition = FormStartPosition.Manual,
                    Bounds = screen.Bounds, ShowInTaskbar = false, Text = "Test pattern", AutoScaleMode = AutoScaleMode.None };
                if (screen.Primary) Main = screen.Bounds;
                form.Show(); form.Bounds = screen.Bounds; patterns.Add(form);
            }
            var timer = new System.Windows.Forms.Timer { Interval = 300 };
            timer.Tick += (_, _) => { timer.Stop(); ready.Set(); };
            timer.Start();
            Application.Run();
        }) { IsBackground = true };
        thread.SetApartmentState(ApartmentState.STA); thread.Start(); ready.WaitOne();
        if (!active) return;
        foreach (var form in patterns) if (form.Active) form.Invoke(() => {
            if (SetForegroundWindow(form.Handle) && GetForegroundWindow() == form.Handle) return;
            // Windows allows it only to the program that got the last key. No program knows this one.
            keybd_event(0xe8, 0, 0, IntPtr.Zero); keybd_event(0xe8, 0, 2, IntPtr.Zero);
            SetForegroundWindow(form.Handle);
        });
        Thread.Sleep(300); Mine();
    }
    /// Whether the pattern is the active window.
    public static bool Leads() {
        var now = GetForegroundWindow(); var found = false;
        foreach (var form in patterns) form.Invoke(() => found |= form.Handle == now);
        return found;
    }
    public static void Raise(bool top) {
        foreach (var form in patterns) form.Invoke(() => SetWindowPos(form.Handle, (IntPtr)(top ? -1 : -2), 0, 0, 0, 0, 0x13));
    }
    public static void Flash() {
        foreach (var form in patterns) form.Invoke(() => { form.Flash = true; form.Refresh(); });
    }
    public static void Uncover() {
        watching = false;
        if (!Touched()) try { System.IO.File.WriteAllText(note, lastInput.ToString()); } catch {}
        foreach (var form in patterns) form.Invoke(form.Close);
        patterns.Clear();
    }
    /// The kinds of the windows above the pattern, except those of `except`. Never their titles.
    public static string[] Above(int except) {
        Aware();
        var mine = new HashSet<IntPtr>(); foreach (var form in patterns) form.Invoke(() => mine.Add(form.Handle));
        var found = new List<string>(); int left = mine.Count;
        EnumWindows((window, data) => {
            if (mine.Contains(window)) return --left > 0;
            if (!IsWindowVisible(window)) return true;
            DwmGetWindowAttribute(window, 14, out var cloaked, 4); if (cloaked != 0) return true;
            GetWindowRect(window, out var r); if (r.R <= r.L || r.B <= r.T) return true;
            // Lenovo's on-screen display keeps one pixel on top. That can't show anything.
            if (r.R - r.L == 1 && r.B - r.T == 1) return true;
            GetWindowThreadProcessId(window, out var process); if (process == except) return true;
            if (GetLayeredWindowAttributes(window, out var key, out var alpha, out var flags) && (flags & 2) != 0 && alpha == 0) return true;
            var name = new char[100]; int n = GetClassNameW(window, name, 100);
            found.Add($"{new string(name, 0, n)} {r.R - r.L}x{r.B - r.T}"); return true;
        }, IntPtr.Zero);
        if (left > 0) found.Add("the pattern is not there");
        return found.ToArray();
    }
    /// Lets `Watch` look only from the time boomrust has its picture, and after a capture closed.
    public static void Follow(System.Diagnostics.Process app) {
        follows = true; lookUntil = Now() + 1000000000;
        app.ErrorDataReceived += (_, e) => {
            if (e.Data == null) return;
            if (e.Data.EndsWith(" trigger")) Interlocked.Exchange(ref lookUntil, 0);
            else if (e.Data.EndsWith(" picture") || e.Data.EndsWith(" closed")) Interlocked.Exchange(ref lookUntil, Now() + 700000000);
        };
    }
    /// Notes every new color in the middle of the main display. "picture" is a color that the pattern has
    /// only in its top left corner, so there it can only come from a picture of that corner.
    public static void Watch() {
        watching = true; var ready = new ManualResetEvent(false);
        new Thread(() => {
            Aware(); var dc = GetDC(IntPtr.Zero); uint before = 0xffffffff; ready.Set();
            int x = Main.Width / 2, y = Main.Height / 2; var usual = Pattern.At(x, y);
            static bool Near(int a, int b, int most) => Math.Abs(a - b) <= most;
            while (watching) {
                if (follows && Now() > Interlocked.Read(ref lookUntil)) { Thread.Sleep(1); continue; }
                uint c = GetPixel(dc, Main.X + x, Main.Y + y);
                if (c == before) { Thread.Sleep(0); continue; }
                int red = (int)(c & 255), green = (int)(c >> 8 & 255), blue = (int)(c >> 16 & 255);
                string now = red == usual.R && green == usual.G && blue == usual.B ? "pattern"
                    : Near(red, usual.R * 3 / 5, 3) && Near(green, usual.G * 3 / 5, 3) && Near(blue, usual.B * 3 / 5, 3) ? "shown"
                    // The same with the color of a highlighted window over it.
                    : Near(red, 106, 3) && Near(green, 111, 3) && Near(blue, 129, 3) ? "shown"
                    : red is >= 37 and <= 133 && green is >= 87 and <= 157 && blue is >= 187 and <= 213 ? "picture" : "other";
                long when = Now();
                if (now == "other") now += " " + Middle();
                lock (Seen) Seen.Add((when, now, red, green, blue)); before = c;
                Thread.Sleep(0);
            }
        }) { IsBackground = true, Priority = ThreadPriority.AboveNormal }.Start();
        ready.WaitOne();
    }
    public static (long, string, int, int, int)[] Look() { lock (Seen) return Seen.ToArray(); }
    /// Memory that only this process uses and that is in real memory, and all it asked for. In MB.
    public static double[] Memory(int process) {
        var handle = OpenProcess(0x1000, false, process);
        if (handle == IntPtr.Zero) return null;
        var m = new MEMORY { size = (uint)Marshal.SizeOf<MEMORY>() };
        bool well = GetProcessMemoryInfo(handle, ref m, m.size); CloseHandle(handle);
        return well ? new[] { m.privateSet.ToUInt64() / 1048576.0, m.commit.ToUInt64() / 1048576.0 } : null;
    }
    /// The kind of the window in the middle of the main display. Never its title.
    public static string Middle() {
        Aware(); var name = new char[100];
        var window = GetAncestor(WindowFromPoint(new Point(Main.X + Main.Width / 2, Main.Y + Main.Height / 2)), 2);
        return new string(name, 0, GetClassNameW(window, name, 100));
    }
    /// Whether the middle of the main display shows the pattern. `Above` can't see some windows of Windows
    /// itself, such as its setup pages.
    public static bool Shows() {
        Aware(); int x = Main.Width / 2, y = Main.Height / 2; var c = Pattern.At(x, y); var dc = GetDC(IntPtr.Zero);
        var now = GetPixel(dc, Main.X + x, Main.Y + y); ReleaseDC(IntPtr.Zero, dc);
        return now == (uint)(c.R | c.G << 8 | c.B << 16);
    }
    public static Point Pointer() { Aware(); return Cursor.Position; }
    public static IntPtr Find(string kind) => FindWindowW(kind, null);
    /// Sends a message to a window. The real mouse and keyboard stay as they are.
    public static void Post(IntPtr window, uint message, int what, int x, int y) =>
        PostMessageW(window, message, (IntPtr)what, (IntPtr)((x & 0xffff) | (y << 16)));
}
'@

function Assert-Free([double]$idle = 60) {
    if (Get-Process LogonUI -ErrorAction SilentlyContinue) { throw 'The PC is locked.' }
    $wait = $idle - [Desktop]::Idle()
    if ($wait -gt 0 -and -not [Desktop]::WasMine()) { throw "Somebody uses this PC now, or boomrust has just sent a key itself. Nothing was done. Try again in $([int][Math]::Ceiling($wait)) s." }
}

function Assert-Covered([int]$except = 0) {
    $above = [Desktop]::Above($except)
    if ($above) { throw "The pattern does not cover everything: $($above -join ', ')" }
    if ([Desktop]::Touched()) { throw 'Somebody touched the mouse or the keyboard.' }
}

# A data folder of its own, with a shortcut that nobody else has.
function New-Data([string]$more = '') {
    $data = Join-Path ([IO.Path]::GetTempPath()) "boomrust-check-$PID"
    New-Item -ItemType Directory $data | Out-Null
    Set-Content "$data\settings.toml" "shortcut = `"ctrl+alt+shift+f19`"`n$more"
    $data
}

function Start-Boomrust([string]$program, [string]$data, [hashtable]$more = @{}, [string[]]$arguments = @()) {
    $start = [Diagnostics.ProcessStartInfo]::new($program)
    $start.UseShellExecute = $false
    $start.RedirectStandardError = $true
    $start.Environment['BOOMRUST_DATA'] = $data
    foreach ($name in $more.Keys) { $start.Environment[$name] = "$($more[$name])" }
    foreach ($argument in $arguments) { $start.ArgumentList.Add($argument) }
    $process = [Diagnostics.Process]::Start($start)
    if ($more.ContainsKey('BOOMRUST_BENCH') -and -not $env:BOOMRUST_WATCH_ALL) { [Desktop]::Follow($process) }
    $process
}
