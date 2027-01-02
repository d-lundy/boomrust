# Decisions

What was chosen in boomrust, and why. [SPEC.md](../SPEC.md) says what it does.

## Structure

- **The capture screen uses macOS's own API, not GPUI.** GPUI took too long to open, and its memory never came back. The numbers are in [measurements.md](measurements.md).
- **Every GPUI window is its own process.** Only that way does closing a window give its memory back.
- **The editor starts as soon as something is selected** and waits for the picture. Otherwise it would miss the 200 ms limit. If it is not needed, it ends unseen.
- **Recording runs in the menu bar process.** macOS makes the video in a process of its own, so it costs almost no memory. A separate recorder failed: macOS serves only one process of an app at a time.
- **System code is in one folder for each system,** `src/platform/macos`, `windows` and `linux`, with the same names inside.
- **GitHub tests every code change on every system** (decided on 2026-12-26): macOS 15 and 27, Windows x64 and ARM64, and Linux x64 on virtual desktops. The computers are free for a public repository. Changes that only touch documents skip the tests.
- **The job "CI passed" sums up the others** and always reports. It fails if a test failed, was cancelled or was skipped without a reason.
- **Pull requests from strangers run their code there.** So these jobs have no secrets and a token that can only read, and only `main` saves caches. GitHub keeps what a pull request saves apart from `main`, but it takes up the same 10 GB. Releases use no cache.
- **A version tag builds a draft release, without tests.** CI has to pass on the commit before the tag, and the draft is published by hand. The steps are in [releasing.md](releasing.md).
- **Work goes from the main queue to the run loop.** A dialog opened from the main queue holds up every timer and message until it closes.

## Main window

- **One window with areas, and no longer one for each tool.** Nineteen tools with a window each were nineteen things to learn. Areas are
  named after what somebody has in mind: a picture, a color, a file. The windows move into it one after the other.
- **Text Snippets has a page and a small window.** The page is where one finds it and keeps the texts in order. The small window is for
  the shortcut: it opens at once over another program, and is gone after `Return`. Both are the same code.
- **A password is made anew for each visit of its page.** So none waits in the memory while the window shows something else. Capital
  letters are always in it, because no web page forbids them and it is one choice less.
- **The main window goes away for a capture, and its process stays.** It would be in the picture. Hiding it is not enough: on a Mac, the
  next window of the app would bring it back, and Wayland can't hide windows. So it closes, and opens again in the same place
  with the same area when the tray process says that nothing is open any more. That takes a fifth of a second.
- **Only what looks at the screen sends it away.** Searching or converting pictures leaves it where it is.
- **Ending a program belongs to the list of programs.** At first the system monitor only showed them. But who finds the one that hangs
  wants to end it, and the ports next to it could do that already. It asks first, and never forces a program before it was asked to end.
- **All copies of a program end together.** The list shows them as one line, and most programs start some of their own.
- **In System the keyboard is in the search, also after a click in the list.** So the arrow keys, typing and `Return` always work.
- **Home offers the clipboard history, but does not turn it on.** It is the only part of Home that remembers something, so the user has to
  want it. The text next to the button says what happens with it.
- **Captures lists what boomrust saved, and is on at first.** It keeps only where the files are and when they were saved, in a file next to
  the settings. Looking through folders would find more, but also pictures that are not ours, and on a Mac it would ask for a permission.
- **Nothing is deleted by a single key.** Removing a capture asks, and the first answer keeps the file. The other one moves it to the
  trash, where it can be put back. Where Windows has no Recycle Bin, Windows itself asks before it deletes for good.
- **A capture that was kept and saved is shown once.** The two are compared by their times, because the kept one is encrypted and
  the saved one may have been edited.
- **The panel at the icon is a window of GPUI** (2027-01-01), and a process that starts with the click and ends with the panel. A window
  opens in about 0.16 seconds on the Mac, so nothing has to wait in memory for it. It shares its look and its parts with the main window.
- **The menu stays behind a right click.** It has more in it than a panel should, and screen readers know menus best. `tray-icon` does not
  say when VoiceOver presses the icon, so the menu is only off while a mouse button is down on it.
- **While something looks at the screen, the icon opens the menu.** The panel would be in the picture for longer, and **Stop** is what people
  look for then.
- **Linux keeps its menu.** Its desktops do not say where the icon is.
- **Settings is a page of the main window** (2027-01-01). As a window of its own with 22 pages, it looked like the app itself, and the
  area next to it did not change until one went back. Four pages are left, because most of the old ones only said how to start a tool.
- **One switch for an area, and the file still has one for each part.** So nobody loses what was chosen before, and files that people
  edit by hand stay valid. Somebody who had only the ruler keeps only that, and sees what else there is now.
- **Remembering what is copied has its own switch** below its area, because it listens all the time. The rest of the area does nothing by
  itself.
- **What a recording should have is asked on its bar,** and is in Settings only behind **More**, for desktops that can't show the bar.

## Tools

- **boomrust is a small toolbox** (decided on 2026-12-26). Screenshots and Recording were its first two tools. The list shows only tools that exist.
- **No tool comes first.** Settings opens with all areas, and the menu shows the tools by name. Before, Settings opened with
  Screenshots, the first window began with its keys, and most lines of the menu belonged to it, so boomrust looked like a
  program for screenshots only. Now each tool has one line at the top of the menu, and the rest for screenshots is in a
  menu of its own.
- **For somebody new, every area is there from the start** (2027-01-01). Before, two of nineteen tools were on, and one had to read a list
  of switches to find the rest. What is on and not used costs nothing: it has no keys, and nothing of it runs. Only the clipboard history
  listens, so it stays off until the user wants it. People who already had boomrust keep what they chose.
