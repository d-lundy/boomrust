# Builds an installer in dist for x64 and for ARM64, prints sizes and checksums, and fails if one is
# over its limit in SPEC.md. Needs Inno Setup 6, and Visual Studio's C++ tools for both.
#   pwsh scripts/package-windows.ps1 [-Arch x64]
param([ValidateSet('x64', 'arm64')][string[]]$Arch = @('arm64', 'x64'))
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true
Set-Location "$PSScriptRoot\.."
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.*)"').Matches[0].Groups[1].Value
$targets = @{ x64 = 'x86_64-pc-windows-msvc'; arm64 = 'aarch64-pc-windows-msvc' }
$iscc = @("$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe", "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe") |
    Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $iscc) { throw 'Inno Setup 6 is not installed' }
if (Test-Path dist\windows) { Remove-Item -Recurse dist\windows }

# Each in a folder of its own, so that both can be built at the same time.
$root = (Get-Location).Path
# Otherwise the program contains the folders of whoever builds it, with their user name.
$cargoHome = $env:CARGO_HOME ? $env:CARGO_HOME : "$HOME\.cargo"
$folders = "['--remap-path-prefix=$cargoHome=/cargo', '--remap-path-prefix=$root=/boomrust', '--remap-path-prefix=$HOME=/home']"
$jobs = [Math]::Max(1, [Math]::Floor([Environment]::ProcessorCount / $Arch.Count))
$Arch | ForEach-Object -ThrottleLimit 2 -Parallel {
    $PSNativeCommandUseErrorActionPreference = $true
    $ErrorActionPreference = 'Stop'
    Set-Location $using:root
    $target = ($using:targets)[$_]
    cargo build --release --locked --quiet --jobs $using:jobs --target $target `
        --config "target.$target.rustflags=$using:folders" --target-dir "target\package-$_"
    New-Item -ItemType Directory -Force "dist\windows\$_" | Out-Null
    Copy-Item "target\package-$_\$target\release\boomrust.exe" "dist\windows\$_\boomrust.exe"
}
$tooLarge = @()
foreach ($one in $Arch) {
    $bytes = [IO.File]::ReadAllBytes("$root\dist\windows\$one\boomrust.exe")
    foreach ($encoding in [Text.Encoding]::Latin1, [Text.Encoding]::Unicode) {
        $found = [regex]::Match($encoding.GetString($bytes), '(?i)[a-z]:[\\/]+Users[\\/]+[\w .-]+')
        if ($found.Success) { throw "The $one program contains the folder $($found.Value)" }
    }
    & $iscc /Qp "/DVersion=$version" "/DArch=$one" packaging\windows\boomrust.iss
    $setup = "dist\boomrust-$version-windows-$one-setup.exe"
    # In KB of 1000 bytes, as on macOS. The uninstaller that Inno Setup adds is not counted.
    $app = (Get-Item "dist\windows\$one\boomrust.exe", LICENSE, packaging\notice\windows | Measure-Object Length -Sum).Sum
    foreach ($part in @(@('app', $app, 10000), @('installer', (Get-Item $setup).Length, 5000))) {
        $size = [Math]::Floor($part[1] / 1000)
        "$one $($part[0]): $size KB, limit $($part[2]) KB"
        if ($size -gt $part[2]) { $tooLarge += "$one $($part[0])" }
    }
    "$((Get-FileHash $setup).Hash.ToLower())  $setup"
}
if ($tooLarge) { throw "too large: $($tooLarge -join ', ')" }
