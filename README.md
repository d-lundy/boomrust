<div align="center">
  <img src="docs/images/icon.png" width="112" alt="">
  <h1>boomrust</h1>
  <p><b>A small, fast toolbox for macOS, Windows and Linux: screenshots, screen recordings, a color picker, a screen ruler, text from the screen, a clipboard history, quick changes to copied text, pictures in other formats, a list of open ports, saved texts, a system monitor, and a quick search for programs.</b></p>
  <p>
    <a href="https://github.com/d-lundy/boomrust/actions/workflows/ci.yml"><img src="https://github.com/d-lundy/boomrust/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
    <a href="https://github.com/d-lundy/boomrust/actions/workflows/release.yml"><img src="https://github.com/d-lundy/boomrust/actions/workflows/release.yml/badge.svg?branch=main" alt="Release build"></a>
    <a href="https://github.com/d-lundy/boomrust/releases/latest"><img src="https://img.shields.io/github/v/release/d-lundy/boomrust?label=version&color=2563eb" alt="Latest version"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-2563eb" alt="GPL 3.0 license"></a>
    <img src="https://img.shields.io/badge/made_with-Rust-2563eb?logo=rust" alt="Made with Rust">
  </p>
  <p>
    <a href="https://github.com/d-lundy/boomrust/releases/latest"><b>Download</b></a> ·
    <a href="#what-it-does">What it does</a> ·
    <a href="#install">Install</a> ·
    <a href="#command-line">Command line</a> ·
    <a href="#build-it-yourself">Build it</a>
  </p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/editor-dark.webp">
    <img src="docs/images/editor-light.webp" width="860" alt="A picture in boomrust's editor, with numbers, an arrow, a highlighted line and a hidden code">
  </picture>
</div>

## Why boomrust

