# What boomrust is

This describes version 0.1: what it does, the limits it keeps, and why it is built this way. The [guide](docs/guide.md)
shows how to use it, [AGENTS.md](AGENTS.md) how to work on it, and [docs/design.md](docs/design.md) how it looks.

## Goal

A small toolbox for everyday use on macOS, Windows and Linux. It has eighteen tools, and each can be turned on and off:

- **Screenshots:** capture a part of the screen, draw on it, copy, save or pin it.
- **Recording:** record a part of the screen as a video.
- **Color Picker:** click anywhere on the screen to copy its color.
- **Screen Ruler:** measure anything on the screen in pixels.
- **Copy Text:** copy the text or the QR code in a part of the screen.
- **Draw on Screen:** draw over everything, for a call or a recording.
- **Snap Windows:** put the window in front in a half, a quarter or the whole screen, with the user's own keys.
- **Change Text:** tidy up copied text: letters, lines, JSON and more.
- **Convert Pictures:** save pictures as PNG, JPEG or WebP, also smaller.
- **Rename Files:** give many files new names at once.
- **Password Maker:** make a password that nobody guesses.
- **Port Finder:** see which program has a port open, and end it.
- **Quick Search:** find a program and start it, or calculate.
- **Text Snippets:** save texts that are needed often, and copy them.
- **System Monitor:** see how busy the computer is, and with which programs.
- **Clipboard History:** find, pin and copy again what was copied before.
- **Timer:** say when the time is up.
- **Keep Awake:** stop the computer from going to sleep, for a while or until the user stops it.

What counts for all of it:

