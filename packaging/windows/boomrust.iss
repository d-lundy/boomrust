; Makes the Windows installer: iscc /DVersion=1.2.3 /DArch=x64 packaging\windows\boomrust.iss
; It needs no administrator. scripts\package-windows.ps1 runs it.

#if Arch == "arm64"
  #define Runs "arm64"
#else
  ; Windows 11 on ARM64 can run it too, only slower.
  #define Runs "x64compatible"
#endif

[Setup]
; The same for both, so that one replaces the other.
AppId={{DCB84A67-51F0-4D03-834E-B542AD8B41A3}
AppName=boomrust
AppVersion={#Version}
AppPublisher=d-lundy
AppCopyright=Copyright (C) 2026 d-lundy. GNU GPL, version 3. Without any warranty.
VersionInfoVersion={#Version}
DefaultDirName={autopf}\boomrust
DisableProgramGroupPage=yes
DisableDirPage=auto
PrivilegesRequired=lowest
ArchitecturesAllowed={#Runs}
ArchitecturesInstallIn64BitMode={#Runs}
; Windows 10, version 2004. Older ones can't record a display.
MinVersion=10.0.19041
; The code below asks boomrust to quit, so that it can finish a recording first.
CloseApplications=no
Compression=lzma2/max
SolidCompression=yes
SetupIconFile=boomrust.ico
UninstallDisplayName=boomrust
UninstallDisplayIcon={app}\boomrust.exe
WizardStyle=modern
; Otherwise the installer would carry two larger pictures of Inno Setup.
WizardImageFile=
WizardSmallImageFile=..\linux\boomrust-128.png
OutputDir=..\..\dist
OutputBaseFilename=boomrust-{#Version}-windows-{#Arch}-setup

[Files]
Source: "..\..\dist\windows\{#Arch}\boomrust.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\notice\windows"; DestDir: "{app}"; DestName: "NOTICE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\boomrust"; Filename: "{app}\boomrust.exe"; AppUserModelID: "io.github.d-lundy.boomrust"

[Registry]
; So that Win+R and "start boomrust capture" find it.
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\boomrust.exe"; ValueType: string; ValueData: "{app}\boomrust.exe"; Flags: uninsdeletekey

[Run]
Filename: "{app}\boomrust.exe"; Description: "Start boomrust"; Flags: nowait postinstall skipifsilent
; An update without questions starts it again only if it ran before.
Filename: "{app}\boomrust.exe"; Parameters: "--after-restart"; Flags: nowait skipifnotsilent; Check: WasRunning

[Code]
var
  DidRun: Boolean;

function WasRunning: Boolean;
begin
  Result := DidRun;
end;

// Windows does not let anybody write to a program that runs.
function IsRunning: Boolean;
var
  Name: String;
  Stream: TFileStream;
begin
  Result := False;
  Name := ExpandConstant('{app}\boomrust.exe');
  if FileExists(Name) then
    try
      Stream := TFileStream.Create(Name, fmOpenReadWrite);
      Stream.Free;
    except
      Result := True;
    end;
end;

// Asks boomrust to quit and waits. It finishes a recording first, and may ask where to save it.
function Quit: Boolean;
var
  Window: HWND;
  Tries: Integer;
begin
  Window := FindWindowByClassName('boomrust.events');
  if Window <> 0 then
    PostMessage(Window, $10, 0, 0);
  Tries := 0;
  while IsRunning and (Tries < 100) do
  begin
    Sleep(100);
    Tries := Tries + 1;
  end;
  Result := not IsRunning;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  DidRun := IsRunning;
  if DidRun and not Quit then
    Result := 'boomrust is still open. Close its windows, then try again.';
end;

// Only after the user said yes. Before that, a no would leave boomrust closed.
procedure QuitOrAbort;
begin
  while IsRunning and not Quit do
    if UninstallSilent or (MsgBox('boomrust is still open. Close its windows, then choose Retry.', mbError, MB_RETRYCANCEL) <> IDRETRY) then
      Abort;
end;

// boomrust adds these itself when the user turns on "Start at login", and keeps its settings.
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Folder: String;
begin
  // The first step after the question. Nothing is removed yet.
  if Step = usAppMutexCheck then
    QuitOrAbort;
  if Step <> usPostUninstall then
    Exit;
  RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'boomrust');
  RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run', 'boomrust');
  Folder := ExpandConstant('{localappdata}\boomrust');
  DeleteFile(Folder + '\settings.toml');
  DeleteFile(Folder + '\last-areas.txt');
  DeleteFile(Folder + '\last-saved.txt');
  DeleteFile(Folder + '\boomrust.log');
  DeleteFile(Folder + '\updates.txt');
  DelTree(Folder + '\update', True, True, True);
  DeleteFile(Folder + '\running.lock');
  DeleteFile(Folder + '\settings.lock');
  // Stays if something else is in it, such as a recording that was never saved.
  RemoveDir(Folder);
end;