- **The first start asks what to do, not what to turn on.** Three things that most people need, and each click does it.
- **Off means off.** The process in the menu bar or taskbar ends what it had running for a tool: shortcuts, and on a Mac the prepared capture. On Wayland it also closes its session for shortcuts at the desktop. On X11, one connection stays open, because it tells when the user logs out. It then asks for no keys.
- **It uses the capture screen,** without the dark cover, because that would change the colors. The mouse pointer is never in that picture, because it would hide the pixel under it.
- **`C` in the capture screen stays,** also with the color picker off. It then copies HEX, because nobody could see or change the setting.
- **Clicking a shade shows it, and does not copy it at once.** So nobody loses what is on the clipboard by looking around. The shades stay those of the picked color.
- **The shades are mixed with white and with black,** in equal steps. That is what design programs call tints and shades, and everybody can make the same ones again.
- **The ruler uses the same screen as the color picker.** Colors that differ by less than 24, all three channels together, are the same area for it, so that noise and soft shadows don't end a line at once.
- **The ruler counts pixels at first,** as the capture screen does. Counting points is a setting, because who builds apps or web pages needs that on a sharp display.
- **The search in the main window has no switch.** It looks at nothing before it is opened, and it is the quickest way to find something in a new app. The switch is only about the small window with its shortcut.
- **Tools are found by several words.** Who looks for `ocr` or `screenshot` should not have to know what boomrust calls it. A name still counts more than another word for it.
- **The quick search does not look for files.** macOS and Windows have an index for that, and so do GNOME and KDE. A second one would cost disk space and processor time all day.
- **It does not remember what was opened.** That would sort the list better, but it would also be a record of what somebody does.
- **Programs have no icons of their own there.** Reading them costs time and memory, and the name is what people type.
- **It leaves out programs for the terminal on Linux,** because desktops have no common way to open one.
- **The system monitor has a window, and nothing in the menu bar.** Numbers there would have to be read all day. Its window looks every two seconds, because the systems don't tell when their counters change, and it ends with the window.
- **On a Mac, the monitor knows virtual machines by the names of their connections,** `vmenet` and `feth`. macOS says that they are Ethernet cards, so their data counted twice.
- **It shows no temperatures.** The systems have no public interface for them that every program may use.
- **It ends no programs.** One line stands for all copies of a program, and ending all of them would be too easy. The systems have tools for that, and the port finder ends the one that has a port.
- **Snippets are copied, not typed.** Replacing an abbreviation in any program needs a program that sees every key that is pressed. boomrust should never be able to do that.
- **Snippets are in a file that people can read.** They can edit it, back it up and take it to another computer. So it is no place for passwords, and the window says that.
- **Text and QR codes are read in a process of their own,** `boomrust --read`. On a Mac, it needs about 170 MB for a moment, which are gone afterwards. A picture from the screen can hold anything, so if one makes the reader fail, the menu bar goes on.
- **If the search for QR codes fails, boomrust reads the text alone.** `rqrr` gives up on some rare pictures that look a little like a code. Fuzzing found one.
- **A QR code wins over the text around it.** People select the code, and often "Scan me" with it.
- **boomrust shows what a QR code says and never opens it,** because nobody can see where a code leads. Signs that turn or hide letters are not shown.
- **On a Mac, Vision reads QR codes. Windows and Linux use `rqrr`.** Neither system has something of its own that is always there.
- **The first text after an update takes about 13 s on a Mac.** macOS prepares its engine once for each version of a program. After that it takes 0.2 s. boomrust says that it is still reading.
- **The clipboard history ends with boomrust, unless the user wants to keep it.** People copy passwords, and not every program marks them. A history that is only in memory can't be found on a disk later.
- **A kept history is written after each change,** so that a crash or a power cut loses nothing. A thread does it, because encrypting 2 MB takes about 20 ms.
- **If the key can't be read, the tool does not start.** boomrust says so and leaves the file alone, because the user may only have closed a question. Without its key, or if it is damaged, the file is worthless, and a new history begins.
- **If the settings file can't be read, a kept history stays,** because nobody knows whether the user still wants it.
- **On Linux, somebody who never saved a password may have no place for one yet.** Then boomrust has the store make one. GNOME Keyring and KWallet ask for its password, and the clipboard history begins after the answer.
- **On Linux, the key goes over the user's own D-Bus as it is.** The Secret Service can also encrypt it for that way, but whoever can listen there can also ask for the key.
- **Clean links takes out only names that are known to follow people.** Everything else stays letter by letter, because a missing part can break a link. The formatted text goes too, because it would still have the whole link.
- **Pictures of the history are on the disk, encrypted.** A few screenshots would need more memory than all of boomrust. The key is only in memory, so nobody needs to delete the files safely: without it they are noise. It is XChaCha20-Poly1305 from the `chacha20poly1305` library, and the name of each file is part of the check, so that files can't be swapped.
- **A process of its own reads each copy,** `boomrust --keep-copy`. A copy can be huge or damaged, and the program it comes from can hang. The menu bar only gets one checked entry. If two copies follow each other within a moment, only the later one may be kept.
- **Recent captures are off at first, and end with boomrust.** A capture can show anything, and many people take one, use it once and never want to see it again. They have their own list, because the clipboard history does not work on every desktop, and does not see what was only edited or saved.
- **A process of its own encodes each recent capture,** `boomrust --keep-capture`. The menu bar would otherwise need several times the memory of the picture for that.
- **The window copies, and does not paste.** Pasting would need the permission to control the whole computer.
- **On a Mac, boomrust looks twice a second whether something was copied.** There is no other way. It compares one number, does not look at the content for that, and does it only while the tool is on.
- **Copies that a program marks as secret or as passing are left out.** Password managers use these marks. Files are left out too, because the history would keep only their names.
- **Change Text reads JSON itself.** A library would read numbers and write them again, so `1.50` could become `1.5`, and very large numbers would change. A test compares what counts as JSON with `serde_json`, which is only used there.
- **Change Text is a part of the area Clipboard.** What somebody wants to change is nearly always something that they copied. So they choose it there, see the new text at once, and a wrong choice costs nothing. It had a window of its own before, where changes could follow each other. Now each one starts from the text as it was copied, which is easier to understand, and copying a changed text puts it into the list for the next one.
- **Both texts for a comparison are chosen in the list.** Before, the second one had to be copied while the window was open, which nobody finds without a manual.
- **The small window of the clipboard history stays** for the shortcut. It opens over what somebody is doing, and is gone after one key.
- **The comparison is our own code,** about 100 lines after a published algorithm, instead of a library. It stops after 2,000 different lines, because time and memory grow with their square, and the window says then that most of the texts is different.
- **Change Text and Text Snippets read the clipboard on another thread.** The program that copied can hang. On Wayland it can also be the window itself, after copying from its search field, and it can't answer while it waits. Not on a Mac, where macOS has the text already.
- **The area Files says what will happen before it happens.** Both pages have the same table with the old and the new name, so who knows one knows the other. Each keeps its own list, because pictures to convert are rarely the files to rename.
- **Converting never replaces a file.** So nothing can be lost, and there is no question to answer.
- **WebP is written without loss.** The library for smaller WebP files is written in C, and JPEG is there for small photos.
- **The port finder asks the system itself.** Programs such as `lsof` are slower, write differently on each system, and are missing on some.
- **The port finder ends programs gently, and never by force.** A forced end can damage files. Windows has no gentle way that works for all programs, so the question says that it ends at once.
- **The clipboard history has its own room for pins.** They can use half of it, so that new copies always fit.
- **An update waits while there are recent captures, or a clipboard history that is not saved,** because the restart would lose them.
- **File Check is gone.** It compared a download with the SHA-256 of its web page. Few people need that, and each tool makes the others harder to find. In old settings, its entry stays and does nothing.
- **Rename Files changes one thing at a time.** Several rules at once are hard to follow, and after one rename the window stays open for the next. There are no regular expressions, because boomrust has no library for them and most people don't know them.
- **Rename Files renames all files or none.** The system itself refuses a name that is taken, in one step with renaming, so no other program can get in between. Disks that can't do that, mostly in the network, are asked first. If one file fails, the others go back.
- **Rename Files keeps the endings.** A wrong one stops a file from opening, and nearly nobody wants to change many of them.
- **Rename Files has no shortcut,** because it is used only now and then, and Undo lasts only as long as its window. A list of old names on the disk would soon be wrong.
- **Password Maker is no password manager.** Keeping passwords safe is a large task of its own, and every system and browser has something for it.
- **Password Maker promises no digit and no symbol.** To make sure of one, some signs would have to be more likely than others. With 20 signs, one of the two is seldom missing, and another password is one click away.
- **Password Maker doesn't clear the clipboard after a while.** It would have to watch the clipboard after its window is closed, and could delete something else.
- **A file with settings never has a command.** It runs in a shell after each capture, so a file from somebody else could run anything. It can also have a password in it. boomrust doesn't write it, and ignores it when it reads.
- **The clipboard history stays out of that file, also whether it is on.** Turning it off deletes what is kept, and turning it on keeps private things. Both should be done on purpose.
- **Loading replaces the settings, but only adds snippets.** Nobody can say which of two settings is right, but both snippets can stay.
- **The timer has a message that stays, not one that fades.** Whoever starts a timer looks away. The message waits while something is captured, but the sound doesn't.
- **Dates in quick search have no numbers for months.** `3/4` is in March for some people and in April for others, and a wrong result looks as good as a right one. A date without a year shows which day was meant. A month after 31 January is the last day of February, as in most calendars.
- **There is one timer, without a window.** Several would need a list and names. The menu, quick search and the command line start one faster than a window opens.
- **The timer lets the computer sleep.** Keeping it awake is a tool of its own, and doing it without a word would empty batteries. The message then says how late it is.
- **Everything that starts Draw on Screen also ends it.** A screen that can't be clicked any more would be the worst that can happen, so
  no way out may depend on one other thing: Esc needs the keyboard, Done the mouse, and the menu neither. If the window
  hangs, boomrust ends its process.