- **Fast, light and small come first.** A feature that breaks a [limit](#speed-memory-and-size) waits until it fits.
- From shortcut to finished screenshot in a few seconds.
- It works offline, without an account. Only the check for updates needs a network.
- Standard behavior and standard tools over clever ones.

## Systems

| System | Versions | Processors | File |
| --- | --- | --- | --- |
| macOS | 15.2 and later | Apple silicon | Disk image |
| Windows | 10 (2004) and 11 | x64 and ARM64 | Installer for each |
| Linux | glibc 2.39 or later, such as Ubuntu 24.04 and Debian 13. X11, or Wayland with GNOME, KDE Plasma or Sway | x64 | `.deb` and `.tar.gz` |

Which of these were really tried is in the [measurements](docs/measurements.md#not-tested).

## Features

### Main window

- Opening boomrust again, its Dock icon or **Open boomrust** in the menu shows one window with seven areas: Home, Captures, Colors,
  Clipboard, Files, Windows and System. Settings is at the bottom, and the search at the top.
- Home starts what people need most often. Below that are the last four captures, the last five copies, Keep Awake and the timer with
  their choices and what is left, and how busy the processor and the memory are. Each part is there only while its tool is on.
- Without the clipboard history, Home says what it would do and offers to turn it on.
- boomrust looks at the computer's load only while it is on the screen. Each area has what belongs to it. An area disappears when none of its tools is on.
- For something that looks at the screen, the window goes away, and comes back when that is over. Shortcuts open it
  only for what has its place there.
- It is one process, which ends when the window closes.
- **Captures** shows the pictures and videos that boomrust saved, and the recent ones if they are kept, the newest first. All, only
  pictures or only videos. Next to them is a card for the chosen one: edit, copy, copy its text, pin, save as another file, show the
  file. For a video: cut it or make a GIF.
- It has a list of the last 200 files that boomrust saved, and never searches the disk. Files that are gone are left out.
- Removing one takes it from the list. The file only goes to the trash if the user chooses that in the question.
- The list stays on this computer, is in no log, and can be cleared and turned off.

### Tools

- Settings is a page of the main window with four pages of its own: Areas, Shortcuts, Captures and General. If a shortcut can't work,
  it opens with Shortcuts.
- Areas has one switch for each area, which turns everything in it on and off. Only what needs its own has one below: remembering
  what is copied, because that listens. A permission that is missing is asked for there too.
- People who chose single tools before keep them. The area then says what of it is still off, and offers to turn that on.
- Shortcuts has everything that can have keys, by area. A click on the keys changes them, and the next step is said right below.
- What few people need is behind **More**.
- All tools are equal: lists show them by name, and the menu has one line for each, in the same order.
  For somebody new, everything is on, except for what listens to copies and what the computer can't do.
- A switch works at once. The settings of a tool stay while it is off.
- Off means off: the tool has no entry in the menu, no shortcut and no place in the main window, asks for no permission, and nothing
  of it runs. If all are off, boomrust listens for no keys.
- Each works without the others. Without Recording, the capture screen has no **Record**. Without Screenshots, it only records.
- If a command asks for a tool that is off, boomrust says so and where to turn it on.

### Menu bar or taskbar

- One copy runs at a time. Starting boomrust again does not add a second icon.
- On a Mac and on Windows, a click on the icon opens a small panel: capture, record, copy text, pick a color, draw and measure,
  keep awake and the timer with their buttons, how busy the computer is, the last three copies, and the ways to the main window,
  to Settings and to quit. It has only what is turned on. `Esc`, a second click or a click elsewhere closes it.
- A right click opens the menu. While something is recorded, captured or drawn, every click does, because the panel would be in the
  picture. VoiceOver opens the menu too. On Linux, the icon has only the menu.
- The menu can capture, also after 3, 5 or 10 seconds, record, edit the last recording, show recent captures, pick a color, measure the screen, copy text, draw on the screen, change copied text, convert pictures, rename files, make a password, show the open ports, open the quick search, show the text snippets, show the system monitor, show and clear what was copied, start and stop a timer, keep the computer awake, open an image, edit the image on the clipboard, turn common
  options on and off, open Settings, and quit. What there is only for screenshots is in a menu of its own,
  **Screenshots**. It has only what the tools that are on can do. Its first line opens the main window. It can show the last saved file in Finder or Explorer, also after a restart.
- On Linux, some desktops have no place for the icon. There, opening boomrust again shows the main window, and the command line
  does everything else.
- Who starts boomrust by hand sees the main window. A start at login, after an update or for a command opens none.
- It can start at login. That is off until the user turns it on. On a Mac, it can also show a Dock icon.

### Shortcuts

- `Ctrl+Shift+X` starts a capture on all systems, on the Mac with Control and not Command. Somebody who chose another key
  keeps it.
- New keys are set by pressing them. boomrust then asks for them once more and confirms that they arrived, because some
  apps catch keys without the system reporting a conflict.
- If the system refuses a shortcut, boomrust says so and keeps the old one.
- If the system uses a key itself, such as `Cmd+Shift+4` on macOS or `PrtSc` alone on Windows 11, boomrust says so, opens
  the right settings page and notices when the key is free.
- On Wayland, only the desktop can give out shortcuts. If it does, it asks the user, and boomrust shows the keys it got.
  If it doesn't, boomrust says so and shows the command to set in the desktop's settings.
- Two more shortcuts can copy or save as soon as something is selected. The main one can do that too.
- Recording can have a shortcut of its own, which goes straight to choosing the area. It has none at first.
- No two shortcuts can have the same keys. boomrust says which one has them already.
- A shortcut can wait before the capture, with a visible countdown.

### Permission on a Mac

- It needs one permission, Screen Recording. Only [Snap Windows](#snap-windows) needs a second one, and asks for it by itself.
- boomrust checks the Screen Recording permission before every capture. Without it, macOS returns a picture with no windows
  and no error.
- If it is missing, boomrust does not capture. It explains why, asks macOS for it, and has a button to the right page in
  System Settings. Afterwards it offers a restart if it needs one.

### Capture screen

- It freezes the display under the pointer, on Linux all of them. A drag selects an area, a click a window.
- With Option on a Mac or Alt on Windows, a click selects a part of a window, such as a sidebar. Scrolling makes the part
  larger or smaller.
- It shows the size in pixels, highlights the window under the pointer, and has a magnifier with the pixels and their
  color. Keys turn the highlight and the magnifier on and off, and boomrust remembers that.
- Arrow keys move and resize the selection by 1 or 10 pixels. Holding space while dragging moves all of it.
- After selecting: copy, save, edit, pin, record or cancel, with buttons and keys. The buttons can be icons.
- On Wayland, no app may see where other windows are. There, a click selects the whole display, and holding Alt still finds a part of it.
- One key copies the color under the pointer, also with the color picker off. Another selects the last area on this display again, also after a restart.
- The mouse pointer can be in the picture. That is off at first.
- Several displays and displays at different scales work.

### Color picker

- The menu, a shortcut of its own or the command line starts it.
- The capture screen opens as it is, not darkened, with the magnifier and without a selection. A click copies the color of
  the pixel under the pointer. The arrow keys move by 1 or 10 pixels, and Return takes that pixel.
- Colors are copied as HEX, RGB or HSL, as style sheets write them, or for Swift. The magnifier shows the same numbers.
- The area **Colors** in the main window shows the color in all four formats, with a button to copy each, eleven shades from nearly
  white to nearly black, the last twelve colors, and the contrast of white and black text on it, in numbers and in words. Clicking a
  shade or a color shows all of that for it. For the keyboard, the shades are one group and the last colors another, and `Return` copies.
- A color can also be picked while a recording runs.
- A card next to the pixel shows the color that was copied, and leads to the area Colors or to the next color.
- Such a card, also of the ruler and of Copy text, goes away after 8 seconds unless the pointer is on it. It never takes the keyboard
  and is in no picture or recording of boomrust. Without confirmations there is none.
- The menu has the last eight colors, each with a small square. Choosing one copies it again and moves it to the top. A line
  below shows the contrast of the top two, as WCAG 2 defines it and never rounded up, and whether it is enough for text.
- They are only in memory, and gone when boomrust quits or the tool is turned off.

### Screen ruler

- The menu, a shortcut of its own or the command line starts it.
- The capture screen opens as it is, not darkened, with the magnifier. Lines go from the pointer left, right, up and down to
  where the color changes. The magnifier shows how wide and high that is.
- A click copies the size, for example `320 × 48`. The arrow keys move by 1 or 10 pixels, and Return copies.
- Dragging measures the area instead, and copies its size when the button goes up.
- Sizes are in pixels. Or they are in points, as apps and web pages count on a display with a scale.
- It also works while a recording runs. Nothing but the size is kept.
- A card next to what was measured shows the size. Its buttons copy only the width or the height, or measure again.

### Copy and save

- A copied picture can be pasted into chats, documents and image editors.
- Files are PNG, JPEG with a chosen quality, or WebP. boomrust asks where to save, or always uses one folder.
- File names hold the date and time. An existing file is never replaced without asking.
- What is shown, copied and saved has the same pixels, except that JPEG loses some detail.
- A copy or save is confirmed briefly. That can be turned off, but a failure always shows, with its reason.
- A command of the user can run after each copy or save, with the path of the picture. If it prints a link, boomrust copies
  the link.
- The system's own sounds can play. They are off at first.

### Pinned pictures

A selection or an edited picture can stay on top of all windows. It can be moved, resized, copied, saved, edited and closed.

### Editor

- It opens a capture, an image file or the image on the clipboard.
- **Draw:** arrows and lines, also bent, dashed or dotted; rectangles and ellipses, also filled or round; pen, highlighter,
  text in any installed font, numbers that count on, and a spotlight.
- **Hide:** a solid box, blur or pixelation, on an area or around it. What was hidden is gone from the copy and the file.
  boomrust says that the solid box is the safe choice, because blur and pixelation can sometimes be reversed.
- **Change the picture:** crop freely or to a fixed shape, also past the edge; rotate by 90 degrees; flip; put other images
  on top; add a frame with a color or gradient, padding, round corners and a shadow.
- **Colors and sizes** can be typed. A color can also come from the picture. Each tool remembers its style.
- Everything added can be selected, moved, resized, duplicated, reordered and deleted. Undo and redo cover every change.
- Every tool has a key, and a panel lists them all. Text works with input methods, such as those for Japanese and Chinese.
- Closing with changes that were not copied or saved asks first.

### Copy text

- The menu, a shortcut of its own or the command line starts it. The user selects an area or a window,
  and its text is on the clipboard. boomrust says how many lines it copied, or that it found nothing.
- A card next to the area shows the text, up to five lines of it. Its buttons copy it as one line, change it, or select again.
- If there is a QR code in the area, what it says is copied instead. boomrust shows it, but never opens a link from it.
- It also works while a recording runs. The editor can copy the text of a picture, too, also with this tool off.
- Text is read with the system's own engine. boomrust downloads nothing. Linux has no engine of its own, so boomrust uses
  Tesseract there if it is installed, and else says how to install it. QR codes need no engine.

### Draw on screen

- The menu, a shortcut of its own or the command line starts it, and each of them ends it too.
- A see-through window covers each display, and all of them show the same drawing. On a Mac the menu bar stays free, on Windows the
  taskbar and on Linux the panels.
- There are a pen, arrows, lines, rectangles and numbers that count up, in six colors and three widths. The last one can be taken back,
  and all of it can be cleared. The bar names its tools and has four colors. Two more, the widths and a button that moves the bar to
  the other edge are behind **More**.
- Esc and a button on each display end it. A window that doesn't answer is ended after 1.5 seconds. It also ends with boomrust itself,
  when the displays change, and before boomrust opens any other window or message.
- Captures and recordings show what is drawn. Nothing of it is kept.
- While nothing is drawn, it needs no processor time.
- Where the desktop can't put a window above all others (GNOME on Wayland) or has no see-through windows (X11 without a compositor),
  Settings says so.

### Snap windows

- It has no keys until the user sets them. The command line can do the same.
- The window in front goes to the left, right, top or bottom half, a quarter, the whole free part of the screen, or its middle.
  Panels, the Dock and the taskbar stay free. The same keys again take it to the next display.
- The area **Windows** in the main window has a button for each of the ten places, with its keys, and a small screen that shows where
  a window goes before anything moves. The main window makes room, the window that was used before it moves, and it comes back.
- **Put the window back** takes it to where it was before the first of these steps. boomrust remembers that for the last 50 windows,
  only in memory, and forgets it when the tool is turned off.
- Full-screen windows stay where they are. A window with only one size is moved, but keeps its size.
- On a Mac, it needs the Accessibility permission. boomrust says why, and macOS is asked only after the user presses the button for it.
  No other tool uses this permission, and all of them work without it.
- boomrust reads the place, the size and the state of the window in front, and nothing else about it. It keeps no name and no title,
  and does not look at the mouse or at other keys.
- On Windows, a program that runs as administrator can't be moved, and boomrust says so.
- On Linux, it works on X11. Wayland lets no program move the windows of others, and Settings says so.

### Change text

- It is a part of the area **Clipboard** in the main window, and the menu, a shortcut of its own or the command
  line opens that.
- Each text there has buttons under **Change it**: eight for what is needed often, and the others behind **More…**. Pressing one
  shows the new text at once, and **Copy** or `Return` copies it. For the keyboard the buttons are one group, and the arrow keys go
  through it. **As it is** shows the text as it was copied. boomrust never pastes by itself.
- Changes: upper and lower case, capitalize words or sentences, remove spaces at the edges, empty lines or repeated lines,
  sort, reverse and join lines, format and shorten JSON, encode and decode Base64 and links, and remove the parts of links that
  only follow people.
- **QR Code** shows the text as a code, up to 2,953 bytes, and copies it as a picture.
- **Compare…** asks for the other text, which is chosen in the list. Both are next to each other then, line by line, with the
  different words marked. Buttons and the arrow keys go from one difference to the next, and **Done** or `Esc` goes back. It
  compares up to 200,000 lines.
- JSON keeps its numbers, texts and order letter by letter. If something is wrong with it, the page says in which line.
- What can't be changed is not copied, and the page says why.
- Without the clipboard history, the page shows the text that is on the clipboard now, and the one before for comparing. They
  are only in the memory of this window. It reads the clipboard only when the page opens or the window comes to the front, takes
  text up to 1 MB, and leaves alone what a program marks as secret.

### Convert pictures

- It is a page in the area Files. The menu, a shortcut of its own or the command line opens it there.
- Pictures are dropped anywhere in the window or chosen in a dialog, several at once. boomrust reads PNG, JPEG and WebP, and writes the same.
  WebP keeps every pixel, as PNG does. JPEG has the quality from Settings, and shows clear parts on white.
- The longest side can be 2560, 1920 or 1280 pixels. The proportions stay, and smaller pictures are not enlarged.
- Each new file is next to the old one, with the same name and the ending of its format. If there is one already, it gets a number.
  boomrust never replaces or deletes a file here.
- The new file has the colors as sRGB, and nothing about the camera, the time or the place.
- The list shows how each new file will be called, and afterwards its old and new size. A button shows it in the file manager.
- What can't be converted says why, and the others go on.
- The main window does not close in the middle of a file. It closes by itself after that.

### Rename files

- It is a page in the area Files. The menu or the command line opens it there. It has no shortcut.
- Files are dropped anywhere in the window or chosen in a dialog, up to 5,000. Folders are left out, and the window says so. A link gets a new
  name itself, not the file that it leads to.
- One rule at a time: replace a text, add a text before or after the name, count, or change the letters to small, capital or a
  capital at the beginning of each word. The ending, such as `.jpg`, always stays.
- The old and the new names are next to each other. Nothing on the disk changes before the button is pressed, and what is shown is
  what happens: if something in the folder has changed since then, nothing is renamed and the window says so.
- Two files with the same new name, a name that another file has, and a name that the system does not allow stop everything before
  the first file. On a Mac and on Windows, small and capital letters count as the same.
- boomrust never replaces a file here, not even one that appears at the same moment. Only names change, never the folder.
- If one file can't be renamed, all get their old names back. Where that is not possible either, the window says which files have
  which name now.
- Undo gives the old names back, several steps, until the window closes. The window does not close between two files.

### Password maker

- It is a page in the area Clipboard. The menu or the command line opens it there. It has no shortcut.
- The password has 8, 12, 16, 20 or 32 signs: letters, and if wanted digits and symbols. It can leave out signs that look like each
  other: `0`, `O`, `1`, `l` and `I`. At first, it has 20 signs of all kinds. A bar and a word say how strong it is.
- The random numbers come from the system, and each sign is as likely as every other one. So a short password can be without a digit
  or a symbol. **New One** makes another.
- `Return` or a button copies it, and the page says so. On the clipboard, it is marked as a secret in the way of each system, so that boomrust's own
  history, those of Windows and KDE, and those of most other programs leave it out. Without that mark, it is not copied.
- boomrust writes no password to the disk or the log, and keeps none after its page is left.

### Port finder

- **Open ports** in the area System lists the TCP ports on which programs wait for others. The menu, a shortcut of its
  own and the command line open it there, with the keyboard in the search.
- Each line has the port, the program with its number, and whether other computers can reach it. A firewall can still be in between, and
  boomrust does not look for one. The search finds the beginning of a port, a part of a name, or an address such as `localhost:3000`.
- `Return` or a button copies the address, and the page says so. **End Program** asks first, and names all ports of the program.
- Right before that, boomrust looks whether this program still has this port, so it never ends another one.
- The list is read when it is shown, when the window comes to the front, and after a program was ended.
- What the system does not tell is left out: macOS shows only the programs of the user, and Linux shows the ports of others
  without a name.

### Quick search

- In the main window, it is always there: the field at the top or `Ctrl+K` (`Cmd+K` on a Mac) opens it over the page. As a small
  window for use in any program, it has its own switch. The menu, a shortcut of its own or the command line opens that.
- Before anything is typed, it lists what boomrust can do, with the keys, and the last line has examples of what else to type.
- It finds the installed programs and the tools of boomrust that are on. It does not find files, because every system already has
  a search for them.
- What is typed can be the beginning of a name, of its words, their first letters, or a part of it. The better it fits, the
  higher it is. If two fit equally well, a tool of boomrust comes first, and then the alphabet decides.
  The tools are also found by other words for them, such as `screenshot`, `ocr` or `cpu`, and a word such as `left half` finds the
  places for a window.
- `Return` opens it and closes the search. In the main window, a copied result stays in view for the next one. A tool that takes a picture of the screen starts when the window is gone.
- It calculates with `+ - * / ^ %` and brackets, and `Return` copies the result. The decimal sign is a point.
- It turns one unit into another: `5 km in miles`, `72 f in c`, `3 GB in MB`. It knows length, area, volume, weight, speed, time,
  data, temperature, energy and pressure. There are no currencies, because their rates would come from the internet.
- It calculates with dates: `days until 24 dec`, `weeks since 1 may`, `today + 90 days`, `2 weeks before 24 dec`, `24 dec - today`. The
  month is a name, or the date is written as `2026-12-24`, because nobody can say what `3/4` means. Without a year, it is the next
  such day, or with `since` the last one, and the result says which day that is. There are no hours and no time zones.
- It looks for programs when the window opens and when it comes to the front, and only then.
- Nothing that is typed or opened is kept.
- On Linux, it follows the desktop's own rules for which programs a list should show. Programs for the terminal are left out.

### Text snippets

- It is a page in the area Clipboard. The menu, a shortcut of its own or the command line opens a small window with
  the same, for quick use in another program.
- Both list the saved texts by name, with the text of the chosen one next to it. The search looks in names and texts, and shows
  matching names first. `Return` copies one. The small window closes then, and the page says what was copied. boomrust never pastes
  by itself.
- Snippets can be added, edited and deleted in both. What is not saved yet stays while the main window is away for a capture. Without a name, one is called like its first words. Before something typed is
  lost, and before one is deleted, boomrust asks.
- `{date}`, `{time}` and `{clipboard}` are filled in when it is copied: `2026-12-27`, `18:30`, and the text that was copied before.
- They are in `snippets.toml`, next to the settings, and people can edit it. Comments and unknown entries in it stay. boomrust
  never writes to a file that it does not understand, and says what is wrong.
- A snippet can have 10,000 bytes, and there can be 2,000 of them.

### System monitor

- The area System shows it, and the menu, a shortcut of its own and the command line open it there.
- It shows the processor, the memory, the disk with the user's files, and the network, received and sent. Small charts show the last
  two minutes, except for the disk. A low window has no charts, so that the list keeps its room.
- It shows the 40 programs that use most, by processor or by memory. The search finds the others. All copies of a program count
  together. The share of the processor is of the whole computer, so all programs together have at most 100%.
- macOS and Windows say nothing about some programs of the system or of other users. They are not in the list, but count above it.
- **End Program** asks first, and ends all copies of the program. On macOS and Linux they are asked to end, so they can still save
  something. If one still runs after 3 seconds, the page says so and offers to end it at once. On Windows it always ends at once.
  boomrust does not end itself this way.
- It looks every two seconds while System or Home is on the screen, and keeps and sends nothing.

### Scrolling capture

- **Scrolling capture**, in Settings under Captures, is off at first. With it, the capture screen has a button **Scroll**.
- The user scrolls down in the selected area, and boomrust puts what it sees together into one picture. Bars that stay at
  the top or the bottom are in it once. Scrolling up again changes nothing.
- A hint next to the area says what to do. If the user scrolls too fast, it says so, and going back a little is enough.
- The shortcut or the menu finishes, and the editor opens with the picture. It can be 30,000 pixels high.
- boomrust never scrolls by itself, and looks at the screen only until the user finishes.

### Recent captures

- **Keep recent captures**, in Settings under Captures, is off at first. With it, boomrust keeps the last 20 captures that
  were copied, saved, pinned or edited, and at most 200 MB of them. The menu and `boomrust recent` show them.
- It keeps what was captured, not what the editor made of it. The same capture is there only once.
- `Return` copies one, and `Cmd+E` opens it in the editor. One or all can be removed.
- They are encrypted on the disk, with a key that is only in memory. All are gone when boomrust quits or the setting is
  turned off. What a crash leaves behind can't be read, and the next start deletes it.

### Clipboard history

- It is off until the user turns it on. While it is on, boomrust keeps texts with their formatting, links and pictures that any program copies.
  Files are not kept.
- The area **Clipboard** in the main window has a search field and a list, with pinned entries on top and then the newest first.
  Next to it is the chosen entry, with buttons to copy, pin and remove it, and to open a picture in the editor. The arrow keys
  choose, `Return` copies, and `Shift+Return` copies without the formatting. boomrust never pastes by itself.
- The menu, a shortcut of its own or the command line opens the same list in a small window over other programs.
- **Clear Clipboard History** in the menu, or **Clear History…** on the page after a question, removes everything that is not
  pinned.
- It keeps 200 entries for 7 days and 200 MB of pictures. All three can be changed. Whatever the settings say, texts need at
  most 2 MB of memory, one text at most 1 MB, and a picture above 50 MB is not kept. The oldest entries go first. Pinned ones
  stay, and can use half of the room.
- Everything is gone when boomrust quits or the tool is turned off. Until then, texts are only in memory. Pictures are
  encrypted on the disk, with a key that is only in memory. What a crash leaves behind can't be read, and the next start
  deletes it.
- **Keep after quitting** is off at first. With it, the whole history is also an encrypted file, and its key is in the Mac's
  Keychain, in Windows' data protection, or in the Secret Service on Linux. Without such a store, the setting is not
  available and says why. Turning it off deletes that file and the key at once.
- **Clean links** is off at first. With it, a link that is copied from the history has no parts that only follow people,
  such as `utm_source`. The entry itself stays as it was.
- A picture can be opened in the editor.
- A text can be shown as a QR code, up to 2,953 bytes.
- What a program marks as secret is never kept. Settings say that not every program does that. The log never says what was
  copied.
- On a Mac, boomrust looks twice a second whether something was copied, because macOS tells nobody. On Windows and Linux, the
  system tells it. GNOME with Wayland does not let programs see that at all, and there the tool can't be turned on.

### Timer

- The menu offers 5, 10, 15, 30 and 60 minutes. Quick search and the command line take any time from a second to a
  day: `timer 25`, `90s`, `1h30m`. A number alone means minutes. It has no shortcut.
- One timer runs at a time. A new one takes its place.
- While it runs, the menu shows the time that is left whenever it is opened. No clock runs for that.
- At the end there is a sound, also if the sounds for captures are off, and a message that stays until the user closes it. During a
  capture, the message waits.
- The end is a time of day. If the computer sleeps then, the message comes when it wakes up, and says how late it is. The timer
  does not keep the computer awake.
- It ends with boomrust. While it runs, boomrust does not restart for an update by itself.

### Keep awake

- The menu offers 1 hour, 2 hours, until a time of day and until the user stops it. It has no
  shortcut.
- The time of day is 18:00 at first, and the card of Keep Awake changes it in steps of half an hour. The command line takes any time, also as
  `6pm`. If it is over for today, it counts for tomorrow, and boomrust says so. In a night when the clocks change, it can be an
  hour off.
- While it runs, the icon has a dot, and the menu shows the time that is left whenever it is opened. No clock runs for that.
- The display stays on as well. A setting lets it turn off.
- The time is a time of day. If the computer slept in between, for example because it was closed, it does not get longer.
- It ends with boomrust, also after a crash. The system itself takes care of that. While it runs, boomrust does not restart
  for an update by itself.
- It stops only the sleep that comes from doing nothing. A closed laptop sleeps, and so does a computer that the user sends to
  sleep. Windows also ends it on laptops with Modern Standby that run on battery, some minutes after the display turns off.
- On Linux, boomrust asks the session of GNOME, the power management of KDE or Xfce, or else logind. logind knows only one
  kind of rest, so there the display stays on in any case.

### Screen recording

- It records a selected area as an MP4 video (H.264) with the system's own encoder, 30 pictures a second, with the mouse
  pointer.
- A bar next to the selection asks before each recording: computer sound, microphone, mouse pointer, and whether it starts after three
  seconds. It remembers the choices. `Return` starts and `Esc` records nothing.
- While it runs, a bar outside the selection shows the time and has **Stop**. Without room for it, or where a desktop can't show it,
  the shortcut and the menu stop the recording.
- The computer's sound and the microphone can be added. Both are off at first.
- The menu bar or taskbar shows that a recording runs and for how long. The menu or the shortcut stops it.
- On Linux, opening boomrust again stops it too, because some desktops have no place for an icon. The encoder is the
  system's. If it is missing, boomrust says how to install it.
- It is saved like a screenshot. If recording fails or the disk is full, boomrust says so and keeps what can be played.
- A window cuts the beginning and the end off the last recording, or off another MP4 video. It shows the first and the last
  picture that stay. Handles move with the mouse, and with the arrow keys, Home and End.
- It saves a new file next to the old one, without encoding again. What was cut off is not in it.
- The same window can save what stays as a GIF: ten pictures a second, at most 960 pixels wide or high and one minute long.
  It shows how far it is, and can be stopped.

### Settings

- Each change is saved at once, as TOML in the system's usual folder. Edits by hand, comments and unknown entries stay.
- A bad value falls back to its default. A file with a syntax error is never overwritten, and boomrust says so.
- General can save the settings and the snippets as one file, for another computer, and load such a file. Loading asks first. It replaces
  the settings and adds the snippets that are new. The old settings stay in `settings-before.toml`, next to the others.
- The file has no comments, and not what belongs to one computer or is private: the folders, the command, the log, and everything about
  the clipboard history and recent captures. If a file has them, boomrust ignores them. Shortcuts from another system are ignored too.
- Somebody new sees the main window with all areas, and Home asks what to do first: capture, find what was copied, or arrange windows.
  Where one of them can't work, another takes its place. Each starts the real thing. After that, Home is as always.
- The permission to see the screen is asked for when somebody captures, in the window where that was clicked.

### Updates

- boomrust can look for a newer version once a day. That is off until the user turns it on, at the first start or in
  Settings. A button there looks at once.
- If there is one, the menu and Settings say so. Nothing is downloaded before the user clicks.
- On a Mac, and on Windows with the installer, that click gets it and puts it in place. boomrust restarts once no capture,
  recording, editor or pinned picture is open, and says which version it is now.
- On Linux, or if boomrust can't replace itself, the click opens the download page.
- Only an update with the right signature is used, and never an older version.

### Command line and log

- The program can open or choose a picture, start a capture, copy or save it at once, record, open Settings and print its version.
- A log holds only times and sizes. It is off at first.

## Not included

- **Linux on ARM64.**
- **Wide-gamut and HDR colors.** Pictures are converted to sRGB, so colors beyond that are lost.
- **Updates without a click,** and updates inside boomrust on Linux.
- **Not planned:** cloud storage, sharing links, plug-ins.

## Technology

boomrust is written in Rust. `Cargo.toml` has the versions.

| Job | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Editor, Settings, clipboard history, changing text, converting, open ports, first start | `gpui` | `gpui` | `gpui` |
| Capture screen and pinned pictures | AppKit | GDI | X11 with `x11rb`, Wayland with `wayland-client` |
| Screen capture | ScreenCaptureKit | GDI | X11, `wlr-screencopy`, KWin or the desktop portal |
| Recording | ScreenCaptureKit | Windows.Graphics.Capture and Media Foundation | the system's GStreamer, with the desktop portal and PipeWire on Wayland |
| Text recognition | Vision | Windows.Media.Ocr | Tesseract, if installed |
| Clipboard | AppKit | Win32 | X11 or Wayland |
| Moving windows | Accessibility | Win32 | X11 |
| Dialogs | AppKit | Win32 | the desktop portal |
| Icon and menu | `tray-icon` | Win32 | StatusNotifierItem over D-Bus with `zbus` |
| Global shortcut | `global-hotkey` | Win32 | X11, or the desktop portal |
| Start at login | `auto-launch` | Registry | autostart folder |

- Apple's APIs are called through the `objc2` libraries, Windows' through `windows`.
- On all systems, `image` and `png` read and write files, `moxcms` converts colors, `tiny-skia` draws on the picture,
  `toml_edit` keeps the settings file, and `unicode-segmentation` finds whole characters and words in text.
- `chacha20poly1305` encrypts the clipboard history on the disk. `qrcodegen` draws its QR codes.
- **The capture screen does not use GPUI,** because that opened too slowly and kept too much memory
  ([measurements](docs/measurements.md#why-gpui-does-not-draw-the-capture-screen)).
- **There is no component library.** The app needs only a few controls.

The reasons for smaller choices are in [docs/decisions.md](docs/decisions.md).

### License

boomrust is under the GNU General Public License, version 3 only ([why](docs/decisions.md#license)). Every download has the
license text and the notices of the libraries, and Settings says where the source code is.

### Rules for libraries

- GPUI and every other library come from crates.io, unmodified. Only the shared design is from [boomdesign](https://github.com/d-lundy/boomdesign).
- Their license fits the GPL and allows more than it: MIT, Apache-2.0, BSD, ISC, MPL-2.0, Zlib or Unicode-3.0. [NOTICE](NOTICE) has the license text of each one.
- Every new library must earn its place: what it adds to the app's size belongs in the pull request.

## Speed, memory and size

A change that breaks a limit needs a decision, not just a note. [docs/measurements.md](docs/measurements.md) has the measured
values.

| What | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Disk image, installer or package | 4 MB | 5 MB | `.deb` 7 MB, `.tar.gz` 8.5 MB |
| Installed app | 7.05 MB | 10 MB, without the uninstaller | program 19 MB |
| Memory, tray only, also 5 seconds after the last window closed | 20 MB | 20 MB | 20 MB |
| Memory, editor with an 892x632 image, at rest | 120 MB | 120 MB | not set yet |
| Memory, same editor, while drawing | 260 MB | 120 MB | not set yet |
| CPU while idle | 0 | 0 | 0 |
| Shortcut to visible capture screen, median | 100 ms | 120 ms | 100 ms |
| Selection to open editor | 200 ms | 200 ms | not set yet |
| Shortcut to visible clipboard history | 200 ms | 200 ms | not set yet |

Why some differ:

- **Memory while drawing:** Apple's graphics driver alone adds about 193 MB to any program that draws with Metal.
- **Sizes on Windows:** about 2 MB of each installer is Inno Setup itself, and GPUI brings more code of its own there
  ([details](docs/measurements.md#why-the-sizes-are-larger-than-on-the-mac)).
- **Capture screen on Windows:** on the x64 PC, about 65 ms pass until Windows has handed over the picture. boomrust can't
  make that faster ([details](docs/measurements.md#how-fast-the-capture-screen-opens)).

- **Sizes on Linux:** GPUI brings its own drawing, text and window code there, which the other systems have built in.
- **Not set yet:** these need a computer with a graphics card, and Linux was only tested on virtual desktops so far.

What keeps boomrust inside them:

- The process in the menu bar or taskbar never loads GPUI. Each window is a process of its own, so closing it gives all its
  memory back.
- Nothing polls, except for the clipboard history on a Mac, only while it is on, and the system monitor, only while System or Home is on the screen. After ending a program, boomrust looks
  for three seconds whether it is gone. The app sleeps until a key, click or system event. With the check for updates on, one timer a day wakes it
  too, or one an hour while GitHub can't be reached.
- It bundles only the icons it shows, and uses the system's font.
- The release build fails if a download or an app is too big. Memory and speed are measured by hand before a release.

## Accessibility

Every control works by keyboard and has a name for screen readers. Messages and errors are read
aloud when they appear. Text has enough contrast in light and dark, and contrast themes of Windows are followed.

## Privacy and security

- boomrust makes no network requests, unless the user turns on the check for updates or presses its button. Then it reads
  one small file from its page on GitHub, once a day. GitHub sees the address of the computer and the word "boomrust", as
  for any visit.
- Every update is signed with a key that only the owner and the release workflow have. boomrust checks the signature, the
  size and the SHA-256 before it opens anything ([details](docs/decisions.md#updates)).
- Captures stay in memory unless the user copies or saves them, or keeps [recent ones](#recent-captures). A recording is written to disk while it runs, because it is
  too big for memory, and deleted if the user does not save it. Temporary files are deleted after use.
- Only [Snap Windows](#snap-windows) can move the windows of others. On a Mac, that needs the Accessibility permission, which boomrust uses
  for nothing else and asks for only when the user wants this tool.
- The log never holds images, recognized text, file paths or commands.
- Only the user's own command goes through a shell.
- Each change to the code is checked for libraries with known vulnerabilities and for licenses outside the list above.
- The apps have no paid certificate, so macOS and Windows warn before the first start. The Mac app is signed with
  boomrust's own certificate, so that the Screen Recording permission can stay after an update
  ([details](docs/decisions.md#signing)).

## Tests

- **Automatic:** selecting, every tool and undo, the pixels of copies and files, that hidden content is really gone, damaged
  settings files, and the real windows driven with keys and the mouse. Random input goes through fuzz targets.
- **On Linux,** the installed package is used like by a person on virtual desktops: X11, Sway, GNOME and KDE.
- **By hand:** what needs a person or a second display is in [docs/hands-on-check.md](docs/hands-on-check.md).
- **On GitHub:** format, lints, vulnerabilities, licenses and all tests, on every system with each change to the code.
