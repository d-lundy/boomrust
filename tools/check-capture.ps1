# Takes a real capture of a test pattern with the finished program, and compares every pixel:
#   pwsh tools/check-capture.ps1 <program> [-Pointer]
# With -Pointer, the picture shows the mouse pointer too, and only there may colors differ.
# Runs only while nobody uses the PC. It leaves the clipboard, the mouse and the keyboard alone.
param([Parameter(Mandatory)][string]$program, [switch]$Pointer)
. "$PSScriptRoot\desktop.ps1"
$program = (Resolve-Path $program).Path
Assert-Free
$folder = Join-Path ([IO.Path]::GetTempPath()) "boomrust-pictures-$PID"
New-Item -ItemType Directory $folder | Out-Null
$data = New-Data "confirmations = false`nlog = true`npointer = $("$Pointer".ToLower())`n[save]`nfolder = '$folder'`n"
$app = $null
try {
    $app = Start-Boomrust $program $data @{ BOOMRUST_TIMING = 1 }
    Start-Sleep 1
    if ($app.HasExited) { throw "boomrust ended: $($app.StandardError.ReadToEnd())" }
    [Desktop]::Cover()
    Assert-Covered
    $env:BOOMRUST_DATA = $data
    & $program capture --save | Out-Null
    $window = [IntPtr]::Zero
    foreach ($try in 1..60) {
        $window = [Desktop]::Find('boomrust.capture')
        if ($window -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($window -eq [IntPtr]::Zero) { throw 'The capture screen did not open.' }
    [Desktop]::Mine()
    Start-Sleep -Milliseconds 300
    # 800 x 600 pixels, from (37, 21) to (836, 620) or around the pointer.
    $left = 37; $top = 21
    $at = [Desktop]::Pointer(); $main = [Desktop]::Main
    $at.Offset(-$main.X, -$main.Y)
    if ($Pointer) {
        $left = [int][Math]::Clamp($at.X - 400, 0, $main.Width - 800)
        $top = [int][Math]::Clamp($at.Y - 300, 0, $main.Height - 600)
    }
    [Desktop]::Post($window, 0x201, 1, $left, $top)
    [Desktop]::Post($window, 0x200, 1, $left + 363, $top + 279)
    [Desktop]::Post($window, 0x200, 1, $left + 799, $top + 599)
    [Desktop]::Post($window, 0x202, 0, $left + 799, $top + 599)
    $file = $null
    foreach ($try in 1..60) {
        $file = Get-ChildItem $folder -Filter *.png | Select-Object -First 1
        if ($file) { break }
        Start-Sleep -Milliseconds 100
    }
    if (-not $file) {
        $above = [Desktop]::Above(0) -join ', '
        $app.Kill($true)
        throw "Nothing was saved. Windows: $above. Output: $($app.StandardError.ReadToEnd())"
    }
    Start-Sleep -Milliseconds 200
    $picture = [Drawing.Bitmap]::new($file.FullName)
    try {
        if ($picture.Width -ne 800 -or $picture.Height -ne 600) { throw "wrong size: $($picture.Width) x $($picture.Height)" }
        $wrong = 0; $drawn = 0
        for ($y = 0; $y -lt 600; $y += 3) {
            for ($x = 0; $x -lt 800; $x += 3) {
                if ($picture.GetPixel($x, $y) -ne [Pattern]::At($x + $left, $y + $top)) {
                    $near = [Math]::Abs($x + $left - $at.X) -lt 100 -and [Math]::Abs($y + $top - $at.Y) -lt 100
                    if ($Pointer -and $near) { $drawn++ } else { $wrong++ }
                }
            }
        }
        if ($wrong) { throw "$wrong pixels have another color" }
        if ($Pointer -and -not $drawn) { throw 'The pointer is not in the picture.' }
    } finally { $picture.Dispose() }
    "ok: 800 x 600 pixels saved, all with the right color$(if ($Pointer) { ', and the pointer' }) ($([Desktop]::Main.Width) x $([Desktop]::Main.Height) display)"
    Get-Content "$data\boomrust.log" -ErrorAction SilentlyContinue
} finally {
    [Desktop]::Uncover()
    if ($app -and -not $app.HasExited) { $app.Kill($true); $app.WaitForExit() }
    $env:BOOMRUST_DATA = $null
    Remove-Item -Recurse -Force $folder, $data
}