- **While drawing, no click reaches the apps below.** A switch between drawing and clicking would be one more thing that can be in the
  wrong state. Ending and starting again takes one key each.
- **Draw on Screen ends before boomrust shows anything else.** A question that is hidden behind the drawing could not be answered.
- **On Wayland, the drawing takes its windows away while you capture.** Two that want the keyboard at the same time are a matter of luck:
  on Sway 1.9 `Enter` didn't reach the capture screen, and on KDE 6 `Esc` didn't reach the drawing afterwards. The frozen picture shows the
  drawing anyway, and it comes back at once.
- **Drawing has no redo and remembers nothing.** It is for a moment. Pictures that should stay belong in the editor.
- **Snap Windows is the only tool that uses the Accessibility permission of macOS** (allowed by the owner on 2026-12-30). boomrust avoided
  it until then, because it lets an app control other apps. macOS has no other way to move the window of another app, and no smaller
  permission for it. So it belongs to one tool that is off at first, the page of the tool says what it is for, and macOS is asked only
  after a click on that page. All the code that uses it is in one file, `macos/front_window.rs`, and nothing else may use it.
- **Snap Windows has no keys at first.** The usual ones belong to other programs or to the system on one of the three systems, and
  nobody needs all eleven.
- **Snap Windows has no line in the menu.** On Windows and Linux, the menu itself is in front while it is open. Quick search has it
  neither, for the same reason.
- **In the area Windows, a place is shown before it is used.** Pointing at it is enough for that, so nobody has to try out what “Top left” means. A click moves the window that was used before, because the one in front is boomrust itself then.
- **Snap Windows does not follow the mouse.** Dragging windows to an edge would mean watching the mouse all the time, and all three
  systems can do that themselves.
- **The same keys again go to the next display,** instead of to a third of the screen. So there is no hidden list of sizes to learn.
- **On X11, the free part of a display can be a little too small.** The desktop names one free area for all displays together. A panel on
  one of them can leave a strip free on another. Covering a panel would be worse.
- **Keep Awake asks the system once and sets one timer.** The system lists boomrust as the reason, and ends it when boomrust is gone, also after a crash.
- **Keep Awake has no shortcut.** It is used a few times a day, and `boomrust awake` can be put on any key in the desktop's settings.
- **The end of Keep Awake is a time of day.** Timers stand still while a computer sleeps, so an hour could take until the next morning. On Windows, a waitable timer with a time of day does that. Microsoft does not say whether the timers of windows count sleep.
- **An update waits until Keep Awake is over.** The restart would let the computer sleep, and nobody would notice.
- **The capture screen belongs to all tools that need the screen.** It chooses the area. Its buttons and keys follow the tools that are on.
- **A tool that is off keeps its settings and its keys.** So turning it on again brings everything back. Another shortcut can't take its keys in the meantime, because then two would want the same ones.
- **A video that was left over waits** while Recording is off. boomrust offers it at the first start with Recording on.
- **In the settings file, the switches are under `[toolbox]`,** because `[tools]` already holds the drawing tools of the editor.
- **On Linux, a right-click on boomrust in the list of programs always shows all commands for the screen,** because the desktop reads these from a fixed file. If the tool is off, boomrust says so.
- **A card says what was copied from the screen** (2027-01-01). A size, a text or a color is copied at once, as before. The card adds what
  people often want next. It does not take the keyboard, because the next thing they press is often the key that pastes. Everything
  on it can also be reached with the keyboard: with the shortcut of the tool, and in the areas Colors and Clipboard.
- **No card while a recording runs,** because it would be in the video, or where a window can't choose its place, as on GNOME with
  Wayland. There the short text says it, as before.

## License

