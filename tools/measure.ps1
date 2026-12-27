# Measures boomrust on Windows: pwsh tools/measure.ps1 <program> [-Captures 15] [-Edit] [-Default] [-Idle 15]
#
# -Default measures with the settings of a new user: windows are highlighted, and the magnifier is on.
#
# With -Edit, the editor is asked for right after the selection. boomrust starts it as soon as something
# is selected, so a pause there would be a head start that is missing in the time. The editor counts only
# once its picture is there. The steps of the editor say how much of that time is boomrust's. The rest is
# Windows and the display, which shows something new only at its own pace. Another color before that, such as an empty window, is counted separately.
#
# Times are from the moment boomrust is told to capture until the middle of the display has changed,
# seen from this program. Memory is the "private working set", the number Task Manager shows, and
# the commit size, which counts memory that Windows moved to the disk too. A test pattern covers the
# screen, and it runs only while nobody uses the PC.
#
# For leaks: -Captures 100 prints the handles, the drawing objects and the memory after every 10 captures.
# They rise once with the first captures, or with the first editor, and have to stay level after that.
param([Parameter(Mandatory)][string]$program, [int]$Captures = 15, [switch]$Edit, [switch]$Default, [int]$Idle = 0, [int]$Every = 1500)
. "$PSScriptRoot\desktop.ps1"
$program = (Resolve-Path $program).Path
Assert-Free
$data = New-Data $(if ($Default) { '' } else { "highlight_windows = false`nmagnifier = false`n" })
Add-Type 'using System; using System.Runtime.InteropServices; public static class Things { [DllImport("user32.dll")] public static extern int GetGuiResources(IntPtr process, int kind); }'
function Get-Things { $app.Refresh(); 'handles {0}, drawing objects {1}, windows and icons {2}' -f $app.HandleCount, [Things]::GetGuiResources($app.Handle, 0), [Things]::GetGuiResources($app.Handle, 1) }
$steps = [Collections.Concurrent.ConcurrentQueue[string]]::new()
$app = $null
function Get-Middle($values) { $sorted = @($values | Sort-Object); $sorted[[int][Math]::Floor($sorted.Count / 2)] }
function Format-All($values) { 'median {0:n0}, worst {1:n0} (n={2})' -f (Get-Middle $values), ($values | Measure-Object -Maximum).Maximum, @($values).Count }
function Get-Far($one, $other) { [Math]::Max([Math]::Abs($one.Item3 - $other.Item3), [Math]::Max([Math]::Abs($one.Item4 - $other.Item4), [Math]::Abs($one.Item5 - $other.Item5))) }
# Whether a color can be a mix of two of the others.
function Test-Between($color, $ends) {
    foreach ($a in $ends) { foreach ($b in $ends) {
        foreach ($step in 0..32) {
            $part = $step / 32
            $mix = [pscustomobject]@{ Item3 = $a.Item3 + ($b.Item3 - $a.Item3) * $part; Item4 = $a.Item4 + ($b.Item4 - $a.Item4) * $part; Item5 = $a.Item5 + ($b.Item5 - $a.Item5) * $part }
            if ((Get-Far $color $mix) -le 10) { return $true }
        }
    } }
    $false
}
function Get-Editors { Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id)" | Where-Object ExecutablePath -eq $program }
try {
    [Desktop]::Cover($Edit)
    Assert-Covered
    if (-not [Desktop]::Shows()) { throw "The middle of the display does not show the pattern. The window there: $([Desktop]::Middle())" }
    if ($Edit -and -not [Desktop]::Leads()) { 'note: another program stays active, so its window can come forward between the capture and the editor' }
    if ($Default) {
        # The magnifier must not cover the place that is watched.
        $at = [Desktop]::Pointer(); $main = [Desktop]::Main
        if ([Math]::Abs($at.X - $main.X - $main.Width / 2) -lt 500 -and [Math]::Abs($at.Y - $main.Y - $main.Height / 2) -lt 500) { throw 'The pointer is too close to the middle of the display.' }
    }
    $wait = 3000 + $Idle * 1000
    $app = Start-Boomrust $program $data @{ BOOMRUST_BENCH = $Captures; BOOMRUST_START = $wait; BOOMRUST_EVERY = $Every; BOOMRUST_HOLD = $(if ($Edit) { 1 } else { 300 }); BOOMRUST_THEN = $(if ($Edit) { 'edit' } else { 'cancel' }) }
    $reading = Register-ObjectEvent $app ErrorDataReceived -MessageData $steps -Action { if ($EventArgs.Data) { $Event.MessageData.Enqueue($EventArgs.Data) } }
    $app.BeginErrorReadLine()
    [Desktop]::Watch()
    # The editor is a usual window, so the pattern must not stay above it. It goes down before the capture:
    # doing that only once a capture has closed would be in the time of the editor.
    if ($Edit) { [Desktop]::Raise($false) }
    Start-Sleep 2
    if ($Idle) {
        $app.Refresh(); $before = $app.TotalProcessorTime.TotalMilliseconds
        Start-Sleep $Idle
        $app.Refresh(); 'idle for {0} s: {1:n2} ms of processor time' -f $Idle, ($app.TotalProcessorTime.TotalMilliseconds - $before)
    }
    $memory = [Desktop]::Memory($app.Id)
    'memory, tray only: {0:n1} MB, commit {1:n1} MB' -f $memory[0], $memory[1]
    "before: $(Get-Things)"
    $closed = 0; $highest = 0; $early = @(); $settled = @()
    $end = [DateTime]::Now.AddMilliseconds(1500 + $Captures * $Every * 1.3 + 4000)
    while ($closed -lt $Captures -and [DateTime]::Now -lt $end) {
        $memory = [Desktop]::Memory($app.Id)
        if (-not $memory) { throw 'boomrust stopped unexpectedly' }
        $memoryNow = $memory[0]; $highest = [Math]::Max($highest, $memoryNow)
        $now = @($steps | Where-Object { $_ -match ' closed$' }).Count
        if ($now -gt $closed) {
            $closed = $now
            if ($Edit) {
                Start-Sleep -Milliseconds 800
                foreach ($editor in Get-Editors) {
                    $memory = [Desktop]::Memory($editor.ProcessId)
                    if ($memory) { $settled += $memory[0] }
                    Stop-Process -Id $editor.ProcessId -ErrorAction SilentlyContinue
                }
                # In front of all usual windows, but not above them.
                [Desktop]::Raise($true); [Desktop]::Raise($false)
            }
            if ($closed % 10 -eq 0 -and $Captures -gt 15) { 'after {0} captures: {1}, memory {2:n1} MB' -f $closed, (Get-Things), $memoryNow }
        }
        Start-Sleep -Milliseconds 10
    }
    'memory, highest during captures: {0:n1} MB' -f $highest
    foreach ($seconds in 1, 4) {
        Start-Sleep $seconds
        $memory = [Desktop]::Memory($app.Id)
        'memory after the last window closed: {0:n1} MB, commit {1:n1} MB' -f $memory[0], $memory[1]
    }
    "after:  $(Get-Things)"
    $seen = [Desktop]::Look()
    $events = foreach ($line in $steps) { if ($line -match '^(\d+) (.+)$') { [pscustomobject]@{ When = [long]$Matches[1]; What = $Matches[2] } } else { "  output: $line" | Out-Host } }
    $triggers = @($events | Where-Object What -eq 'trigger')
    $delays = foreach ($one in $triggers) {
        $shown = $seen | Where-Object { $_.Item2 -eq 'shown' -and $_.Item1 -gt $one.When -and $_.Item1 -lt $one.When + 1e9 } | Select-Object -First 1
        if ($shown) { ($shown.Item1 - $one.When) / 1e6 }
    }
    # With -Edit, each capture closes 1 ms after it opened, often before the display showed it once.
    if ($Edit) { 'trigger to visible: only without -Edit' }
    elseif ($delays) { "trigger to visible, ms: first $([int]@($delays)[0]); all $(Format-All $delays); not seen $($triggers.Count - @($delays).Count)" } else { 'no capture was seen' }
    foreach ($name in $events.What | Select-Object -Unique | Where-Object { $_ -notin 'trigger', 'closed' -and $_ -notlike 'window: *' }) {
        $since = foreach ($one in $triggers) {
            $found = $events | Where-Object { $_.What -eq $name -and $_.When -ge $one.When -and $_.When -lt $one.When + 1e9 } | Select-Object -First 1
            if ($found) { ($found.When - $one.When) / 1e6 }
        }
        if ($since) { "  trigger to '$name', ms: $(Format-All $since)" }
    }
    if ($Edit) {
        $empty = 0; $missing = 0; $unknown = @()
        $opened = foreach ($one in $events | Where-Object What -eq 'closed') {
            # The editor stays for 800 ms. Later colors come from closing it.
            $colors = @($seen | Where-Object { $_.Item1 -gt $one.When -and $_.Item1 -lt $one.When + 7.5e8 })
            # Another window, or the pattern, can come forward again after it.
            $at = $colors.Count - 1
            while ($at -ge 0 -and $colors[$at].Item2 -ne 'picture') { $at-- }
            if ($at -lt 0) { $missing++; continue }
            # Windows can fade the window in, so the picture is there once its color stays.
            $final = $colors[$at]
            while ($at -gt 0 -and (Get-Far $colors[$at - 1] $final) -le 6) { $at-- }
            ($colors[$at].Item1 - $one.When) / 1e6
            # While something fades, its colors lie between those of the pattern, the dimmed pattern and the picture.
            $ends = @($seen | Where-Object Item2 -eq 'pattern' | Select-Object -First 1) + @($seen | Where-Object Item2 -eq 'shown' | Select-Object -First 1) + $final
            $strange = @($colors[0..$at] | Where-Object { $_.Item2 -like 'other*' -and -not (Test-Between $_ $ends) })
            if ($strange) { $empty++; $unknown += $strange | ForEach-Object { "$($_.Item3),$($_.Item4),$($_.Item5) in a window of the kind $($_.Item2 -replace '^other ')" } }
        }
        # The times come in steps of this length, so many of them can be nearly equal.
        Get-CimInstance Win32_VideoController | Where-Object CurrentRefreshRate -gt 1 | ForEach-Object { 'display: {0} Hz, a new picture every {1:n1} ms' -f $_.CurrentRefreshRate, (1000 / $_.CurrentRefreshRate) }
        if ($opened) { "selection to the editor with its picture, ms: $(Format-All $opened)"; "  each: $(($opened | ForEach-Object { [int]$_ }) -join ' ')" }
        foreach ($name in $events.What | Select-Object -Unique | Where-Object { $_ -like 'window: *' }) {
            # It can start a moment before the capture closes.
            $since = foreach ($one in $events | Where-Object What -eq 'closed') {
                $found = $events | Where-Object { $_.What -eq $name -and $_.When -gt $one.When - 2e8 -and $_.When -lt $one.When + 1e9 } | Select-Object -First 1
                if ($found) { ($found.When - $one.When) / 1e6 }
            }
            if ($since) { "  selection to '$name', ms: $(Format-All $since); each: $(($since | ForEach-Object { [int]$_ }) -join ' ')" }
        }
        "  another color before the picture: $empty times; no picture: $missing times"
        $unknown | Group-Object | ForEach-Object { "    $($_.Count) times $($_.Name)" }
        if ($settled) { "memory, editor 0.8 s after opening: $(Format-All $settled) MB" }
    }
    if (-not $delays -and -not $opened) {
        "seen in the middle of the display: $(($seen | Select-Object -First 40 | ForEach-Object { "$($_.Item2) $($_.Item3),$($_.Item4),$($_.Item5)" }) -join '; ')"
    }
    if ([Desktop]::Touched()) { 'note: there was input. boomrust itself sends a key that does nothing when Windows keeps it from the front.' }
} finally {
    [Desktop]::Uncover()
    if ($app -and -not $app.HasExited) { $app.Kill($true); $app.WaitForExit() }
    if ($reading) { Unregister-Event -SourceIdentifier $reading.Name }
    Remove-Item -Recurse -Force $data
}