- 🪶 **Small.** The Mac download is 3 MB, the Windows installers under 5 MB, the Linux packages 6 and 8 MB. No web view inside.
- ⚡ **Fast.** The capture screen opens in about a tenth of a second. [See the numbers](#speed-and-memory).
- 🔒 **Private.** Pictures, and what you copy, stay on your computer. It makes no network requests, unless you let it check for updates.
- 💤 **Out of the way.** It lives in the menu bar or the taskbar. Waiting there, it needs 15 MB of memory on a Mac and 2 MB on Windows.

## What it does

boomrust has thirteen tools. Turn on only what you need, in Settings under **Tools**. A tool that is off is not in the menu, its
shortcut is free for other apps, and nothing of it runs.

| Tool | | On at first |
| --- | --- | --- |
| **Change Text** | Tidy up what you copied: letters, lines, JSON and more | no |
| **Clipboard History** | Find, pin and copy again what you copied before | no |
| **Color Picker** | Click anywhere on the screen to copy its color | no |
| **Convert Pictures** | Save pictures as PNG, JPEG or WebP, also smaller | no |
| **Copy Text** | Copy the text or the QR code in a part of the screen | no |
| **Keep Awake** | Stop the computer from going to sleep, for a while or until you stop it | no |
| **Port Finder** | See which program has a port open, and end it | no |
| **Quick Search** | Find a program and start it, or calculate | no |
| **Recording** | Record a part of the screen as a video | yes |
| **Screen Ruler** | Measure anything on the screen in pixels | no |
| **Screenshots** | Capture a part of the screen, draw on it, copy, save or pin it | yes |
| **Text Snippets** | Save texts that you need often, and copy them | no |
| **System Monitor** | See how busy the computer is, and with which programs | no |

Press **Ctrl+Shift+X**, then drag an area or click a window. On the Mac, that is Control, not Command. You can choose
another key in Settings. On some Linux desktops, you set the key in the desktop's own settings:
[see "More about Linux"](#install).

| Then | Mac | Windows, Linux |
| --- | --- | --- |
| Copy | `Return` | `Enter` |
| Save | `Cmd+S` | `Ctrl+S` |
| Edit | `Cmd+E` | `Ctrl+E` |
| Pin on top of all windows | `Cmd+P` | `Ctrl+P` |
| Record as an MP4 video | `Cmd+R` | `Ctrl+R` |
| Cancel | `Esc` | `Esc` |

<table>
<tr>
<td width="50%">
  <img src="docs/images/capture-selected.webp" width="420" alt="A selected area with the buttons Copy, Save, Edit, Pin, Record and Cancel">
  <p><b>Capture an area.</b> Hold space to move the selection while you drag. <code>R</code> selects the last area again.</p>
</td>
<td width="50%">
  <img src="docs/images/capture-hover.webp" width="420" alt="A highlighted window and the magnifier with a color">
  <p><b>Or a window, or a part of it.</b> Hold Option, or Alt on Windows, for a sidebar or a toolbar alone. <code>C</code> copies the color under the pointer.</p>
</td>
</tr>
<tr>
<td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/frame-dark.webp">
    <img src="docs/images/frame-light.webp" width="420" alt="The editor with a colored frame around the picture">
  </picture>
  <p><b>Make it ready to share.</b> Add a frame with a background, crop to a fixed shape or past the edge, rotate or flip.</p>
</td>
<td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.webp">
    <img src="docs/images/settings-light.webp" width="420" alt="Settings, with a switch for each tool">
  </picture>
  <p><b>Only the tools you want.</b> Each has a switch, and its settings are on a page of its own.</p>
</td>
</tr>
</table>

**In the editor**

- Arrows and lines, also bent, dashed or dotted. Rectangles, ellipses, a pen, a highlighter, numbers and a spotlight.
- Text in any font, and other images on top.
- Any color: type or paste a hex value, or take one from the picture with `I`.
- Copy the text out of a picture.
- Press `?` for all keys.

**Hide secrets** with the solid box. The pixels under it are gone from the copy and the file. "Around" hides everything
except the area.

**Pinned pictures** stay above all windows. Drag one, scroll to resize it, double-click to edit it, right-click for more.

**A whole page** fits into one picture, if you turn on **Scrolling capture** in Settings. Select the part that scrolls,
press **Scroll**, and scroll down slowly. The shortcut finishes, and the picture opens in the editor.

**Recent captures** can come back, if you turn that on: choose one of the last 20 to copy it or to edit it. They are
encrypted on the disk, and gone when you quit boomrust.

**Recordings** show the selected area. A thin frame marks it while you record, and is not in the video. A whole display
has no frame. Settings can add the computer's sound and the microphone. Press `Ctrl+Shift+X` again to stop. **Record** in
the menu starts one directly, and you can give it a shortcut of its own.

**Edit Last Recording…** in the menu cuts the beginning and the end off. It saves a new video next to the old one, at once
and without losing quality. What you cut off is not in the new file. The start moves in steps of one second, on a Mac
of about two. **Save as GIF** in the same window makes a GIF of up to one minute, for places that show no videos.

**Pick a color** with a click anywhere on the screen. It is copied as HEX, RGB or HSL.

**Measure the screen:** lines go from the pointer to where the color changes, and you see how much room that is. A click copies
the size. Or drag over something to measure that.

**Copy text** from a video, a picture or a window that lets you select nothing: drag over it. If there is a QR code, you get
what it says.

**Keep the computer awake** for an hour, for two, or until you stop it. The menu shows how much time is left.

### Change text

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/change-dark.webp">
  <img src="docs/images/change-light.webp" width="420" alt="A list of changes, and the new text next to it">
</picture>

Copy some text and choose **Change Copied Text** in the menu. You see at once what each change does. `Return` copies the new
text, and `Shift+Return` goes on with it, for another change.

- **Letters:** upper case, lower case, capitalize words or sentences.
- **Lines:** sort, reverse, join, or remove empty ones, repeated ones and spaces at the edges.
- **JSON:** format or shorten. Numbers and the order stay exactly as they are.
- **Encodings:** Base64 and links, both ways.

### Convert pictures

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/convert-dark.webp">
  <img src="docs/images/convert-light.webp" width="420" alt="A list of pictures with their old and new sizes">
</picture>

Choose **Convert Pictures** in the menu, drop pictures on the window, and choose a format and a size. The new files are next to
the old ones, which stay as they are. They don't say where a photo was taken.

### Port finder

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/ports-dark.webp">
  <img src="docs/images/ports-light.webp" width="420" alt="A list of open ports with their programs">
</picture>

Is port 3000 already in use? Choose **Open Ports** in the menu and type `3000`. You see which program has it, and whether other
computers can reach it. `Return` copies the address, such as `localhost:3000`. **End Program** ends the program, after a question.

On a Mac you see only the programs that you started. Linux shows the others without a name.

### Quick search

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/search-dark.webp">
  <img src="docs/images/search-light.webp" width="420" alt="A search field, and under it tools of boomrust and programs">
</picture>

Type the beginning of a name, or the first letters of its words, such as `vsc` for Visual Studio Code. `Return` starts the program.
It finds the tools of boomrust too, and it calculates: `(12 + 8) * 3`. What you type is not kept.

It works best with a shortcut, which you set in Settings.

### Text snippets

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/snippets-dark.webp">
  <img src="docs/images/snippets-light.webp" width="420" alt="A list of saved texts, and the text of one">
</picture>

An address, a signature, an answer that you write every week: save it once, then choose **Text Snippets** in the menu, type a part
of it and press `Return`. It is on the clipboard, and you can paste it.

- `{date}`, `{time}` and `{clipboard}` in a snippet are filled in when you copy it.
- All snippets are in one file that you can read, edit and take with you: `snippets.toml`, next to the settings. It is not
  encrypted, so don't save passwords there.

### System monitor

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/monitor-dark.webp">
  <img src="docs/images/monitor-light.webp" width="420" alt="How busy processor, memory, disk and network are, and the programs that use most">
</picture>

The computer is slow, or its fan is loud? **System Monitor** in the menu shows how much of the processor, the memory, the disk and
the network is in use, with the last two minutes, and which programs use most. boomrust looks every two seconds, and only while the
window is open.

### Clipboard history

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/history-dark.webp">
  <img src="docs/images/history-light.webp" width="420" alt="The clipboard history with texts, a link and pictures">
</picture>

Type to search, choose with the arrow keys, and `Return` copies the entry again. `Shift+Return` leaves the formatting out. You
can pin entries, show a text as a QR code for your phone, and copy links without their tracking parts.

- **It forgets everything when you quit boomrust.** Until then, text stays in memory, and pictures are encrypted on the
  disk.
- **Or it stays, if you turn that on.** Then all of it is encrypted on the disk. The key is in the Mac's Keychain, in Windows'
  data protection, or in your Linux desktop's store for passwords. Turning it off deletes what was saved.
- **What a password manager marks as secret is never kept.** But not every program marks its secrets.

## Install

Get the file for your system from the [latest release](https://github.com/d-lundy/boomrust/releases/latest).

| System | File | First start |
| --- | --- | --- |
| **macOS** 15.2 or later, Apple silicon | `macos-arm64.dmg` | Drag boomrust to Applications and open it. Then allow it in System Settings, under Privacy & Security, with **Open Anyway** |
| **Windows** 10 (2004) or 11, Intel or AMD | `windows-x64-setup.exe` | If Windows warns, click **More info**, then **Run anyway** |
| **Windows** 10 (2004) or 11, ARM | `windows-arm64-setup.exe` | The same |
| **Ubuntu** 24.04, **Debian** 13 or later, Intel or AMD | `linux-x64.deb` | `sudo apt install ./boomrust-*.deb` |
| **Other Linux** with glibc 2.39 or later, Intel or AMD | `linux-x64.tar.gz` | Unpack it into `~/.local`, see below |

macOS and Windows warn because boomrust isn't signed with a paid certificate. Go on only if you trust where you got the
file.

boomrust was only run on macOS 27.3 and on Windows 11, there on ARM and on x64. On macOS 15, only the automatic tests ran.
On Linux, it was tried by hand on Ubuntu 26.04 with GNOME, in a virtual machine. On the other desktops, only automatic
tests ran.

**Updates.** boomrust looks for a newer version only if you turn on **Check for updates**, in the first window or in
Settings under General. Then it asks GitHub once a day, and sends nothing about you or your pictures. On a Mac, and on
Windows with the installer, one click updates it. It waits until your editors, recordings and pinned pictures are
closed. On Linux, it opens the download page. It never updates by itself, and it refuses anything that boomrust's own
key did not sign.

<details>
<summary><b>Check the download</b></summary>

The release page lists the SHA-256 of each file. Compare it with the one of your download:

```sh
shasum -a 256 ~/Downloads/boomrust-*.dmg
```

On Windows, in PowerShell:

```powershell
Get-FileHash $HOME\Downloads\boomrust-*-setup.exe
```

</details>

<details>
<summary><b>The Screen Recording permission on a Mac</b></summary>

Allow **Screen & System Audio Recording** when boomrust asks. Without it, macOS shows no windows of other apps to
boomrust.

After an update, macOS may ask again. If boomrust is already on in the list and still can't see the screen, remove it
there with **−** and add it again.

</details>

<details>
<summary><b>More about Windows</b></summary>

- **Settings > System > About** shows whether your PC has an ARM processor.
- The installer needs no administrator.
- The icon is in the taskbar next to the clock. If you don't see it, click the arrow there and drag it out.
- A newer installer updates boomrust and keeps your settings.
- Remove it in **Settings > Apps > Installed apps**. That also deletes the settings, but never a recording that was not
  saved.

</details>

<details>
<summary><b>More about Linux</b></summary>

What boomrust can do depends on the desktop:

| | X11 | KDE, Wayland | GNOME, Wayland | Sway |
| --- | --- | --- | --- | --- |
| Capture, copy, save, edit, pin | yes | yes | yes | yes |
| `Ctrl+Shift+X` | works at once | from KDE 6, KDE asks you | from GNOME 48, GNOME asks you | set it yourself |
| Icon in the panel | if the panel shows such icons | yes | only with an extension, which Ubuntu has | if the bar shows such icons |
| Highlight the window under the pointer | yes | no | no | no |
| Color Picker, Screen Ruler, Copy Text, Change Text, Convert Pictures, Port Finder, Quick Search, Text Snippets, System Monitor, Keep Awake | yes | yes | yes | yes |
| Clipboard History | yes | yes | no | yes |

- **Set the key yourself:** where boomrust can't have a shortcut, add one for the command `boomrust capture` in your
  desktop's keyboard settings. boomrust's first window says so if you need it.
- **Without an icon in the panel,** open boomrust again to get to Settings. `boomrust quit` ends it.
- **GNOME asks once** whether boomrust may take pictures of the screen. With displays at different scales, captures of the
  coarser one are a little soft there, because GNOME gives only one picture of all.
- **On Wayland, no app can see where other windows are.** So boomrust can't highlight them, and a click captures the whole
  display.
- **On GNOME with Wayland, no program can see what others copy.** So Clipboard History can't work there.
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

</details>

## Command line

```sh
alias boomrust=/Applications/boomrust.app/Contents/MacOS/boomrust
boomrust picture.png       # edit a picture
boomrust capture --copy    # capture and copy at once; also --save
boomrust recent            # find a recent capture, if they are kept
boomrust record            # choose an area and record it
boomrust trim video.mp4    # cut the beginning and the end off a video
boomrust color             # click a color to copy it
boomrust measure           # click or drag to copy a size
boomrust text              # select an area to copy its text
boomrust history           # show what you copied before
boomrust awake 1h          # keep the computer awake for an hour, "off" stops it
boomrust --help            # everything else
```

On Windows, in PowerShell:

```powershell
Set-Alias boomrust "$env:LOCALAPPDATA\Programs\boomrust\boomrust.exe"
boomrust capture --copy
```

On Linux, `boomrust` works as it is. It also has `boomrust clipboard`, `boomrust settings` and `boomrust quit`.

## Speed and memory

Measured on 2026-12-24 and 2026-12-25 on three computers. The times are medians.

| | Mac (M4 Max) | Windows, ARM (Snapdragon X2 Elite) | Windows, x64 (Ryzen 7 PRO 7840U) |
| --- | --- | --- | --- |
| Capture screen opens | **77 ms** | **55 ms** | **98 ms** |
| Editor opens | **155 ms** | 83 ms * | 124 ms * |
| Memory while waiting | **15 MB** | **2 MB** | **2 MB** |
| Memory, editor at rest | **45 MB** | **55 to 91 MB** | **34 MB** |

\* Without the first 300 ms after the selection, in which the editor already starts. To be measured again.

On a Mac, the editor needs up to 247 MB while it draws, about 193 MB of that for Apple's graphics driver. The times leave out
what the system needs to pass on the key press. [How it was measured, and what was not tested](docs/measurements.md).

## Build it yourself

You need Rust. The results go to `dist`. The scripts print the sizes and fail if something is too big.

| System | Command | Makes | Also needs |
| --- | --- | --- | --- |
| macOS 15.2 or later, Apple silicon | `scripts/package.sh` | App and disk image | Apple's Command Line Tools |
| Linux with glibc 2.39 | `scripts/package-linux.sh` | `.deb` and `.tar.gz` for this processor | The packages in `packaging/linux/build-packages.txt` |
| Windows 10 (2004) or 11 | `scripts/package-windows.ps1` | Installers for x64 and ARM64 | Visual Studio Build Tools with C++ for both, [Inno Setup](https://jrsoftware.org/isinfo.php) 6 |

On Windows, run `rustup target add aarch64-pc-windows-msvc x86_64-pc-windows-msvc` first.

On a Mac, a code signing certificate named `boomrust` in your keychain keeps the Screen Recording permission after a
rebuild. Without one, macOS asks again after every rebuild that changes the program.

- [What it does, and its limits for size, memory and speed](SPEC.md)
- [Decisions, and why](docs/decisions.md)
- [What to check by hand](docs/hands-on-check.md)
- [Making a release](docs/releasing.md)
- [Tests and code](AGENTS.md)

## License

boomrust is free software under the [GNU General Public License, version 3](LICENSE) only, and comes without any warranty.
Whoever passes on a changed boomrust has to share its source code under the same license. [NOTICE](NOTICE) lists the libraries inside boomrust and their licenses.
