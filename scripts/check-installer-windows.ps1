# Installs boomrust, turns on "Start at login" in the real Settings window, updates it while it runs,
# puts the other version over it, uninstalls, and checks that nothing stays:
#   pwsh scripts/check-installer-windows.ps1 <first setup> [<second setup>]
# With -Newer <version>, the first setup must be one that finds this version when it looks for updates
# (built with BOOMRUST_UPDATE_PAGE and BOOMRUST_UPDATE_KEY). Then boomrust also updates itself.
# It stops at once if boomrust is installed already or has settings, and runs only while nobody uses the PC.
param([Parameter(Mandatory)][string]$first, [string]$second, [string]$Newer)
. "$PSScriptRoot\..\tools\desktop.ps1"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$folder = "$env:LOCALAPPDATA\Programs\boomrust"
$data = "$env:LOCALAPPDATA\boomrust"
$program = "$folder\boomrust.exe"
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$uninstall = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\{DCB84A67-51F0-4D03-834E-B542AD8B41A3}_is1'
$paths = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\App Paths\boomrust.exe'
$link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\boomrust.lnk"
function Get-Login { (Get-ItemProperty $run).boomrust }
function Get-App { Get-Process boomrust -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $program } }
function Get-Tray { Get-CimInstance Win32_Process -Filter "Name='boomrust.exe'" | Where-Object { $_.ExecutablePath -eq $program -and $_.CommandLine -notmatch '--window' } }
function Assert([bool]$well, [string]$what) { if ($well) { "ok: $what" } else { throw "FAILED: $what" } }
# `Start-Process -Wait` would also wait for boomrust, which the installer starts again.
function Invoke-Quietly([string]$path) {
    $process = Start-Process $path '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -PassThru
    $null = $process.Handle # Else the exit code is lost.
    if (-not $process.WaitForExit(30000)) { throw "$(Split-Path -Leaf $path) takes too long" }
    $process.ExitCode
}
function Install([string]$setup) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $code = Invoke-Quietly (Resolve-Path $setup).Path
    Assert ($code -eq 0) "$(Split-Path -Leaf $setup) installs without questions ($($clock.ElapsedMilliseconds) ms)"
}
function Get-Kind { $bytes = [IO.File]::ReadAllBytes($program); $at = [BitConverter]::ToInt32($bytes, 60); '{0:x4}' -f [BitConverter]::ToUInt16($bytes, $at + 4) }

