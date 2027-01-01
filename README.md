<div align="center">
  <img src="docs/images/icon.png" width="112" alt="">
  <h1>boomrust</h1>
  <p><b>Capture your screen, find what you copied, arrange your windows and more, in one small and fast app for macOS, Windows and Linux.</b></p>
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
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/home-dark.webp">
    <img src="docs/images/home-light.webp" width="860" alt="boomrust's window: things to start, the last captures, what was copied, Keep Awake, a timer and the load of the computer">
  </picture>
</div>

## Why boomrust

- 🪶 **Small.** The download is 3 MB on a Mac, under 5 MB on Windows, and 6 or 8 MB on Linux.
- ⚡ **Fast.** The capture screen opens in about a tenth of a second. [The numbers](docs/measurements.md)
- 🔒 **Private.** What you capture and copy stays on your computer. There is no account, and no network request unless you turn on the check for updates.
- 💤 **Out of the way.** It waits in the menu bar or the taskbar. You turn off the areas that you do not need, and nothing of them runs.

## What is in it

Everything has its place in one window. [The guide](docs/guide.md) shows each of them.

- **Captures:** [capture](docs/guide.md#screenshots) a part of the screen, draw on it, copy, save or pin it.
  [Record](docs/guide.md#recording) it as a video or a GIF, [copy the text](docs/guide.md#copy-text) in it, or
  [draw on the screen](docs/guide.md#draw-on-screen) in a call
- **Colors:** [pick a color](docs/guide.md#color-picker) anywhere, and [measure](docs/guide.md#screen-ruler) anything in pixels
- **Clipboard:** [find again](docs/guide.md#clipboard-history) what you copied, keep [snippets](docs/guide.md#text-snippets),
  [change a text](docs/guide.md#change-text) and [make a password](docs/guide.md#password-maker)
- **Files:** [convert pictures](docs/guide.md#convert-pictures) and [rename many files](docs/guide.md#rename-files) at once
- **Windows:** put them [side by side](docs/guide.md#snap-windows) with your own keys
- **System:** see [what the computer is busy with](docs/guide.md#system-monitor) and [which ports are open](docs/guide.md#port-finder),
  [keep it awake](docs/guide.md#keep-awake) and set a [timer](docs/guide.md#timer)
- **Search:** [type a few letters](docs/guide.md#quick-search) to start a program, find a function or calculate

<table>
<tr>
<td width="50%">
  <img src="docs/images/capture-selected.webp" width="420" alt="A selected area with the buttons Copy, Save, Edit, Pin, Record and Cancel">
  <p><b>Select, and you are done.</b> Copy, save, edit, pin or record it.</p>
</td>
<td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/editor-dark.webp">
    <img src="docs/images/editor-light.webp" width="420" alt="A screenshot in the editor, with numbers, an arrow, a highlighted line and a hidden code">
  </picture>
  <p><b>Show what you mean.</b> Arrows, numbers and text, and secrets are really gone.</p>
</td>
</tr>
<tr>
<td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/trim-dark.webp">
    <img src="docs/images/trim-light.webp" width="420" alt="A recording with handles for its beginning and its end">
  </picture>
  <p><b>Cut a recording.</b> At once, without losing quality.</p>
</td>
<td width="50%">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/history-dark.webp">
    <img src="docs/images/history-light.webp" width="420" alt="What was copied in a list, and one text with what can be done with it">
  </picture>
  <p><b>Find what you copied.</b> What a password manager marks as secret is never kept.</p>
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

1. Start boomrust. It asks what you would like to do first, and shows you how.
2. Press `Ctrl+Shift+X`, on a Mac too, and drag over a part of the screen. Or click a window.
3. Press `Return` to copy it, `Cmd+S` to save it or `Cmd+E` to draw on it. On Windows and Linux, `Ctrl` takes the place of `Cmd`.

Everything else is in its window. Click boomrust's icon, or start boomrust again.

## More

- [Guide](docs/guide.md): every tool, its keys and the command line
- [Install help](docs/install.md): permissions, updates, Linux desktops
- [Build it](docs/building.md) and [work on it](AGENTS.md)
- [What it does and its limits](SPEC.md), [why it is built this way](docs/decisions.md), [speed and memory](docs/measurements.md)

boomrust is free software under the [GNU General Public License, version 3](LICENSE) only, and comes without any warranty.
Whoever passes on a changed boomrust has to share its source code under the same license. [NOTICE](NOTICE) lists the libraries inside.
