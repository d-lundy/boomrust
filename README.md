<div align="center">
  <img src="docs/images/icon.png" width="112" alt="">
  <h1>boomrust</h1>
  <p><b>Nineteen small tools for your screen, your clipboard and your computer, in one fast app for macOS, Windows and Linux.</b></p>
  <p>
    <a href="https://github.com/d-lundy/boomrust/actions/workflows/ci.yml"><img src="https://github.com/d-lundy/boomrust/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-2563eb" alt="GPL 3.0 license"></a>
    <img src="https://img.shields.io/badge/made_with-Rust-2563eb?logo=rust" alt="Made with Rust">
  </p>
  <p>
    <a href="docs/guide.md"><b>Guide</b></a> ·
    <a href="#install">Install</a> ·
    <a href="#first-steps">First steps</a>
  </p>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/editor-dark.webp">
    <img src="docs/images/editor-light.webp" width="860" alt="A screenshot in boomrust's editor, with numbers, an arrow, a highlighted line and a hidden code">
  </picture>
</div>

## Why boomrust

- 🪶 **Small.** The download is 3 MB on a Mac, under 5 MB on Windows, and 6 or 8 MB on Linux.
- ⚡ **Fast.** The capture screen opens in about a tenth of a second. [The numbers](docs/measurements.md)
- 🔒 **Private.** What you capture and copy stays on your computer. There is no account, and no network request unless you turn on the check for updates.
- 💤 **Out of the way.** It waits in the menu bar or the taskbar. You turn on only the tools you want, and nothing of the others runs.

## The tools

**Screen**

- [Screenshots](docs/guide.md#screenshots): capture a part of the screen, draw on it, copy, save or pin it
- [Recording](docs/guide.md#recording): record a part of the screen as a video or a GIF
- [Color Picker](docs/guide.md#color-picker): click anywhere to copy the color
- [Screen Ruler](docs/guide.md#screen-ruler): measure anything in pixels
- [Copy Text](docs/guide.md#copy-text): take the text or the QR code out of a picture or a video
- [Draw on Screen](docs/guide.md#draw-on-screen): point at things in a call or a recording

**Text, clipboard and pictures**

- [Clipboard History](docs/guide.md#clipboard-history): find and copy again what you copied before
- [Change Text](docs/guide.md#change-text): sort lines, format JSON, compare two texts and more
- [Text Snippets](docs/guide.md#text-snippets): keep texts that you need often
- [Convert Pictures](docs/guide.md#convert-pictures): save pictures as PNG, JPEG or WebP, also smaller

**Computer**

- [File Check](docs/guide.md#file-check): see if a download is complete and unchanged
- [Rename Files](docs/guide.md#rename-files): give many files new names at once
- [Password Maker](docs/guide.md#password-maker): make a password that nobody guesses
- [Snap Windows](docs/guide.md#snap-windows): put windows side by side with your own keys
- [Quick Search](docs/guide.md#quick-search): start a program, or calculate
- [System Monitor](docs/guide.md#system-monitor): see what the computer is busy with
- [Port Finder](docs/guide.md#port-finder): see which program has a port open, and end it
- [Timer](docs/guide.md#timer): say when the time is up
- [Keep Awake](docs/guide.md#keep-awake): stop the computer from going to sleep

<table>
<tr>
<td width="50%">
  <img src="docs/images/capture-selected.webp" width="420" alt="A selected area with the buttons Copy, Save, Edit, Pin, Record and Cancel">
  <p><b>Select, and you are done.</b> Copy, save, edit, pin or record it.</p>
</td>
<td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/trim-dark.webp">
    <img src="docs/images/trim-light.webp" width="420" alt="A recording with handles for its beginning and its end">
  </picture>
  <p><b>Cut a recording.</b> At once, without losing quality.</p>
</td>
</tr>
<tr>
<td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/history-dark.webp">
    <img src="docs/images/history-light.webp" width="420" alt="What was copied in a list, and one text with what can be done with it">
  </picture>
  <p><b>Find what you copied.</b> What a password manager marks as secret is never kept.</p>
</td>
<td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.webp">
    <img src="docs/images/settings-light.webp" width="420" alt="Settings, with a switch for each tool">
  </picture>
  <p><b>Only the tools you want.</b> Each has a switch.</p>
</td>
</tr>
</table>

## Install

Get the file for your computer from the [newest release](https://github.com/d-lundy/boomrust/releases/latest), or
[build it yourself](docs/building.md) with one command.

| System | File |
| --- | --- |
| macOS 15.2 or later, Apple silicon | `.dmg` |
| Windows 10 (2004) or 11, Intel, AMD or ARM | `-setup.exe` |
| Linux with glibc 2.39 or later, Intel or AMD | `.deb` or `.tar.gz` |

macOS and Windows will warn at the first start, because boomrust has no paid certificate. The
[install help](docs/install.md) shows how to go on, and what works on which Linux desktop.

## First steps

1. Start boomrust. Its first window has a switch for each tool.
2. Press `Ctrl+Shift+X`, on a Mac too, and drag over a part of the screen. Or click a window.
3. Press `Return` to copy it, `Cmd+S` to save it or `Cmd+E` to draw on it. On Windows and Linux, `Ctrl` takes the place of `Cmd`.

Everything else is in the menu of its icon.

## More

- [Guide](docs/guide.md): every tool, its keys and the command line
- [Install help](docs/install.md): permissions, updates, Linux desktops
- [Build it](docs/building.md) and [work on it](AGENTS.md)
- [What it does and its limits](SPEC.md), [why it is built this way](docs/decisions.md), [speed and memory](docs/measurements.md)

boomrust is free software under the [GNU General Public License, version 3](LICENSE) only, and comes without any warranty.
Whoever passes on a changed boomrust has to share its source code under the same license. [NOTICE](NOTICE) lists the libraries inside.