- **boomrust is under the GNU GPL, version 3 only.** Whoever passes on a changed boomrust has to share its source code too, so nobody can make a closed version of it. "Only" means that no later version applies by itself, because nobody knows what it will say.
- **Libraries under the GPL are still not allowed.** `deny.toml` allows it for boomrust alone, so that a library can't tie boomrust to its license unnoticed. For the same reason, no code comes from other GPL projects.
- **All libraries fit.** Each is under MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0 or MPL-2.0, and the GPL 3.0 allows parts under all of these. Two needed a closer look: `option-ext` (MPL-2.0) does not exclude the GPL, and `self_cell` offers Apache-2.0 besides the GPL 2, which would not fit. KDE's description of a protocol is under the LGPL 2.1 or later, which fits too. The icons are under ISC and MIT. No font, sound or model comes with boomrust. FreeType, fontconfig and what else the program needs on Linux are part of the system.
- **boomdesign is under MIT,** because more than one app uses it.
- **Settings and `boomrust --help` name the license,** as it asks of programs that people use directly.
- **The Windows installer doesn't ask anybody to accept the license:** the GPL needs no consent for using a program.

## Libraries

- **No library for the clipboard.** Copying a picture needs only a few lines of the system's own API, and libraries cost size.
- **Starting boomrust by hand opens its window.** Somebody who clicks the icon wants to see something, and an icon in the menu bar is easy to
  miss. The start at login stays quiet: Linux and Windows pass `--at-login`, and macOS says it in the event that starts an app.
  An entry that version 0.1 wrote on Windows gets the word at the next start.
- **Start at login uses macOS's `SMAppService`,** which shows boomrust in System Settings under Login Items.
- **The licenses Zlib and Unicode-3.0 are allowed too.** GPUI brings libraries with them, and both allow any use, as MIT does. The full list is in `deny.toml`.
- **Some libraries are no longer maintained:** `paste`, `ttf-parser`, and on Linux `zvariant`, `zvariant_derive` and `zbus_names`. All come with GPUI and have no known vulnerability. The last three were merged into `zbus` 6, which boomrust itself already uses. `cargo audit` reports all five as warnings.
- **The license and the notices come with the app.** `LICENSE` and a `NOTICE` are inside the Mac app and the Windows installers. `NOTICE` has the license text of each library, taken from the library itself by `scripts/notice.sh`. Some come without a license file; for those it has the standard text and says so. The apps come with the one of their system, from `packaging/notice`. It is up to 100 KB smaller, because it leaves out what only the others contain.

## Capture and output

- **Pixels that a drag covers only partly are included.**
- **Clicking the desktop selects the whole display.**
- **Colors are converted to sRGB,** the standard for pictures that carry no other information. Displays with more colors lose the extra ones.
- **WebP is always lossless.** The library offers nothing else, and screenshots suit it.
- **A failed save goes back to the selection,** because that moment can't be captured again.
- **Capturing uses `captureImageWithFilter`.** The simpler `captureImageInRect` never freed 28 MB of shared memory per capture on macOS 27.3. Activity Monitor does not show that memory.
- **A tiny picture is captured at start** and thrown away, only if the permission is there. The first capture is slow without it.
- **A capture waits at most 5 seconds for macOS.** If macOS never answers, the shortcut would stay blocked.
- **The user's command gets the path as `$1`,** never as part of the command's text, so a strange file name can't run anything. After a copy it gets a temporary file that only the user can read, which is deleted when the command ends.
- **The command runs in a login shell,** so that it finds the same programs as Terminal.
- **The last area is kept for each display,** in `last-areas.txt` next to the settings: a name for the display and four numbers, no pictures. Two displays of the same model without a serial number share one entry.
- **The last saved file is kept as a path** in `last-saved.txt` next to the settings, so the menu can show it after a restart. If the file is gone by then, boomrust says so.
- **Errors are in plain words.** A library's own text appears only for a mistake in the settings file, where the line and column help. Texts from macOS stay as they are.
- **The delay counts only for shortcuts.** The menu has its own delays, and the command line starts at once. Pressing the shortcut again stops a countdown.
- **Copying and saving together keeps the copy** if the save is cancelled or fails.
- **The delay does not count for the shortcut of Recording,** because the video starts only after an area is chosen.
- **The extra shortcuts are empty at first,** so that boomrust takes no keys nobody asked for.
- **A page is captured while the user scrolls, and boomrust never scrolls itself** (decided on 2026-12-27, before that it was not planned). Scrolling for the user would need the permission to control other apps, and goes wrong in many of them.
- **The pictures are joined by comparing rows, each in 16 parts.** So a scroll bar, a cursor or something that moves by itself does not matter. If nothing fits, boomrust says so and never guesses.
- **A process of its own does it,** because a long picture can need several hundred megabytes.

## Editor

- **All spotlights darken the picture once, together.** Otherwise a second one would darken the first.
- **The frame is drawn around the finished picture** and can be changed or removed at any time.
- **Dropped images are handled by boomrust itself after a key press,** because GPUI 0.3 ignores a drop then.
- **Taking a color copies it as text** if no chosen item or tool can use it.
- **`Option` and a click only copies the color,** also where it could be used.
- **The picture grows only with images,** not with arrows or text, and only when the drag ends. New space is clear in PNG and WebP, and white in JPEG. If the user has cropped, it never shrinks again by itself.
- **A fixed crop shape is exact,** so its sides go in whole steps, such as 16 by 9 pixels.
- **The format from the save dialog is remembered,** but not when a folder is set, because that has its own.
- **Copying counts as saved.** Closing afterwards does not ask.
- **Closing a capture that was not changed does not ask,** because there are no changes to lose.
- **The hide tool always starts with the solid box,** the safe choice, and does not remember blur or pixelation.
- **`Enter` adds the chosen shape in the middle,** so that everything works without a mouse.
- **The text cursor does not blink.** Blinking would keep the app working while idle.
- **Colors under fully clear pixels are removed on export.** Nobody can see them in the window, so they must not be in the file.
- **Editors stay open when boomrust quits,** so no work is lost. If the user then opens boomrust, macOS only tells the editor, so the editor starts it. Logging out can lose changes that were not saved.
- **The list of fonts comes from macOS** and is only loaded while it is open. Each name has a sample in its own font.
- **A font that has no bold or italic** shows that button dimmed. boomrust does not fake them.
- **Markers count on from the newest one,** not from the highest number. So a list can start at any number, and start again.
- **All fields share the same code** (`src/ui/editor/field.rs`): color, size, number, crop size and the search for a font. What was typed counts after Return or a click elsewhere.

## Shortcut and settings file

