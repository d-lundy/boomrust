# Install help

[Back to the README](../README.md)

The files are on the page of the [newest release](https://github.com/d-lundy/boomrust/releases/latest). You can also
[build boomrust yourself](building.md).

| System | File | First start |
| --- | --- | --- |
| **macOS** 15.2 or later, Apple silicon | `macos-arm64.dmg` | Drag boomrust to Applications and open it. Then allow it in System Settings, under Privacy & Security, with **Open Anyway** |
| **Windows** 10 (2004) or 11, Intel or AMD | `windows-x64-setup.exe` | If Windows warns, click **More info**, then **Run anyway** |
| **Windows** 10 (2004) or 11, ARM | `windows-arm64-setup.exe` | The same |
| **Ubuntu** 24.04, **Debian** 13 or later, Intel or AMD | `linux-x64.deb` | `sudo apt install ./boomrust-*.deb` |
| **Other Linux** with glibc 2.39 or later, Intel or AMD | `linux-x64.tar.gz` | Unpack it into `~/.local`, see below |

macOS and Windows warn because boomrust isn't signed with a paid certificate. Go on only if you trust where you got the file.

- [Mac](#mac)
- [Windows](#windows)
- [Linux](#linux)
- [Updates](#updates)
- [Check the download](#check-the-download)
- [Where it was tried](#where-it-was-tried)

## Mac

Allow **Screen & System Audio Recording** when boomrust asks. Without it, macOS shows no windows of other apps to
boomrust.

After an update, macOS may ask again. If boomrust is already on in the list and still can't see the screen, remove it
there with **−** and add it again.

## Windows

- **Settings > System > About** shows whether your PC has an ARM processor.
- The installer needs no administrator.
- The icon is in the taskbar next to the clock. If you don't see it, click the arrow there and drag it out.
- A newer installer updates boomrust and keeps your settings.
- Remove it in **Settings > Apps > Installed apps**. That also deletes the settings, but never a recording that was not
  saved.

## Linux

What boomrust can do depends on the desktop:

| | X11 | KDE, Wayland | GNOME, Wayland | Sway |
| --- | --- | --- | --- | --- |
| Capture, copy, save, edit, pin | yes | yes | yes | yes |
| `Ctrl+Shift+X` | works at once | from KDE 6, KDE asks you | from GNOME 48, GNOME asks you | set it yourself |
| Icon in the panel | if the panel shows such icons | yes | only with an extension, which Ubuntu has | if the bar shows such icons |
| Highlight the window under the pointer | yes | no | no | no |
| Color Picker, Screen Ruler, Copy Text, Change Text, Convert Pictures, Rename Files, Password Maker, Port Finder, Quick Search, Text Snippets, System Monitor, Timer, Keep Awake | yes | yes | yes | yes |
| Clipboard History | yes | yes | no | yes |
| Draw on Screen | with a compositor, which most desktops have | yes | no | yes |
| Snap Windows | yes | no | no | no |

- **Set the key yourself:** where boomrust can't have a shortcut, add one for the command `boomrust capture` in your
  desktop's keyboard settings. boomrust's **Settings** shows the command under **Shortcuts**.
- **Without an icon in the panel,** open boomrust again to get to its window. `boomrust quit` ends it.
- **GNOME asks once** whether boomrust may take pictures of the screen. With displays at different scales, captures of the
  coarser one are a little soft there, because GNOME gives only one picture of all.
- **On Wayland, no app can see where other windows are.** So boomrust can't highlight them, and a click captures the whole
  display.
- **On GNOME with Wayland, no program can see what others copy.** So Clipboard History can't work there.
- **On GNOME with Wayland, no program can put a window above all others.** So Draw on Screen can't work there.
- **On Wayland, no program can move the windows of others.** So Snap Windows works only on X11. KDE, GNOME and Sway have keys of
  their own for that.
- **Copying text** from the screen or a picture needs Tesseract: `sudo apt install tesseract-ocr`. Other languages are packages of
  their own, such as `tesseract-ocr-deu`.
- **Recording** uses your system's own GStreamer and encoder. If a part is missing, boomrust shows the command that installs it.
  On Wayland, your desktop asks the first time which display boomrust may record. Choose the one with your selection:
  boomrust cuts the selection out.
- **If Ubuntu can't play the video,** `sudo apt install showtime gstreamer1.0-libav` adds a player and the decoder for H.264.
- **On GNOME, no frame shows the recorded area,** because GNOME on Wayland lets no app place one.
- **To stop a recording,** press the shortcut, use the panel's menu, or start boomrust again.
- **The `.tar.gz`:** `tar -xzf boomrust-*.tar.gz --strip-components=1 -C ~/.local`. Then start boomrust from your menu.
  `~/.local/bin` has to be in your `PATH`. On KDE, use the `.deb` if you can: KDE lets only an installed boomrust take
  pictures without its own dialog.

## Updates

boomrust looks for a newer version only if you turn on **Check for updates**, at the first start or in
Settings under General. Then it asks GitHub once a day, and sends nothing about you or your pictures. On a Mac, and on
Windows with the installer, one click updates it. It waits until your editors, recordings and pinned pictures are
closed. On Linux, it opens the download page. It never updates by itself, and it refuses anything that boomrust's own
key did not sign.

## Check the download

The release page lists the SHA-256 of each file. Compare it with the one of your download:

```sh
shasum -a 256 ~/Downloads/boomrust-*.dmg
```

On Windows, in PowerShell:

```powershell
Get-FileHash $HOME\Downloads\boomrust-*-setup.exe
```

## Where it was tried

boomrust was only run on macOS 27.3 and on Windows 11, there on ARM and on x64. On macOS 15, only the automatic tests ran.
On Linux, it was tried by hand on Ubuntu 26.04 with GNOME, in a virtual machine. On the other desktops, only automatic
tests ran.
