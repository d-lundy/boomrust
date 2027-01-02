# Guide

What boomrust can do, and its keys. [Back to the README](../README.md)

boomrust has six areas: Captures, Colors, Clipboard, Files, Windows and System. Turn off what you do not need in
[Settings](#settings). What is off is not in the app or its menu, its shortcuts are free for other apps, and nothing of it runs. The
[command line](#command-line) can open everything that is on.

| Area | What is in it |
| --- | --- |
| Captures | [Screenshots](#screenshots), [Recording](#recording), [Copy Text](#copy-text), [Draw on Screen](#draw-on-screen) |
| Colors | [Color Picker](#color-picker), [Screen Ruler](#screen-ruler) |
| Clipboard | [Clipboard History](#clipboard-history), [Text Snippets](#text-snippets), [Change Text](#change-text), [Password Maker](#password-maker) |
| Files | [Convert Pictures](#convert-pictures), [Rename Files](#rename-files) |
| Windows | [Snap Windows](#snap-windows) |
| System | [System Monitor](#system-monitor), [Port Finder](#port-finder), [Keep Awake](#keep-awake), [Timer](#timer) |
| Everywhere | [Quick Search](#quick-search) |

## The first start

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/first-dark.webp">
  <img src="images/first-light.webp" width="640" alt="Home at the first start, with three cards: Capture the screen, Find what you copied and Arrange your windows">
</picture>

boomrust asks what you would like to do first. Click a card to do it, or look around in the list on the left. Nothing watches what you
copy before you turn that on, and the system asks for a permission only when you use what needs it.

## The main window

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/home-dark.webp">
  <img src="images/home-light.webp" width="640" alt="Home: cards to capture, record, copy text, pick a color, draw and measure, then the last captures, what was copied, Keep Awake, the timer and the load of the computer">
</picture>

It opens when you start boomrust, but not at login. Later, choose **Open boomrust** in the menu, or start boomrust again. Everything
that is turned on can be found here, by area. What looks at the screen sends the window away and brings it back afterwards.

**Home** has what you need most often. Click one of the last captures to see what you can do with it, or something that you copied to
copy it again. Keep Awake and the timer start and stop here, and you see how long they still run. Only what is turned on is here. The
button at the bottom has the rest.

On a Mac and on Windows, a click on the icon in the menu bar or the taskbar opens the most important things right there. A right click
opens the menu, which has everything.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/panel-dark.webp">
  <img src="images/panel-light.webp" width="340" alt="The panel: six things to start, Keep awake and Timer with Stop, Places, Details, the last three copies, Open boomrust and Settings">
</picture>

| Do this | Mac | Windows, Linux |
| --- | --- | --- |
| Go to an area | `Cmd+1` to `Cmd+7` | `Ctrl+1` to `Ctrl+7` |
| Search or calculate | `Cmd+K` | `Ctrl+K` |
| Settings | `Cmd+,` | `Ctrl+,` |

### Captures

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/captures-dark.webp">
  <img src="images/captures-light.webp" width="640" alt="The captures as small pictures, and next to them the chosen one with buttons to edit, copy, copy its text, pin, save, show and remove it">
</picture>

Every picture and video that you save with boomrust appears here, the newest first. Choose one, and the card on the right has what you
can do with it: edit it, copy it or the text in it, pin it, or cut a video and make a GIF of it. What you did not save is here as well,
if you turned on [recent captures](#pins-whole-pages-and-recent-captures).

**Remove…** asks whether only the line in the list goes, or the file too, to the Trash. **Clear List…** never touches a file. boomrust
only remembers where it saved something, the last 200 times, and doesn't look through your disk. To turn the list off, go to Settings,
**Captures**, **List saved captures**.

| Do this | Mac | Windows, Linux |
| --- | --- | --- |
| Choose another one | Arrow keys | Arrow keys |
| Edit it | `Return` or a double-click | `Enter` or a double-click |
| Copy it | `Cmd+C` | `Ctrl+C` |
| Remove it | `Delete` | `Delete` |

### Settings

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/settings-dark.webp">
  <img src="images/settings-light.webp" width="640" alt="Settings with four pages. Areas has a switch for each area, and below some of them what belongs to it">
</picture>

Settings is at the bottom of the list, and has four pages. Each change counts at once.

- **Areas** turns whole areas on and off. Below some of them is what needs a switch of its own, such as **Remember what I copy**.
- **Shortcuts** lists everything that can have keys. Click the keys, or **Choose keys**, and press new ones. boomrust asks you to press
  them once more, because another program may catch them. The cross takes them away.
- **Captures** says what happens after a capture, where pictures and videos go, and what the area Captures remembers.
- **General** has the start at login, updates, and the way to take your settings to [a new computer](#a-new-computer).

**More** at the end of a page shows what few people need.

## Screenshots

<img src="images/capture-hover.webp" width="640" alt="A highlighted window, the magnifier with a color, and a line with the keys">

Press **Ctrl+Shift+X**, then drag an area or click a window. On the Mac, that is Control, not Command. You can choose another key
in Settings. On some Linux desktops, you set it in the [desktop's own settings](install.md#linux).

| Then | Mac | Windows, Linux |
| --- | --- | --- |
| Copy | `Return` | `Enter` |
| Save | `Cmd+S` | `Ctrl+S` |
| Edit | `Cmd+E` | `Ctrl+E` |
| Pin on top of all windows | `Cmd+P` | `Ctrl+P` |
| Record as an MP4 video | `Cmd+R` | `Ctrl+R` |
| Cancel | `Esc` | `Esc` |

- **Move the selection** while you drag: hold the space bar. The arrow keys move it by one pixel.
- **A part of a window,** such as a sidebar or a toolbar: hold Option, or Alt on Windows.
- **The last area again:** `R`. **The color under the pointer:** `C`.

### The editor

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/frame-dark.webp">
  <img src="images/frame-light.webp" width="640" alt="The editor with a colored frame around the picture">
</picture>

- Arrows and lines, also bent, dashed or dotted. Rectangles, ellipses, a pen, a highlighter, numbers and a spotlight.
- Text in any font, and other images on top.
- Any color: type or paste a hex value, or take one from the picture with `I`.
- A frame with a background. Crop to a fixed shape or past the edge, rotate or flip.
- Copy the text out of the picture.
- **Hide secrets** with the solid box. The pixels under it are gone from the copy and the file. "Around" hides everything except
  the area.

Press `?` for all keys.

### Pins, whole pages and recent captures

- **Pinned pictures** stay above all windows. Drag one, scroll to resize it, double-click to edit it, right-click for more.
- **A whole page** fits into one picture, if you turn on **Scrolling capture** in Settings under **Captures**. Select the part that scrolls, press
  **Scroll**, and scroll down slowly. The shortcut finishes, and the picture opens in the editor.
- **Recent captures** can come back, if you turn on **Keep recent captures**: the last 20 are in the area Captures, also those that you
  did not save. They are encrypted on
  the disk, and gone when you quit boomrust.

## Recording

Select an area and press **Record**, or choose **Record** in the menu. A bar asks what the video should have. boomrust remembers it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/bar-asks-dark.webp">
  <img src="images/bar-asks-light.webp" width="640" alt="A bar with Computer Sound, Microphone Off, Mouse Pointer, After 3 s and Start Recording">
</picture>

**Start Recording** or `Return` begins, and `Esc` records nothing. While it runs, a small bar shows the time and has **Stop**.
`Ctrl+Shift+X` stops as well, and so does the menu.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/bar-runs-dark.webp">
  <img src="images/bar-runs-light.webp" width="400" alt="A bar with a red dot, the time 0:42 and Stop">
</picture>

A thin frame marks the area. Neither the frame nor the bar is in the video. If you record a whole display, there is no room for them,
so stop with the shortcut or in the menu. Some Linux desktops, such as GNOME, let no program show such a bar. There, the recording starts
at once, with what Settings say under **Captures**, **More**.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/trim-dark.webp">
  <img src="images/trim-light.webp" width="640" alt="A recording with its first and last picture, and handles to cut it">
</picture>

**Edit Last Recording…** in the menu cuts the beginning and the end off.

- It saves a new video next to the old one, at once and without losing quality. What you cut off is not in the new file.
- The start moves in steps of one second, on a Mac of about two.
- **Save as GIF** makes a GIF of up to one minute, for places that show no videos.

## Color Picker

<img src="images/color.webp" width="640" alt="The magnifier over a picture, with the color of the pixel in its middle">

Click anywhere on the screen to copy its color. The arrow keys move by one pixel. A small card then shows the color, and **Open Colors**
leads to everything else about it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/colors-dark.webp">
  <img src="images/colors-light.webp" width="640" alt="The area Colors with a light blue, the same color in four formats, its shades, the last colors, and how well text can be read on it">
</picture>

The area **Colors** shows the color as HEX, RGB, HSL and for Swift, each with a button to copy it. Below are its shades from light to
dark, your last twelve colors, and how well white and black text can be read on it. Click a shade or a color to see all of that for it.

**Last Colors** in the menu has the last eight. Choose one to copy it again. It moves to the top, and the last line shows the
contrast of the top two: from 4.5:1, text in one color can be read well on the other. boomrust forgets the colors when you quit it.

## Screen Ruler

<img src="images/ruler.webp" width="640" alt="Lines from the pointer to the edges of a box, and its size">

Lines go from the pointer to where the color changes, and you see how much room that is. A click copies the size. Or drag over
something to measure that.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/card-size-dark.webp">
  <img src="images/card-size-light.webp" width="430" alt="A card with the size 116 × 56, and the buttons Width, Height and Again">
</picture>

A card next to it shows what was copied. **Width** and **Height** copy only that number, and **Again** measures the next thing.

## Copy Text

Drag over a video, a picture or a window that lets you select nothing, and its text is copied. If there is a QR code, you get what
it says. On Linux, this [needs Tesseract](install.md#linux).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/card-text-dark.webp">
  <img src="images/card-text-light.webp" width="430" alt="A card with the two lines that were copied, and the buttons One Line, Edit and Select Again">
</picture>

A card shows the text, so you see whether all of it is there. **One Line** copies it without the line breaks, **Edit…** opens
[Change Text](#change-text), and **Select Again** starts over.

Such a card goes away by itself after a few seconds, but not while the pointer is on it. It never takes the keyboard, so you can paste
at once. While a recording runs, a short text takes its place, because the card would be in the video.

## Draw on Screen

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/draw-dark.webp">
  <img src="images/draw-light.webp" width="640" alt="Numbers, an arrow and a circle drawn over two windows, and the buttons for drawing">
</picture>

Point at things in a call or a recording. Choose **Draw on Screen** in the menu and draw with the mouse, over everything and on
every display. Whoever sees your screen sees the drawing too, and so do boomrust's own pictures and recordings.

| Do this | Keys |
| --- | --- |
| Pen, arrow, line, rectangle, number | `P`, `A`, `L`, `R`, `N` |
| Keep a line straight or a rectangle square | hold `Shift` |
| Thinner or thicker | `[` and `]` |
| Take back the last one | `Cmd+Z`, or `Ctrl+Z` on Windows and Linux |
| Clear everything | `Backspace` |
| End | `Esc` |

**More** has two more colors, the widths, and a button that moves the bar out of the way.

While you draw, clicks don't reach the apps below. **Done** ends it as well, and so does whatever you started it with: the shortcut,
`boomrust draw`, or the menu, where the line is now **Stop Drawing**. The drawing is not saved.

It doesn't work on GNOME with Wayland, which lets no program draw over the others.

## Snap Windows

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/windows-dark.webp">
  <img src="images/windows-light.webp" width="640" alt="The area Windows with a small screen that shows where a window goes, and a button for each of ten places">
</picture>

Put a window where you want it: in one half or quarter of the screen, over all of it, or in the middle. Open the area **Windows** and
point at a place to see it on the small screen. Click it, and the window that you used before goes there. **Put It Back** takes it to
where it was.

With keys it is quicker, and works in any program. There are none at first: press **Choose Keys in Settings…** and set them for the
places that you need. A good start is `Ctrl+Alt+Left` and `Ctrl+Alt+Right`, if nothing else uses them. Press the same keys again, and
the window goes to the next display.

**On a Mac, this needs the Accessibility permission.** It lets an app control other apps. boomrust uses it only to move and resize
the window in front, and only when you press your keys or use the command. No other tool uses it. macOS asks when you press **Ask macOS**
in the area **Windows**. You can take the permission away in System Settings at any time, and everything else goes on working.

Full-screen windows stay where they are, and a window that has only one size keeps it. On Windows, a program that runs as administrator
can't be moved. On Linux, it works on X11 only: Wayland lets no program move the windows of others.

## Clipboard History

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/history-dark.webp">
  <img src="images/history-light.webp" width="640" alt="The area Clipboard with a list of what was copied, and one text with what can be done with it">
</picture>

The area **Clipboard** shows what you copied, newest first. Choose something and copy it again, pin it so that it stays, or remove
it. You can open a picture in the editor. With a shortcut, a small window with the same list opens over what you are doing.

Type to search, choose with the arrow keys, and `Return` copies the entry again. `Shift+Return` leaves the formatting out.

- **It forgets everything when you quit boomrust.** Until then, text stays in memory, and pictures are encrypted on the disk.
- **Or it stays, if you turn that on.** Then all of it is encrypted on the disk. The key is in the Mac's Keychain, in Windows' data
  protection, or in your Linux desktop's store for passwords. Turning it off deletes what was saved.
- **What a password manager marks as secret is never kept.** But not every program marks its secrets.

## Change Text

Every text in the area **Clipboard** can be changed right there. Press a button under **Change it**: you see the new text at once,
and **Copy** takes it. What you copied first stays as it was.

- **Letters:** upper case, lower case, capitalize words or sentences.
- **Lines:** sort, reverse, join, or remove empty ones, repeated ones and spaces at the edges.
- **JSON:** format or shorten. Numbers and the order stay exactly as they are.
- **Links:** remove the parts that only follow you, or encode and decode.
- **Base64:** both ways.
- **QR code:** show the text to your phone, or copy the code as a picture.

It works without the clipboard history, too. Then the page shows the text that is on the clipboard now.

### Compare two texts

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/history-compare-dark.webp">
  <img src="images/history-compare-light.webp" width="640" alt="Two versions of a text next to each other, with the different words marked">
</picture>

Choose the first text, press **Compare…** and choose the other one in the list. Both are next to each other then, with the
different words marked. **Next** and **Previous**, or the arrow keys, go through the differences. **Done** or `Esc` goes back.

## Text Snippets

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/snippets-dark.webp">
  <img src="images/snippets-light.webp" width="640" alt="The area Clipboard with a list of saved texts, and the text of one">
</picture>

An address, a signature, an answer that you write every week: save it once in the area **Clipboard**, under **Snippets**. Choose it
there and press **Copy**, and you can paste it.

- In a hurry, give it a shortcut in Settings, or choose **Text Snippets** in the menu. A small window opens: type a part of the text
  and press `Return`. It closes by itself.
- `{date}`, `{time}` and `{clipboard}` in a snippet are filled in when you copy it.
- All snippets are in one file that you can read, edit and take with you: `snippets.toml`, next to the settings. It is not
  encrypted, so don't save passwords there.

## Convert Pictures

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/convert-dark.webp">
  <img src="images/convert-light.webp" width="640" alt="The area Files with a list of pictures, their new files, and a choice of format and size">
</picture>

Open the area **Files**, drop pictures anywhere in the window, and choose a format and a size. The list shows how the new files will
be called. Press **Convert**, and they are next to the old ones, which stay as they are. The folder button behind a new file shows
it. The new files don't say where a photo was taken.

## Rename Files

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/rename-dark.webp">
  <img src="images/rename-light.webp" width="640" alt="Six files with their old and new names next to each other">
</picture>

Open the area **Files**, choose **Rename Files**, drop files anywhere in the window, and choose what to change:

| Choice | What it does |
| --- | --- |
| Replace Text | Replaces one text with another. With nothing to replace it with, the text goes away |
| Add Text | Adds a text before or after each name |
| Number | Counts the files, such as `Lake trip 1`. With no new name, the number is before the old one |
| Letters | Small letters, capitals, or a capital at the beginning of each word |

You see the old and the new names next to each other, and nothing changes before you press **Rename**.

- Endings such as `.jpg` stay, and so does the folder.
- No file is ever replaced. If a name is taken or not possible, the line says so, and nothing is renamed until that is solved.
- **Undo** gives the old names back, until you close the window.

## Password Maker

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/passwords-dark.webp">
  <img src="images/passwords-light.webp" width="640" alt="The area Clipboard with a new password, how strong it is, and its length and three switches">
</picture>

Open the area **Clipboard** and choose **Passwords**. There is a new one already: choose how long it should be and what should be in
it, and press **Copy**. Then you can paste it. **Make a Password** in the menu opens the same page.

- boomrust doesn't keep it. Save it in your password manager, or wherever you need it.
- It is marked as a secret on the clipboard, so clipboard histories leave it out. It stays on the clipboard until you copy something
  else.
- If a web page wants a digit or a symbol and there is none, press **New One**.
- The bar shows how strong it is. With 16 signs or more, nobody guesses it.

## Quick Search

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/search-dark.webp">
  <img src="images/search-light.webp" width="640" alt="A search over the main window, with what boomrust can do and the keys for it">
</picture>

In the main window, click **Search or calculate** or press `Cmd+K` (`Ctrl+K` on Windows and Linux), and say what you want to do. Other
words work too: `screenshot`, `cpu`, `left half`, `timer 10 min`, `password`. `Esc` or a click next to it closes it.

Type the beginning of a name, or the first letters of its words, such as `vsc` for Visual Studio Code. `Return` starts the program.
It finds the tools of boomrust too, and it calculates and converts units: `(12 + 8) * 3`, `5 km in miles`. What you type is not kept.

To have it in any program, turn on **Search without this window** in Settings under **General**, and give it a shortcut. A small window opens then, without the main one.

It also calculates with dates, and `Return` copies the result:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/dates-dark.webp">
  <img src="images/dates-light.webp" width="640" alt="The question days until 24 dec, with the result and the full date">
</picture>

| Type | To find out |
| --- | --- |
| `days until 24 dec` | how long it takes. Also `weeks until`, and `since` for a day in the past |
| `today + 90 days` | which day that is. Also with weeks, months and years |
| `2 weeks before 24 dec` | the same from another day. Also `after` and `from`, `in 3 weeks` and `10 days ago` |
| `days between 1 mar and 15 jun` | how far two days are apart |
| `24 dec 2027` | which day of the week it is |

Write the month as a name or the whole date as `2027-12-24`.

## System Monitor

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/system-dark.webp">
  <img src="images/system-light.webp" width="640" alt="System: cards for processor, memory, disk and network, a list of programs, and Keep Awake and the timer with their choices">
</picture>

The computer is slow, or its fan is loud? Open **System** in the main window, or choose **System Monitor** in the menu. It shows how much
of the processor, the memory, the disk and the network is in use, with the last two minutes, and which programs use most. Click
**Memory** or **Processor** above the list to bring the largest to the top. boomrust looks every two seconds, and only while you see it.

A program hangs? Click it and choose **End Program…**. boomrust asks first. If the program doesn't end by itself, **End at Once** ends
it, and what it has not saved is lost. On Windows, programs always end at once.

## Port Finder

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/ports-dark.webp">
  <img src="images/ports-light.webp" width="640" alt="The list of open ports in System, with their programs">
</picture>

Is port 3000 already in use? Choose **Open ports** in **System**, or **Open Ports** in the menu, and type `3000`. You see which program
has it, and whether other computers can reach it. `Return` or **Copy Address** copies the address, such as `localhost:3000`. **End
Program…** ends the program, after a question.

On a Mac you see only the programs that you started. Linux shows the others without a name.

## Keep Awake

Keeps the computer awake for an hour, until a time of day such as 18:00, or until you stop it. Click what you want on **Home** or in
**System**, and **Off** to stop it. **Other…** in **System** takes any time of day, such as `21:30`, or how long, such as `3 hours`. You
see there how long it still takes. The menu and the command `boomrust awake 21:30` do the same.

## Timer

Click 5, 10 or 25 minutes on **Home** or in **System**, and **Off** to stop it. **Other…** in **System** takes any other time, such as
`45 min` or `1h30m`. You see there what is left. The menu, the command line and `timer 25` in [Quick Search](#quick-search) start one too.
When the time is up, you hear a sound, and a message stays until you close it.

The timer doesn't keep the computer awake. If it is asleep at the end, the message comes when it wakes up. For a long timer, turn on
[Keep Awake](#keep-awake) as well.

## A new computer

In Settings under **General**, **Save…** writes your settings and snippets to one file. On the other computer, **Load…** uses them.
Your snippets there stay, and the old settings are kept in `settings-before.toml`.

The file leaves out what is private or belongs to one computer: your folder, your command, the list of your captures, and everything about the clipboard history
and recent captures. Between different systems, the shortcuts stay behind as well.

## Command line

`boomrust --help` shows all commands. On a Mac, make the name known first:

```sh
alias boomrust=/Applications/boomrust.app/Contents/MacOS/boomrust
boomrust picture.png       # edit a picture
boomrust capture --copy    # capture and copy at once; also --save
boomrust recent            # find a recent capture, if they are kept
boomrust record            # choose an area and record it
boomrust draw              # draw on the screen, or stop it
boomrust snap left         # move the window in front, "back" puts it back
boomrust trim video.mp4    # cut the beginning and the end off a video
boomrust rename            # give many files new names
boomrust password          # make a password
boomrust color             # click a color to copy it
boomrust measure           # click or drag to copy a size
boomrust text              # select an area to copy its text
boomrust history           # show what you copied before
boomrust awake 1h          # keep the computer awake for an hour, "off" stops it
boomrust awake 18:00       # ... until six in the evening
boomrust timer 25m         # say when 25 minutes are over, "off" stops it
boomrust --help            # everything else
```

On Windows, in PowerShell:

```powershell
Set-Alias boomrust "$env:LOCALAPPDATA\Programs\boomrust\boomrust.exe"
boomrust capture --copy
```

On Linux, `boomrust` works as it is. It also has `boomrust clipboard` and `boomrust quit`.