- **`Ctrl+Shift+X` is the default shortcut on both systems.** Neither uses it, so it works at once. One drawback: while boomrust runs, other programs don't get this key. Visual Studio Code, for example, opens its extensions with it on Windows.
- **The settings file holds only what the user chose.** The first-run window creates it empty. So a new default reaches everybody who has not chosen something else.
- **macOS reports no conflict** when the user picks a key that it uses itself, such as `Cmd+Shift+4`. So boomrust looks it up in the list of system shortcuts.

## Recording

- **30 frames per second.** Sound and microphone are off until the user turns them on.
- **A thin frame shows what is recorded,** from the first picture until the end. It is four windows, one for each side, and all of them lie outside of the area. So the frame can't get into the video, on any system. `tests/recording_frame.rs` and `tests/capture_screen/frame.rs` look at every pixel of real videos.
- **A bar asks before each recording** (2027-01-01). Nobody looked for sound and microphone in the settings before they needed them. It costs
  one more key, `Return`. What was chosen stays, and only the microphone's permission is asked for by the system.
- **The bar is off the screen for 0.3 seconds before the first picture,** and the one with the time stands only where the video does not
  reach. macOS and Windows could leave windows out of a video, but not on Linux, and not in what others record. One rule is enough.
- **The bar with the time is a process of its own** and ends with the recording. Its only work is a new number each second.
- **A side without room has no line,** so a whole display has no frame. Lines inside the area would be in the video on most systems.
- **The frame disappears when its display changes,** because it could be in the wrong place. It ends with the process that shows it, so it never stays behind.
- **There is no setting for it.** It costs next to nothing, clicks go through it, and it is in no list of windows.
- **An odd width or height loses one pixel,** because H.264 needs even sides.
- **The shortcut stops a recording,** also when the menu bar is hidden.
- **Test recorders must be stopped properly.** When macOS reported an error to a second recorder process, it went on recording into a file nobody could see. `lsof -c replayd | grep mp4` shows such leftovers. The version that ships was checked: it leaves none, even after a forced quit.
- **If boomrust is ended during a recording,** the video is offered at the next start.
- **Saving a recording to another disk copies it,** and the menu bar does not answer until that is done.
- **Trimming never encodes again.** boomrust copies the pictures and the sound into a new file. That takes milliseconds, loses no quality and needs no encoder, and one piece of code (`src/core/trim.rs`) does it on all systems.
- **What was cut off is really gone.** Many programs keep it in the file and only hide it. Others could still find it, which nobody expects.
- **So a video can begin only at certain places:** at pictures that need no earlier one. boomrust asks the encoders on Windows and Linux for one each second. macOS decides itself, about every two seconds.
- **It always saves a new file** next to the old one, so a wrong cut costs nothing.
- **A GIF is made from a video, and not recorded** (decided on 2026-12-27, before that it was not planned). So nobody has to know in advance, and the beginning and the end can be cut off first.
- **A GIF has only what changed since the picture before.** Differences of up to 8 of 255 steps count as unchanged, because videos have them everywhere. The comparison is with what the GIF shows, so slow changes are not lost.
- **boomrust chooses the 255 colors of each picture itself.** The `gif` library's own choice can confuse a color with "nothing changed", and leaves old pixels behind. Large areas count less than their size, or a small red button would turn white.
- **Only the window reads pictures from the video,** with what the system has: AVFoundation, Media Foundation or GStreamer. Without a decoder it says so, and still trims.
- **Closing the question about an unsaved recording never deletes it.** Only the button "Delete" does. What boomrust asks at the end of a recording closes the color picker or the ruler, which would cover it.
- **On Windows, a recording ends by itself before the disk is full, and after the computer was asleep.** What was recorded until then can be played, like on Linux.
- **A window that saves a video or a picture closes when the file is complete.** A GIF is stopped, because it is only written at its end.

## Speed, memory and size

- **Built for size** (`opt-level = "z"`), except for the two libraries that compress and draw pictures.
- **All windows show the same kind of view** (`Shown` in `src/ui/mod.rs`), which holds the real one. Rust compiles GPUI's code for windows
  again for each kind of view that a window has. That made the program about 35 KB larger, and more with each tool.
- **Large blocks of memory go straight back to macOS** (`src/platform/macos/memory.rs`). The normal allocator kept 28 MB after a capture.
- **The capture screen's buttons are drawn by boomrust.** macOS draws its own with SwiftUI, which kept 2 to 3 MB in the menu bar process and opened more slowly. Names, tooltips and screen readers work the same.
- **AVFoundation is not loaded.** It costs the menu bar process about 1 to 2 MB from the start, and the recorder does not need it.

## Command line and log

- **Requests go through a socket in boomrust's own folder,** which only the user can open. It takes a few fixed requests, one line each, and a bad line does nothing.
- **If boomrust is not running, `open` starts it,** so that macOS asks for permissions for boomrust and not for the terminal.
- **The log never holds text from outside:** no names, no commands, no error messages. It is `boomrust.log` next to the settings, only the user can read it, and it starts again at 1 MB.

## Tests