foreach ($one in $folder, $data, $uninstall, $link) { if (Test-Path $one) { throw "$one exists already. Nothing was done." } }
if (Get-Login) { throw 'boomrust starts at login already. Nothing was done.' }
Assert-Free
try {
    Install $first
    Assert ((Get-ChildItem $folder).Name -join ' ' -eq 'boomrust.exe LICENSE.txt NOTICE.txt unins000.dat unins000.exe') 'only the expected files are there'
    foreach ($pair in @('LICENSE.txt', 'LICENSE'), @('NOTICE.txt', 'packaging\notice\windows')) {
        Assert ((Get-FileHash "$folder\$($pair[0])").Hash -eq (Get-FileHash "$PSScriptRoot\..\$($pair[1])").Hash) "$($pair[0]) is the one of this version"
    }
    'installed: {0:n0} KB, of these for uninstalling {1:n0} KB' -f ((Get-ChildItem $folder | Measure-Object Length -Sum).Sum / 1000), ((Get-ChildItem $folder\unins* | Measure-Object Length -Sum).Sum / 1000)
    Assert ((Test-Path $link) -and (Get-ItemProperty $paths).'(default)' -eq $program) 'the Start menu and Win+R know it'
    Assert (-not (Get-App)) 'it does not start by itself after a silent installation'
    Assert ((Get-ItemProperty $uninstall).DisplayName -eq 'boomrust') 'Windows lists it under Installed apps'

    # Through the name only, as Win+R does. For a program that runs as administrator, Windows does not
    # look among the names that belong to one user.
    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')
    if ($admin) { 'not checked, because this runs as administrator: the start through the name only' }
    Start-Process ($admin ? $program : 'boomrust') settings
    Start-Sleep 3
    Assert (@(Get-Tray).Count -eq 1) 'one copy runs in the taskbar'
    $rights = (Get-Acl $data).Access | ForEach-Object { $_.IdentityReference.Value } | Select-Object -Unique
    Assert (@($rights | Where-Object { $_ -notin "$env:USERDOMAIN\$env:USERNAME", 'NT AUTHORITY\SYSTEM', 'BUILTIN\Administrators' }).Count -eq 0) "only the user can read its data folder ($(@($rights).Count) entries)"

    $true_ = [Windows.Automation.Condition]::TrueCondition
    $tray = @(Get-Tray)[0].ProcessId
    $children = Get-CimInstance Win32_Process -Filter "ParentProcessId=$tray"
    $by = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, [int]@($children)[-1].ProcessId)
    $window = [Windows.Automation.AutomationElement]::RootElement.FindFirst('Children', $by)
    Assert ($null -ne $window) 'the Settings window is open and screen readers see it'
    function Press([string]$name) {
        $is = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $name)
        foreach ($try in 1..20) {
            foreach ($found in $window.FindAll('Descendants', $is)) {
                $pattern = $null
                foreach ($kind in [Windows.Automation.TogglePattern], [Windows.Automation.InvokePattern], [Windows.Automation.SelectionItemPattern]) {
                    if ($found.TryGetCurrentPattern($kind::Pattern, [ref]$pattern)) {
                        if ($pattern -is [Windows.Automation.TogglePattern]) { $pattern.Toggle() } elseif ($pattern -is [Windows.Automation.InvokePattern]) { $pattern.Invoke() } else { $pattern.Select() }
                        Start-Sleep -Milliseconds 500
                        return
                    }
                }
            }
            Start-Sleep -Milliseconds 100
        }
        throw "There is nothing to press named $name. There is: $(($window.FindAll('Descendants', $true_) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join ' | ')"
    }
    Press 'General'
    Press 'Start at login'
    Assert ((Get-Login) -eq "`"$program`" --at-login") 'Settings turns on the start at login'
    Assert (Test-Path "$data\settings.toml") 'settings are saved'
    # Another program may have the default shortcut. boomrust would then open Settings at each start.
    $settings = "shortcut = `"ctrl+alt+shift+f19`"`n" + [IO.File]::ReadAllText("$data\settings.toml")
    [IO.File]::WriteAllText("$data\settings.toml", $settings)

    Install $first
    Start-Sleep 2
    Assert (@(Get-Tray).Count -eq 1 -and @(Get-Tray)[0].ProcessId -ne $tray) 'an update closes it and starts it again'
    Assert ((Get-Login) -eq "`"$program`" --at-login" -and [IO.File]::ReadAllText("$data\settings.toml") -eq $settings) 'an update keeps the settings and the start at login'

    # What Windows does at login.
    $old = @(Get-Tray)[0].ProcessId
    Stop-Process -Id $old
    Start-Sleep -Milliseconds 500
    $command = [regex]::Match((Get-Login), '^"(.+)" (--at-login)$')
    Start-Process $command.Groups[1].Value $command.Groups[2].Value
    Start-Sleep 1
    Assert (@(Get-Tray).Count -eq 1) 'the command for the login starts it, without a window'
    Assert (@(Get-App).Count -eq 1) 'nothing else of it runs'

    if ($Newer) {
        # An editor holds the program, so the update has to wait for it.
        Add-Type -AssemblyName System.Drawing
        $picture = "$env:TEMP\boomrust-check.png"
        [Drawing.Bitmap]::new(300, 200).Save($picture)
        & $program $picture | Out-Null
        Start-Sleep 3
        $old = @(Get-Tray)[0].ProcessId
        $editor = @(Get-App | Where-Object Id -ne $old)[0].Id
        & $program settings | Out-Null
        Start-Sleep 3
        $settingsProcess = @(Get-App | Where-Object Id -notin $old, $editor)[0].Id
        $by = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, [int]$settingsProcess)
        $window = [Windows.Automation.AutomationElement]::RootElement.FindFirst('Children', $by)
        Press 'General'
        Press 'Check for updates'
        Start-Sleep 6
        Assert (Test-Path "$data\updates.txt") 'it looks for updates once that is turned on'
        Press 'Update'
        Start-Sleep 6
        $setup = @(Get-ChildItem "$data\update\*-setup.exe")
        Assert ($setup.Count -eq 1 -and @(Get-Tray)[0].ProcessId -eq $old) 'it gets the update, and waits while an editor is open'
        Assert ((Get-Process -Id $editor).CloseMainWindow()) 'the editor closes'
        Remove-Item $picture
        foreach ($try in 1..60) { if (@(Get-Tray | Where-Object ProcessId -ne $old).Count) { break }; Start-Sleep -Milliseconds 500 }
        $now = (Get-ItemProperty $uninstall).DisplayVersion
        Assert ($now -eq $Newer) "after the editor is closed, it installs the newer version ($now)"
        Assert (@(Get-Tray).Count -eq 1 -and @(Get-Tray)[0].ProcessId -ne $old) 'and starts again'
        Assert ((Get-Content "$data\settings.toml" -Raw) -match 'updates = true') 'and keeps the settings'
        Start-Sleep 2
        Assert ((Get-Content "$data\updates.txt" -Raw) -notmatch 'updating') 'the new one knows that it arrived'
    }

    # Who answers No keeps boomrust, and it goes on.
    $before = @(Get-Tray)[0].ProcessId
    Start-Process "$folder\unins000.exe"
    $named = { param($name) [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $name) }
    $question = $null
    foreach ($try in 1..100) {
        $question = [Windows.Automation.AutomationElement]::RootElement.FindFirst('Children', (& $named 'boomrust Uninstall'))
        if ($question) { break }
        Start-Sleep -Milliseconds 100
    }
    Assert ($null -ne $question) 'uninstalling asks first'
    Assert (@(Get-Tray)[0].ProcessId -eq $before) 'boomrust still runs during the question'
    # What its button No sends: WM_COMMAND with IDNO.
    Add-Type -Namespace Check -Name Window -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr what, IntPtr more);'
    $asks = [IntPtr]$question.Current.NativeWindowHandle
    Assert ([Check.Window]::PostMessageW($asks, 0x111, [IntPtr]7, [IntPtr]::Zero)) 'the question gets a No'
    Start-Sleep 2
    Assert ($null -eq [Windows.Automation.AutomationElement]::RootElement.FindFirst('Children', (& $named 'boomrust Uninstall'))) 'and is gone'
    Assert (@(Get-Tray)[0].ProcessId -eq $before -and (Test-Path $program)) 'after No, it still runs and is still installed'

    if ($second) {
        $kind = Get-Kind
        Install $second
        Start-Sleep 2
        Assert ((Get-Kind) -ne $kind) "the other version replaces it ($kind, then $(Get-Kind))"
        Assert (@(Get-Tray).Count -eq 1) 'and runs'
        Assert (@(Get-ChildItem 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall' | Where-Object { $_.GetValue('DisplayName') -eq 'boomrust' }).Count -eq 1) 'Windows still lists one boomrust'
    }
} finally {
    if (Test-Path "$folder\unins000.exe") {
        $null = Invoke-Quietly "$folder\unins000.exe"
        # The uninstaller goes on in a copy of itself.
        foreach ($try in 1..100) { if (-not (Test-Path $folder)) { break }; Start-Sleep -Milliseconds 200 }
    }
    Get-App | Stop-Process
}
$left = @($folder, $data, $uninstall, $paths, $link | Where-Object { Test-Path $_ })
if (Get-Login) { $left += 'start at login' }
Assert (-not $left) "uninstalling removes everything, also while it runs $($left -join ', ')"
