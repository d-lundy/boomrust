# Records a changing test pattern for a few seconds with the finished program, then looks at the file:
#   pwsh tools/check-recording.ps1 <program> [-Sound] [-Microphone]
# Runs only while nobody uses the PC.
param([Parameter(Mandatory)][string]$program, [switch]$Sound, [switch]$Microphone, [int]$seconds = 4, [string]$keep)
. "$PSScriptRoot\desktop.ps1"
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Displays {
    [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(long point, uint how);
    public static uint First() => (uint)MonitorFromPoint(0, 1).ToInt64();
}
'@
$program = (Resolve-Path $program).Path
Assert-Free
$folder = Join-Path ([IO.Path]::GetTempPath()) "boomrust-video-$PID"
New-Item -ItemType Directory $folder | Out-Null
$file = "$folder\test.mp4"
try {
    [Desktop]::Cover()
    Assert-Covered
    $start = [Diagnostics.ProcessStartInfo]::new($program)
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $start.RedirectStandardOutput = $true
    # display, left, top, width, height, sound, microphone
    $order = "$([Displays]::First()) 0 0 800 600 $("$Sound".ToLower()) $("$Microphone".ToLower())"
    foreach ($one in '--record', $order, $file) { $start.ArgumentList.Add($one) }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $recorder = [Diagnostics.Process]::Start($start)
    $first = $recorder.StandardOutput.ReadLine()
    "$first after $($clock.ElapsedMilliseconds) ms"
    if ($first -ne 'started') { return }
    if ($Sound) {
        # A quiet tone of 440 Hz for one second, together with a green square.
        $wave = [IO.MemoryStream]::new()
        $write = [IO.BinaryWriter]::new($wave)
        $write.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $write.Write([int](36 + 96000)); $write.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt '))
        $write.Write([int]16); $write.Write([int16]1); $write.Write([int16]1); $write.Write([int]48000); $write.Write([int]96000); $write.Write([int16]2); $write.Write([int16]16)
        $write.Write([Text.Encoding]::ASCII.GetBytes('data')); $write.Write([int]96000)
        foreach ($n in 0..47999) { $write.Write([int16](600 * [Math]::Sin(2 * [Math]::PI * 440 * $n / 48000))) }
        $wave.Position = 0
        $player = [Media.SoundPlayer]::new($wave)
        $player.Load()
        Start-Sleep 1
        $player.Play()
        [Desktop]::Flash()
    }
    Start-Sleep $seconds
    $memory = [Desktop]::Memory($recorder.Id)
    $cpu = $recorder.TotalProcessorTime.TotalMilliseconds
    $clock.Restart()
    $recorder.StandardInput.Close()
    "$($recorder.StandardOutput.ReadToEnd().Trim()) $($clock.ElapsedMilliseconds) ms after the end"
    'memory {0:n1} MB, commit {1:n1} MB, processor time {2:n0} ms' -f $memory[0], $memory[1], $cpu
    if (-not (Test-Path $file)) { throw 'There is no file.' }
    if ($keep) { Copy-Item $file $keep }
    # Windows' own view of the file.
    $shell = New-Object -ComObject Shell.Application
    $item = $shell.Namespace($folder).ParseName('test.mp4')
    foreach ($name in 'System.Media.Duration', 'System.Video.FrameWidth', 'System.Video.FrameHeight', 'System.Video.FrameRate', 'System.Video.FourCC', 'System.Audio.ChannelCount', 'System.Audio.SampleRate') {
        "$name = $($item.ExtendedProperty($name))"
    }
    "size = $((Get-Item $file).Length) bytes"
} finally {
    [Desktop]::Uncover()
    if ($recorder -and -not $recorder.HasExited) { $recorder.Kill() }
    Remove-Item -Recurse -Force $folder
}