- **No Bombadil.** It tests [web and terminal interfaces](https://github.com/antithesishq/bombadil), and boomrust is neither. The fuzz target `editor` does the same job here: it makes random edits and checks the result.
- **Not fuzzed:** pictures that other apps put on the clipboard as TIFF. Apple's own code converts them.
- **`BOOMRUST_KEYS`,** which lets a window press keys by itself, and `BOOMRUST_LOOK` (`light`, `dark`, `contrast` or `desert`) exist only in debug builds.

## How it looks

- **boomrust and boomzip share one design,** in the library [boomdesign](https://github.com/d-lundy/boomdesign). Blue is for the main action and for what is on, gray for everything else. [design.md](design.md) has what is special to boomrust.
- **boomdesign is the one library that is not from crates.io** (decided on 2026-12-28). Before, each app had a copy of the same colors, sizes and times, and the copies could drift apart. It has only numbers, no libraries of its own, and belongs to the owner of boomrust. `deny.toml` allows this one address and only with a tag, and `Cargo.lock` has the exact commit, so a tag that moves changes nothing.
- **In a contrast theme, boomrust follows all rules of the shared design,** as boomzip does: outlines around gray buttons, the theme's color for what is marked or on, its gray for what can't be used now, and a ring of two lines on what is filled. Who chose such a theme needs it to see where things are. Light and dark stay as they are.
- **Something that is on in a marked row,** such as the pin in Clipboard History, has the two colors the other way round. In the theme's color it would disappear in the row.
- **The app icon and the mark in the editor's title bar are the blue of boomzip.** The mark itself is boomrust's own. In the menu bar, macOS picks its color.
- **Tests keep to the scheme:** one checks the contrast of all colors, one that views use only its sizes.
- **The mark is a flash inside the corners of a selection.**
- **Settings has a page for each tool that is on,** and four for all of them: Tools, Shortcuts, Saving and General. One long list was hard to search. It opens on "Tools", or on "Shortcuts" while macOS or another app holds the shortcut, and a dot marks a page that needs the user.
- **The page "Screenshots" shows a small capture screen** that changes with each setting. It is drawn from the same few shapes, so it needs no pictures and hardly any space.
- **The first-run window is as high as what it shows,** on all systems. It changes with the tools that are on.
- **The first-run window begins with the tools,** because choosing them is the first thing to do. Then come the permission and the shortcut for screenshots, if they are needed. Only one button at a time is blue: the next thing to do.
- **The editor has one dock.** The tools and the options of the chosen one are in one panel, so they clearly belong together. Zoom is in the title bar.
- **"Save" and "Copy" show their keys,** so that people learn them without looking for them.
- **boomrust draws its own title bar,** so that undo, zoom, size, Save and Copy need no second row.
- **The editor opens with the last drawing tool,** at first the arrow. With "Select", a first drag would do nothing.
- **A new shape can be adjusted at once.** The bar with "Duplicate" and "Delete" appears only after a click on an item, because it would cover the place for the next shape.
- **Rotate and flip are part of "Crop",** because they are rare.
- **Icons are SVG from Lucide,** as in boomzip. A dashed line, a filled pointer and the mark are drawn for boomrust, because Lucide has none that fit.
- **boomrust draws the icons itself** (`src/core/icon.rs`), and reads the few shapes that they consist of. A test compares each one with a complete SVG library. GPUI's own way, and its elements for pictures, bring much code that nothing else here needs. Without them, the program is 0.4 MB smaller on Windows and 0.9 MB on the Mac. The price is 4 MB of memory for a window without other pictures.
- **Pictures are read by the three decoders that boomrust needs,** and not by the part of the `image` library that recognizes every format, because that keeps all of them in the program.
- **A shortcut that is taken opens Settings,** with the reason next to the shortcut, instead of an alert.
- **Each tool has a second row of options.** One row would not fit the smallest window. The space for both is always kept free, so the picture does not jump when the tool changes.
- **The style of a shape is remembered for its tool,** like color and size.
- **What hides something is never see-through.** A half clear box over a password would show it.

## Pins and parts of a window

- **Pins live in the menu bar process.** A GPUI window costs over 40 MB, a pin only its own pixels (2 MB for 900 x 560). They are gone when it is closed. So the limit of 20 MB counts without pins.
- **Parts of a window are found in the frozen picture,** by straight edges that cross the whole window. Asking macOS for them needs the Accessibility permission, which lets an app control other apps. Only Snap Windows may use that, and capturing has to work without it. The picture also cannot change after the capture. Cards that do not reach from side to side are not found.

## Updates

- **boomrust can update itself** (decided on 2026-12-26). Before, it made no network requests at all. It works as in boomzip: ask first, look once a day, update with one click.
- **Off until the user turns it on.** The first start and Settings have the switch. There is no question later, and no message on the screen: a line in the menu and a dot in Settings are enough.
- **Each release has a file `update.txt`** with its version and the size and SHA-256 of the files for macOS and Windows. It is signed with a key that is only in the owner's password manager and GitHub's secrets. Installed copies have the public part. So somebody who changes the release page or the connection still can't give anyone another program. The key is not the Mac certificate, because Windows needs the same check.
- **What the signature can't stop:** somebody who controls the connection can hide a new version. An older one is always refused.
- **The system's `curl` downloads,** only over HTTPS and with a limit on the size. A library for HTTPS would be a large part of boomrust. macOS and Windows come with it. On Linux the package recommends it, and boomrust says so if it is missing.
- **On a Mac, the new app changes places with the old one in one step.** Before that it was copied next to it and started once, to see whether it runs. It is signed with the same certificate, so the permission stays.
- **On Windows, the installer runs without questions.** It asks boomrust to quit and starts the new one.
- **On Linux, the download page opens,** because packages belong to the system's own tools.
- **It waits for the user's work.** A restart would close pinned pictures and end a recording, and Windows can't replace a program while an editor uses it. boomrust looks whether it can go on after each thing it does, so nothing polls.
- **The day of the last look is not a setting,** so it is in a file of its own, `updates.txt`. Timers stand still while a computer sleeps, so a capture also looks whether it is time.

## Signing

- **Self-signed, with one certificate for all versions.** The paid Apple certificate costs $99 a year. macOS knows boomrust by its identifier and this certificate, so the permission stays after an update. Users still have to click "Open Anyway" once.
- **The certificate is valid until December 2036 and is only in the owner's keychain, their backup and GitHub's secrets,** never in the repository. The release workflow compiles on one computer and signs on a fresh one, so no library's build script runs near the certificate. It is in a temporary keychain there. The key for updates is only in the job that signs them, and a trial never signs a real `update.txt`. If the certificate is lost, every user has to give the permission again. Its SHA-1 fingerprint is `58065381D4DE6FB052560A0D38DC6E1216850F7D`.
- **The Mac app has the hardened runtime,** with one exception for the microphone. Otherwise any program could start boomrust with its own code inside and see the screen with boomrust's permission. macOS ties the permission to the certificate, not to a version, so every app signed with it needs this. `scripts/package.sh` checks it.
- **Released Mac apps don't read `BOOMRUST_BENCH`, `BOOMRUST_THEN` or `BOOMRUST_DATA`.** They would let another program take pictures without the permission. Debug builds have them, and so do builds with `--features measure`, which must not be shared.
- **Known: the user's own command can see the screen too,** because macOS counts it as a part of boomrust. So a program that can already change the user's files could put a command into `settings.toml` and wait for the next capture. macOS has no documented way to start a command without the permission.

## Windows

- **Everything outside the GPUI windows uses Windows directly,** through the `windows` crate. `tray-icon`, `global-hotkey` and `auto-launch` are only in the Mac version: on Windows they would add a second set of hidden windows and types for little code.
- **Windows 11 opens its own app with `PrtSc` alone.** If the user picks that key, boomrust looks at the setting, explains it, and never changes it. All combinations with the Windows key count as taken.
- **The capture screen is drawn with GDI,** in a window without a frame. Its buttons are real Windows buttons, so screen readers and Tab know them. Direct3D would start a graphics driver in the taskbar process and keep its memory.
- **The frozen picture comes from GDI too.** It needs no permission, no yellow border, and gives the exact pixels. Content that a program protects from capture is black.
- **A thread reads the display while the main thread prepares the window.** Most of that time is waiting for Windows. If Windows gives no thread, the main thread does it all, only later. Dimming is done by boomrust itself, on up to four threads, because `AlphaBlend` took 23 ms for a whole display instead of 4.
- **The capture screen may take 120 ms,** as a median, 20 ms more than on the Mac. The x64 PC needs 103 to 108 ms, and most of that is waiting for Windows.
- **When Windows keeps a window from the front, boomrust sends a key that no keyboard has.** Windows gives the front only to the program with the last input. The key does nothing elsewhere. Pretending to press `Alt`, as others do, can open a menu.
- **The recorder is a process of its own** (`boomrust --record`), because Windows keeps the memory for videos until a process ends. When boomrust ends, its input closes and it finishes the video.
- **Windows also leaves the frame out of recordings by itself** (`WDA_EXCLUDEFROMCAPTURE`, since Windows 10 version 2004). So two things keep it out of the video. The tests turn this one off too, and the place alone is enough.
- **Sound and microphone become one track.** Many players only play the first one.
- **Editions without media features ("N")** can't record until the user installs Microsoft's Media Feature Pack. boomrust says so. Everything else works, because those libraries are loaded only for a recording.
- **The picture is on the clipboard twice:** as PNG, which keeps every pixel and its opacity, and as the plain format that every program knows, on white.
- **Text recognition uses the languages Windows has.** If there is none, boomrust says where to add one.
- **Requests from the command line go through a named pipe** that only the user can open, and not over the network.
- **The user's command runs in `cmd.exe`.** `%1` becomes `%BOOMRUST_PICTURE%`, a variable with the path, always inside quotes. So a strange file name can't run anything. If a command passes the path on to another shell, that one must protect it itself.
- **Libraries load only from Windows' own folder.** The linker flag covers those that load with the program, a call at the start covers the others. So a planted DLL next to a download can't get in.
- **A window stays hidden until it has drawn once** (`first_frame.rs`). GPUI shows it first, so for about 0.1 s it would be empty, and Windows 11 would fade in the empty window. boomrust lets Windows hide the window's contents (DWM's "cloak") when it is about to show, and shows them after the first picture. Windows treats such a window as visible, so GPUI draws it as usual.
- **The driver's memory is given back after drawing** (`graphics.rs`). GPUI has no way to its graphics device, so boomrust puts its own function in front of `D3D11CreateDevice`, which only passes the call on and remembers the device. This uses the linker's rules for imports and leaves GPUI's code as it is. Without it, a window needs 280 MB here instead of 60. If a GPUI update stops using that import, everything still works and only the saving is lost, without a message. So measure the editor's memory on Windows after each GPUI update.
- **Windows has its own size limits,** 5 MB for the installer and 10 MB for the app, set from what was measured. The app had 9.0 MB before the main window with its areas, which needs about 9.3, and 8.95 MB before the system monitor, 8.9 MB before text snippets, 8.85 MB before quick search, 8.8 MB before Change Text, 8.6 MB before the clipboard history, and 8.5 MB before Copy Text, whose QR reader brings 128 KB of tables for its calculations. The Mac has 4 and 7.05 MB, and it was 7 MB before the system monitor.
- **The installer is Inno Setup,** for one user and without an administrator. A newer one asks boomrust to quit and starts it again. If it does not quit, the installer says so and changes nothing.
- **The uninstaller closes boomrust only after a yes.** Inno Setup asks after `InitializeUninstall`, so that is too early.
- **Uninstalling deletes the settings, but only files boomrust knows.** A recording that was never saved stays.
- **The taskbar menu is light, also when Windows is dark.** Microsoft's page on dark mode for desktop programs covers title bars and says nothing about standard menus. The ways that other programs use are not documented and could break with any update, and a menu drawn by boomrust would lose what Windows does for screen readers.
- **With a contrast theme, the windows use only its colors.** The capture screen keeps its own, because it has to be visible on any picture, and all its text already lies on a dark ground.
- **Not signed,** because there is no paid certificate. Windows warns once, see the [install help](install.md).

**Left out on Windows:** the permission pages, because Windows has no such permission, and "Show in the Dock", because there is none.

## Linux

This says what the desktops allow, from their source code and protocols: xdg-desktop-portal 1.18 and 1.20, GNOME 46 and 48, KDE Plasma 5.27 and 6.3. What was tried so far is only what
[measurements.md](measurements.md) names.

| | X11 | Sway and others with wlroots' protocols | KDE Plasma on Wayland | GNOME on Wayland |
| --- | --- | --- | --- | --- |
| Read the screen | directly | `wlr-screencopy`, without a question | KWin's `ScreenShot2`, without a question for the installed package. Else the portal | the portal, which asks once |
| Capture screen | a window over everything | `layer-shell` | `layer-shell` | a full-screen window on each display |
| Copy | yes | yes | yes | yes, while a window of boomrust has the keyboard |
| Pin on top | yes | through XWayland | through XWayland | through XWayland |
| Shortcut | directly | bound to `boomrust capture` in the desktop's settings | portal from KDE 6. Before that, bound by hand | portal from GNOME 48. Before that, bound by hand |
| Tray icon | where the desktop has a tray | with a bar that shows them | yes | only with an extension, which Ubuntu includes |
| Highlight windows | yes | no | no | no |
| Highlight a part with Alt | yes | yes, a part of the whole screen | the same | the same |

- **The portal asks once.** It keeps the answer for each app, "no" too. GNOME shows the question only for the app in front,
  so boomrust asks in its main window when somebody captures from there, and not during a capture.
- **The window of the first start waits for the question about the shortcuts.** GNOME and KDE show it in the middle of the screen as
  soon as boomrust starts, and the window would hide it. No app can choose another place there. The window opens after the
  answer, and opening boomrust again shows it at once. The list in the question is long, because everything is on. In return it comes only once.
- **The portal has to know who asks.** It learns that from the name of the systemd unit, or from version 1.20 on from its
  `Registry`. Without either, the answer would count for every program without a name. So boomrust makes sure that it has
  one.
- **KDE gives pictures without a question only to a program whose `.desktop` file asks for `org.kde.KWin.ScreenShot2`.** That
  is KDE's own way, which its screenshot app uses too. KDE compares the full path in that file with the program, so it works
  for the `.deb`. The `.tar.gz` can be anywhere, so there KDE shows its own dialog.
- **The clipboard history needs `data-control`.** boomrust first looks for the standard, `ext-data-control`, and then for the
  older `wlr-data-control`. The KDE of Ubuntu 26.04 has only the first one, and the one of Ubuntu 24.04 only the second. GNOME
  on Wayland has neither. There, a tool that was turned on in another desktop says why only when somebody opens it, because
  a message at each start would be in the way.
- **Desktops were only read, never copied.** GNOME Shell, Mutter and KWin are under the GPL. boomrust has no code from them
  and only uses the published protocols and D-Bus interfaces.
- **The descriptions of Wayland's protocols** come with the `wayland-protocols` libraries, and `NOTICE` has their notices.
  Most are under the MIT license. GPUI also uses KDE's one for blurred windows, which is under the LGPL. Only names, numbers
  and the order of values come from it, and the LGPL allows that in any program.
- **Pins are X11 windows everywhere.** GNOME lets no Wayland window stay on top or choose its place, but its X11 windows can do
  both. One way for all desktops is less code. At a fractional scale, GNOME makes
  pins slightly soft, and up to one pixel off: it draws X11 windows at twice the size, shrinks them, and puts them only at
  whole units of the desktop. boomrust chooses the nearest. On KDE, pins stay exact.
- **boomrust asks in a window of its own look on Linux.** GPUI's own question did not wrap its text, and dimmed the invisible
  border for the shadow too.
  GPUI can put a question below the editor, so that keys reach the editor from there. While the question is open, the
  editor therefore listens to no key at all.
- **The package recommends a decoder for H.264, but does not need it.** Only the window that trims shows pictures from a video,
  and it still trims without them. `gstreamer1.0-libav` brings all of FFmpeg, so whoever wants less can leave it out. The
  [install help](install.md#linux) names it too. In Ubuntu 26.04, GStreamer played boomrust's
  kind of video with that package, and neither without it nor with `gstreamer1.0-plugins-bad` instead.
- **On Sway, a pin puts itself on top again** when a window of another X11 program is used. Versions before 1.11 keep showing
  the pin in front, but would give the mouse to the other window. The keys of a pin don't work on Sway, only the mouse.
- **On Sway, a pin moves at most every 8 ms.** XWayland adds the place of the mouse in the window to the place of the window.
  Right after a move, Sway does not know the new place yet, and the sum is wrong. Pins stopped beside the mouse because of
  that. After the button goes up, the pin waits 20 ms for a last correction from Sway. On a busy
  computer it comes later, so for 250 ms a jump of 8 pixels or more still counts as one.
- **On KDE, boomrust asks for its own windows too.** Since 6.6, KWin leaves out the windows of the program that asks.
- **A new window of boomrust can be hidden on Sway** while another program fills the screen. Sway does that with every
  program.
- **boomrust tells the portal its name only right before it needs the portal.** Desktops with their own way to read the screen
  don't have to wait for that.
- **The portal gives one picture of all displays,** as sharp as the sharpest one. On GNOME with displays at different scales,
  the picture of a coarser display is therefore scaled. The other ways read each display by itself, with its own pixels.
- **On Wayland, no app may ask where other windows are.** So a click there selects the whole display, and only X11 highlights
  windows. Alt still finds a part, because boomrust looks for that in the picture.
- **A shortcut that only the desktop can set is never promised.** Where there is no portal for shortcuts, the first start
  says so, and Settings shows the command to bind.
- **KDE 5 counts as a desktop without that portal.** Its portal answers, but keeps no shortcut and only opens System Settings.
- **boomrust asks for its shortcuts only if the desktop does not have them yet.** KDE 6 up to at least 6.3 opens System
  Settings with every request, so it would do that at every start. GNOME asks again at each start if the user said no.
- **Every item of the tray menu can be reached without a tray:** opening boomrust again shows the main window, and the command line
  does the rest.
- **A capture is a process of its own,** without GPUI. On Wayland, the clipboard belongs to the window that was used last, so
  this process stays until something else is copied. The one in the background only listens, so it stays small.
- **Only x64.** Few Linux desktops run on ARM64 (decided on 2026-12-25). It was built and passed the X11 tests there before,
  so it can come back.
- **Recording uses the system's GStreamer** (LGPL), which reads the screen on X11, reads PipeWire on Wayland, and writes the MP4
  file. ffmpeg can't read PipeWire. Linking to PipeWire itself would need more code and a library in every copy of boomrust.
- **boomrust brings no encoder.** x264 is under the GPL, and patents cover H.264. The user's distribution provides the
  encoder and has settled both. boomrust loads GStreamer only by its public interface, when a recording starts, and in a
  process of its own (`boomrust --record`). So the one in the background needs no memory for it, and boomrust starts without
  GStreamer too.
- **Encoders of graphics cards are tried first,** then x264, then OpenH264. Each one has to encode three test pictures before
  the real recording, because being installed says little.
- **The `.deb` recommends the encoder and does not depend on it.** `apt` installs recommended packages unless told otherwise,
  and everything else works without them.
- **On Wayland, the desktop chooses what a recording may show,** and offers only whole displays. boomrust asks for one, keeps
  the answer for the next time if the desktop allows that, and cuts the selection out of the pictures.
- **The frame around a recording needs a desktop that lets a program place a window.** X11 does, and on Wayland the desktops
  with layers do, such as KDE and Sway (`zwlr_layer_shell_v1`). The recorder shows it, so both end together.
- **GNOME on Wayland has no frame.** It has no such layers, and Wayland's usual windows can't choose their place. X11 windows
  can, through XWayland, but GNOME 50 gave them a soft shadow that reached into the video, by up to 8 of 255. Windows that can be
  see-through had no shadow at 100% and 125%. No document promises that, so an update of GNOME could put the shadow back.
- **boomrust gives each picture of a recording its time itself.** PipeWire counts some from the start of the computer. GStreamer
  would wait as long as the computer already runs before it passes these on, so its part for the screen gets no clock.
  On Sway the recording stopped after one picture before.
- **If the desktop sends no pictures for 10 seconds,** the recording ends and boomrust says so. No broken file is left.
- **A recording ends while 32 MB are free on the disk,** because the list of its frames is written last. Without that list,
  nothing can play the video.
- **Opening boomrust again stops a recording.** GNOME may have no place for an icon with a menu.
- **Messages on Linux have threads of their own.** A desktop whose service for messages hangs would otherwise stop boomrust for
  up to 10 seconds each time, and a timer would be late.
- **Text recognition is Tesseract,** if it is installed. No desktop has an engine of its own.
