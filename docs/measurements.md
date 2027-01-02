# Measured speed, memory and size

The next table is from when boomrust had two tools. The sizes since then, and what each new tool changed, are below it. Speed and memory
were last measured as a whole with six tools, on 2026-12-27, and not yet with all of them.

Version 0.1.0, the packaged app, measured on 2026-12-24 on a Mac with an M4 Max, macOS 27.3 and one 5120x1440 display at scale 1.

| What | Limit | Measured | |
| --- | --- | --- | --- |
| Disk image | 4 MB | **3.0 MB** | met |
| Installed app | 7 MB then, now 7.05 | **6.7 MB** | met |
| Memory, tray only | 20 MB | **14.7 MB** | met |
| Memory 5 s after the last window closed | 20 MB | **17.8 MB** | met |
| Memory, editor with an 892x632 image, at rest | 120 MB | **45 MB** | met |
| Memory, same editor, while its window is drawing | 260 MB | **247 MB** | met |
| Shortcut to visible capture screen | 100 ms | **77 ms**, worst 84 | met |
| Selection to open editor | median 200 ms | **155 ms**, worst 217 (10 editors, measured again on 2026-12-26). 15 more: 163 ms, worst 230 | met |
| CPU while idle | 0 | **0.9 ms in 15 s** (0.006%) | met in practice |

The sizes are from 2026-12-26, with updates. Those made the program 0.1 MB larger. Speed was not measured again after that. The menu bar process, 23 s after the start, needs 12 to 13 MB with the check for updates on, and 12 MB with it off. The processor time is the same.

The switches for the tools, measured on 2026-12-26 against the version right before them, on the same Mac:

| | Before | With the switches |
| --- | --- | --- |
| Memory, tray only, both tools on | 14.7 MB | 14.6 MB |
| Memory, tray only, both tools off | | 14.0 MB |
| Shortcut to visible capture screen, median of 20 | 77 and 82 ms | 76 and 73 ms |
| Selection to open editor, median of 8 | 168 ms | 168 ms |

Memory is the average of 28 starts each, side by side. At rest, neither one did anything in 8 s but the few wake-ups that macOS causes. Shortly before, 5 of 19 starts of the new version did more for some seconds: up to 142 wake-ups, 94 ms of processor time and 24 MB. It did not come back in 72 further starts, so its cause is not known.

| Size | Before | With the switches | With the color picker | With Copy Text | With Keep Awake | With the clipboard history | With keeping it | With recent captures | With trimming | With the GIF | With scrolling capture | With Change Text | With the port finder | With converting | With the ruler | With quick search | With text snippets | With the system monitor |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Mac app, disk image | 6,676 and 2,989 KB | 6,693 and 2,992 KB | 6,709 and 2,994 KB | 6,727 and 3,009 KB | 6,727 and 3,012 KB | 6,844 and 3,070 KB | 6,878 and 3,083 KB | 6,878 and 3,088 KB | 6,850 and 3,112 KB | 6,867 and 3,130 KB | 6,883 and 3,139 KB | 6,900 and 3,149 KB | 6,933 and 3,159 KB | 6,950 and 3,172 KB | 6,950 and 3,176 KB | 6,983 and 3,191 KB | 7,033 KB, not measured | 7,083 KB, not measured |
| Windows x64 app, installer | 8,318 and 4,644 KB | 8,329 and 4,648 KB | 8,337 and 4,651 KB | 8,533 and 4,731 KB | 8,542 and 4,735 KB | 8,721 and 4,789 KB | 8,757 and 4,803 KB | 8,769 and 4,808 KB | 8,741 and 4,833 KB | 8,767 and 4,843 KB | 8,788 and 4,849 KB | 8,830 and 4,858 KB | 8,866 and 4,869 KB | 8,905 and 4,876 KB | 8,911 and 4,877 KB | 8,959 and 4,889 KB | 9,044 and 4,911 KB | 9,084 and 4,924 KB |
| Windows ARM64 app, installer | 7,493 and 4,464 KB | 7,503 and 4,468 KB | 7,510 and 4,470 KB | 7,703 and 4,549 KB | 7,711 and 4,552 KB | 7,866 and 4,602 KB | 7,901 and 4,615 KB | 7,912 and 4,619 KB | 7,876 and 4,645 KB | 7,901 and 4,654 KB | 7,918 and 4,660 KB | 7,957 and 4,672 KB | 7,991 and 4,680 KB | 8,024 and 4,690 KB | 8,030 and 4,693 KB | 8,074 and 4,706 KB | 8,154 and 4,727 KB | 8,191 and 4,738 KB |
| Linux program, `.deb`, `.tar.gz` | 17,460, 6,142 and 7,888 KB | 17,481, 6,151 and 7,901 KB | 17,490, 6,154 and 7,905 KB | 17,689, 6,243 and 8,006 KB | 17,718, 6,253 and 8,019 KB | 17,967, 6,337 and 8,127 KB | 18,082, 6,373 and 8,181 KB | 18,103, 6,381 and 8,189 KB | 18,114, 6,387 and 8,186 KB | 18,145, 6,401 and 8,201 KB | 18,165, 6,412 and 8,215 KB | 18,214, 6,423 and 8,237 KB | 18,261, 6,436 and 8,256 KB | 18,304, 6,454 and 8,276 KB | 18,311, 6,454 and 8,277 KB | 18,375, 6,474 and 8,309 KB | 18,475, 6,507 and 8,351 KB | 18,526, 6,520 and 8,374 KB |

The versions in this table still had the license texts of all three systems. Since each has only its own, the app is 99 KB smaller
on Windows and 58 KB on the Mac. With the system monitor, that is 7,025 and 3,218 KB on the Mac, 8,987 and 4,906 KB on Windows x64,
8,094 and 4,723 KB on Windows ARM64, and 18,528, 6,511 and 8,363 KB on Linux.

Since boomrust draws its icons itself and has only the decoders it needs (2026-12-28), it is smaller:

| Size | Before | Now |
| --- | --- | --- |
| Windows x64 app, installer | 8,990 and 4,906 KB | 8,624 and 4,805 KB |
| Windows ARM64 app, installer | 8,096 and 4,723 KB | 7,786 and 4,628 KB |
| Linux program, `.deb`, `.tar.gz` | 18,528, 6,511 and 8,363 KB | 17,276, 6,173 and 7,867 KB |
| Mac, only the program | 6,843 KB | 5,895 KB |

The menu bar process needs 12.4 MB before and after. The Settings window needs 32 MB instead of 28, because GPUI keeps colored
pictures in a texture of 4 MB, and icons are now such pictures (3 starts each on a Mac). Drawing an icon takes 0.02 ms, once for each
size and color. How fast the windows open was not measured, because the display was asleep.

With unit conversion, the last colors, QR codes from any text, Keep Awake until a time, File Check, the timer, and settings in a file
(2026-12-28):

| | Before | Now |
| --- | --- | --- |
| Windows x64 app, installer | 8,624 and 4,805 KB | 8,713 and 4,834 KB |
| Windows ARM64 app, installer | 7,786 and 4,628 KB | 7,868 and 4,656 KB |
| Linux program, `.deb`, `.tar.gz` | 17,276, 6,173 and 7,867 KB | 17,379, 6,210 and 7,918 KB |
| Mac, only the program | 5,883 KB | 5,933 KB |
| Mac app, disk image | not measured | 6,148 and 2,918 KB |
| Memory, tray only, with all tools on | 11.9 MB | 11.9 MB, and 12.6 to 13.3 MB while a timer runs |
| Memory, the Settings window | 32 MB | 32 MB |
| Processor time at rest, in 4 s | 1.2 ms | 1.1 ms |

The Mac app and its disk image were packaged on a Mac without the certificate, all other sizes are from GitHub. Memory and time are from
a Mac, 3 starts each. A timer that runs uses no processor time that could be told apart from none, except for
9 ms when it starts. The window of File Check needs 25 to 33 MB. How fast windows open was not measured, because the display was asleep.

With drawing on the screen, renaming, the comparison of copied texts, dates in Quick Search, passwords and moving windows (2026-12-30):

| | Before | Now |
| --- | --- | --- |
| Windows x64 app, installer | 8,746 and 4,852 KB | 8,953 and 4,922 KB |
| Windows ARM64 app, installer | not measured | 8,087 and 4,742 KB |
| Linux program, `.deb`, `.tar.gz` | not measured, 6,235 and 7,950 KB | 17,765, 6,373 and 8,125 KB |
| Mac, only the program | 5,949 KB | 6,100 KB |
| Mac app, disk image | not measured, 2,956 KB | 6,352 and 3,027 KB |
| Memory, tray only, with no tool on | 11.9 to 12.1 MB | 11.4 to 11.7 MB |
| Memory, tray only, with all tools on | 11.6 to 12.0 MB | 11.5 to 12.0 MB |
| Processor time at rest, in 4 s | 0.5 to 0.6 ms | 0.5 to 0.7 ms |

The packages are from GitHub. Memory and time are from a Mac, 3 starts each. The Windows x64 app is 47 KB below its limit, so the next
tool needs more room first.

With one main window, the panel at the icon, and the bars for recording and drawing (2027-01-02):

| | Before | Now |
| --- | --- | --- |
| Windows x64 app, installer | 8,953 and 4,922 KB | 9,237 and 4,995 KB |
| Windows ARM64 app, installer | 8,087 and 4,742 KB | 8,349 and 4,818 KB |
| Linux program, `.deb`, `.tar.gz` | 17,765, 6,373 and 8,125 KB | 18,006, 6,469 and 8,233 KB |
| Mac app, disk image | 6,352 and 3,027 KB | 6,551 and 3,119 KB |
| Memory, tray only | 11.5 to 12.0 MB | 12 MB |
| Memory, the main window | | 32 MB |

The packages are from GitHub, and memory is from a release build on a Mac. The Windows x64 installer is 5 KB below its limit. A larger
dictionary and longer matches for its compression save only 1 to 2 KB, so they were not kept. The next larger function needs more room
first.

The color picker changed neither speed nor memory: the capture screen opened in 71 and 70 ms instead of 72 and 72 ms (2 rounds of 12), and the menu bar process needed 14.7 MB before, after, and with all tools on (averages of 6 starts each). The picker itself opens as fast as the capture screen: 63 ms from the command to the window, against 59 ms (medians of 6, without the time that macOS then needs to show it).

Copy Text changed neither speed nor memory: the capture screen opened in 73 ms before and after (12 captures each), and the menu bar process needed 14.8 MB before, 14.7 MB after, and 14.6 MB with all tools on (4 starts each). Reading takes a process of its own, 0.1 s for an empty area and 0.2 to 0.6 s for a window full of text, with 160 to 180 MB for that moment. The first text after an update takes about 13 s, because macOS prepares its engine once for each version of a program. On Windows and Linux, the QR reader makes the program about 200 KB larger. Macs have one built in.

Keep Awake changed neither speed nor memory: the capture screen opened in 73 ms instead of 74 (12 captures each), and the menu bar process needed 15.1 MB before and after, and with all tools on (2 starts each). While it kept a Mac awake, the process stayed at 15 MB and used no processor time that could be measured in 12 s.

The clipboard history, measured on 2026-12-27 with a release build, 64 entries and 30 pictures of 2880x1800:

| | Limit | Measured | |
| --- | --- | --- | --- |
| From the command to the visible window | 200 ms | **156 ms** (median of 8), worst 214, the first one | met |
| Memory, tray only, with an empty history | 20 MB | **12.1 MB** | met |
| Memory, tray only, with those 64 entries | 20 MB | **14.2 MB**, with 183 MB of pictures on the disk | met |
| Memory, tray only, with 2 MB of text | 20 MB | **15.6 MB**, the same after opening the window 8 times | met |
| Memory of the window | none set | **40 to 43 MB** | |

On a Mac, looking twice a second whether something was copied takes 0.16 ms of processor time a second (0.016%), and only while the tool is on.

Keeping the history after quitting, measured the same way: with 64 entries, 30 pictures and four long texts, the tray needed 14.0 MB instead of 13.5 MB. Encrypting 2 MB of text takes 18 ms after a copy, on a thread of its own.

All six tools together, measured on 2026-12-27 on the same Mac, against the version with Copy Text but without Keep Awake and the clipboard history:

| | Before | Now | Now, with all tools on |
| --- | --- | --- | --- |
| Shortcut to visible capture screen, median | 76 ms | 76 ms | 77 ms |
| Memory, tray only, just after the start | 13.0 MB | 13.2 MB | 13.3 MB |
| Processor time at rest, in 3 s | 0.35 ms | 0.36 ms | 0.65 ms |

These are 3 to 13 rounds of 12 to 14 captures each. In some rounds of both versions, 3 to 5 captures in a row took 150 to 370 ms. In those moments, another program on that Mac used almost four processor cores, once every two minutes.

Recent captures, measured on 2026-12-27 on the same Mac with captures of 2880x1400 that opened in the editor, 2 rounds of 8 each: with them on, the editor opened after 156 and 167 ms, and with them off after 159 and 167 ms (medians). The capture screen opened after 70 and 71 ms instead of 70 and 73 ms. The menu bar process needed 16.4 to 16.6 MB after that, on or off.

Change Text, measured on 2026-12-27 on the same Mac: the menu bar process needed 12.8 to 12.9 MB before and after, and 12.8 to 12.9 MB with all tools on, against 12.8 to 13.0 before (3 starts each). With 1 MB of text, most changes take 1 to 3 ms. The slowest one, capitalizing every word, takes 36 ms. The window needs 32 MB then. How fast it opens was not measured, because the display was asleep.

Converting, measured on 2026-12-27 on the same Mac: a photo with 12 million pixels took 0.27 seconds to JPEG, 0.35 to WebP and 0.43 to PNG, and 0.18 to 0.22 seconds with 1920 pixels on the longest side. The menu bar process needed 12.8 to 13.0 MB before and after, with all tools on and with none (3 starts each). The empty window needs 27 MB, and more while it converts: about 100 MB for such a photo, as calculated from its size.

The screen ruler, measured on 2026-12-27 on the same Mac: on a picture of 5120x2880, finding the lines took 2 ms, at worst 6 (200 places). The menu bar process needed 12.5 to 13.1 MB before and after, with all tools on and with none (3 starts each).

Quick search, measured on 2026-12-27 on the same Mac: reading the names of 91 programs took 5 ms, and 13 the first time. Finding the right ones took 0.03 ms. The menu bar process needed 12.6 to 13.3 MB, against 12.5 to 13.0 before, with all tools on and with none (3 starts each).

The system monitor, measured on 2026-12-27 on the same Mac: one look takes 1.3 ms. Its open window needed 0.04 s of processor time in 30 seconds, which is 0.1% of one core, and 22 MB. The menu bar process needed 12.6 to 13.0 MB, against 12.6 to 13.3 before, with all tools on and with none (3 starts each).

System in the main window, measured on 2027-01-01 with a debug build on a Mac with 14 cores: the window needs 43 MB between two looks. While it draws, macOS
counts 200 MB more for the graphics card, and takes them back as soon as nothing has been drawn for about a second. So the page only
draws when it has something new: every two seconds, or every second while a timer runs. An empty Home needs 33 MB.

Text snippets, measured on 2026-12-27 on the same Mac: the menu bar process needed 12.7 to 13.1 MB, against 13.0 to 13.3 before, with all tools on and with none (3 starts each).

The port finder, measured on 2026-12-27 on the same Mac: the menu bar process needed 12.8 to 13.0 MB before and after, with all tools on and with none (3 starts each). Reading the list took 2 ms with 70 open ports. The window needs 29 MB.

Trimming, measured on 2026-12-27 on the same Mac: the menu bar process needed 12.6 to 13.0 MB instead of 12.9 to 13.2. The window needs about 240 MB for a few seconds, while macOS reads the pictures from the video, and then 46 to 50 MB. That was the same with a video of 20 minutes and 1.1 GB. The program would have grown by about 85 KB on Windows, but `NOTICE`, which is part of it, now prints equal license texts only once and is 110 KB smaller.

A GIF, measured on 2026-12-27 on the same Mac: 8 s of a made-up desktop at 1920x1200 became a GIF of 960x600 with 80 pictures and 968 KB. That took 4.9 s, of which macOS needed 4.7 to read the video. The same length of a video with many colors and much movement, at 1280x720, took 1.6 s and gave 2.7 MB.

Scrolling capture, measured on 2026-12-27 with a release build on the same Mac: putting a picture of 1200x1000 with 250 new rows into the long one takes 14 ms, at worst 19, and a new picture is taken every 100 ms. Since half-painted pictures are recognized, small steps take as long as before, and 250 new rows at once take twice as long (34 instead of 18 ms, measured one after the other in one test). For a page of 1200x15,750, the process that does this needs 85 MB. One picture of 500x300 takes 19 to 44 ms on a GitHub runner with macOS 15.

These tools were not measured on a Windows PC.

On the virtual Linux desktops, the capture screen opened in 34 to 67 ms instead of 54 to 84, but GitHub's computers differ from run to run, so that says only that nothing got slower. The tray needed 6.8 to 7.9 MB instead of 7.0 to 8.0. KDE 5.27 is apart, with 0.8 s instead of 1.0. On Windows, speed and memory were not measured again.

Runs: 3 rounds of 6 captures that each opened an editor. Idle CPU is from an earlier build of the same day.

## Why the editor uses more while it draws

Apple's graphics driver adds about 193 MB to any program that draws with Metal on this Mac, and takes it back 1 to 2 seconds after the last frame. boomrust can't change this: GPUI draws everything with Metal.

`footprint` lists it as "Owned physical footprint (unmapped) (graphics)". A small test window without GPUI or boomrust, which only clears itself or draws one triangle, showed how little it depends on the program:

| Test window | Driver memory |
| --- | --- |
| 956x862, 3 buffers | 194 MB |
| 956x862, 2 buffers | 194 MB |
| 100x100 | 193 MB |
| 1900x1300 | 194 MB |
| 30 or 2 frames a second | 193 MB |
| Only copies pixels, draws nothing | 136 MB |

The editor, with a key pressed every 30 ms or as fast as it can follow:

| Picture | While drawing | At rest | Driver, while drawing | Everything else, while drawing |
| --- | --- | --- | --- | --- |
| 892x632 | 250 MB | 48 MB | 201 MB | 49 MB |
| 2560x1440 | 312 MB | 104 MB | not separated | not separated |

This was a build with test keys, which needs about 3 MB more. So boomrust and GPUI stay far below 120 MB with the picture from the spec, and the driver alone is above it. That is why the limit while drawing is 260 MB on macOS. At rest it is 120 MB.

The cause is not in shared code. [Windows](#windows) has another driver and stays far below 120 MB.

## When the editor opens slowly

GPUI prepares its shaders when a window opens, and macOS keeps the result. Without that kept result the first editor took 365 to 382 ms, and the next ones about 105 ms (3 tries). Users rarely meet this: the welcome window already prepares the shaders (104 ms for the first editor after it), and a new build of boomrust keeps them (131 ms). It can come back if macOS clears its cache. Earlier rounds had single openings of 221 and 248 ms. That did not happen again in 18 openings, so their cause is not proven.

Building with the full Xcode and without `runtime_shaders` would prepare part of this in advance. That is not tried yet.

## More measurements

- **Memory growth:** level at 18 to 19 MB after 30 captures and after 10 editors. `leaks` finds nothing, and no shared memory is left behind.
- **Highest in the menu bar process:** 20.3 MB for a moment, while it hands a picture to the editor. The limit is for the time when nothing happens.
- **With icon buttons and the log on:** 15.0 MB in the tray, 18.1 MB after captures, 75 ms to the capture screen.
- **Recording the whole display:** 19 MB in boomrust. macOS makes the video in a process of its own.
- **The frame around a recording** needs about 0.5 MB more while recording 800x600: 17.1 to 17.8 MB instead of 16.6 to 17.5 MB. The processor time stays the same, 43 to 46 ms in 10 s instead of 41 to 45. Every pixel of the videos was the same with the frame and without it.
- **Colors in the editor:** compared with the file, the average difference is 0.2 of 255 steps, from rounding for the display.
- **Fuzzing:** 17 minutes for each target, and one more minute each after later changes. None found a bug. Runs in total: pictures 1,423,372, messages 10,872,190, settings 7,131,141, editor 753,923.

## How it was measured

- **Speed:** `tools/measure.py`, with an app from `scripts/package.sh --features measure`. boomrust starts captures by itself through the same function the shortcut calls. A second program watches the display and reports when the change was visible. The time macOS needs to pass the key press to boomrust is not included.
- **The editor's time** starts with the selection. boomrust starts the editor at that moment, before anyone asks for it. Until 2026-12-26, the test waited 300 ms before it asked, and that pause was missing in the published times (109 ms on the Mac). Somebody who needs that long to click **Edit** still sees the editor after about 110 ms. The test notices when a window is empty at first and gets its picture later. That did not happen on the Mac.
- **Memory:** the "physical footprint", the number Activity Monitor shows.
- **Memory growth:** `tools/soak.py`.
- **Idle CPU:** processor time used in 15 seconds with only the tray running. Nothing polls. The few wake-ups come from macOS.
- **Size:** sum of the files in the `.app`, and the `.dmg` file, from `scripts/package.sh`.

Close everything else that uses the processor or the screen first. A video encoder in the background made captures 17 ms slower.

## Not tested

- Any other display: a second one, scale 2, or a wide-gamut or HDR profile. Tests cover the arithmetic for scale 2, with a made-up picture.
- Intel Macs, and any macOS version other than 27.3. The app needs 15.2 or later.
- Full-screen apps and several Spaces.
- Everything in [hands-on-check.md](hands-on-check.md).

# Windows

Measured on 2026-12-25 with the release build, on a PC with a Snapdragon X2 Elite, 32 GB, Windows 11 (build 28000), one 2880x1920 display at 200%.

| What | Limit | ARM64 | |
| --- | --- | --- | --- |
| Installer | 5 MB | **4.4 MB** | met |
| Installed app, without the uninstaller | 8.5 MB | **7.4 MB** | met |
| Memory, tray only | 20 MB | **1.7 MB** | met |
| Memory after the last window closed | 20 MB | **2.2 MB** | met |
| Memory, editor with an 892x632 image, at rest | 120 MB | **55 to 91 MB** | met |
| Memory, same editor, while drawing | 120 MB | **62 MB** | met |
| Shortcut to visible capture screen | median 120 ms | **55 ms**, worst 69 (94 captures) | met |
| Selection to open editor | median 200 ms | **94 ms**, worst 121 (15 editors) | met |
| CPU while idle | 0 | **0 ms in 10 s** | met |

The size of the ARM64 app is from the later build with the license texts of all libraries. The other x64 sizes on this page are from before that. With updates, on 2026-12-26, the x64 app has 8.3 MB and its installer 4.6 MB.

The **x64** version is larger: installer **4.6 MB**, app **7.9 MB**, both met. Run on the same PC, where Windows translates it, it needs 10 MB in the tray, 88 MB for the editor at rest and 74 MB while drawing.

On a real **x64** PC (Ryzen 7 PRO 7840U, Radeon 780M, 2880x1800 at 175%), Windows 11 (build 26300), measured on 2026-12-25 with the release build:

| What | Limit | x64 | |
| --- | --- | --- | --- |
| Installer | 5 MB | **4.6 MB** | met |
| Installed app, without the uninstaller | 8.5 MB | **7.9 MB** | met |
| Memory, tray only | 20 MB | **1.6 MB** | met |
| Memory after the last window closed | 20 MB | **2.0 MB** | met |
| Memory, editor with an 892x632 image, at rest | 120 MB | **34 MB**, 41 MB after drawing | met |
| Memory, same editor, while drawing | 120 MB | **48 MB** | met |
| Shortcut to visible capture screen, no highlighted windows, no magnifier | median 120 ms | **105 ms**, worst 138 (30 captures). Later **134 ms**, worst 176 (100 captures) | not always |
| The same as a new user has it, with both | median 120 ms | **98 ms**, worst 168 (30 captures) | met |
| Selection to open editor | median 200 ms | **160 ms**, worst 180 (15 editors) | met |
| CPU while idle | 0 | **0 ms in 15 s** | met |

The capture screen varies from run to run there, and one run of 100 captures on 2026-12-26 was over the limit. All of the difference was the time until Windows had handed over the picture: 94 ms, against 55 ms with the same build when an editor opened after each capture. Why is not known yet. With a build just before the final one, runs of 30 to 50 captures had medians of 103 to 108 ms, and the worst capture took 174 ms.

- **Memory** is what only this process uses and is in real memory, the number in Task Manager. With what Windows moved to the disk, it is about 20 MB more for a window and 3.7 MB for the tray.
- **The graphics driver** keeps another 65 MB for the editor in memory it shares with the graphics chip. Task Manager shows it in its own column. It is not in the numbers above.
- **During a capture** the taskbar process needs 66 MB, for three pictures of the display. All of it goes back at once.
- **Recording** 800x600: 63 to 91 MB in the recorder, 2 to 3 MB in the taskbar process. The video had 30 pictures a second, none missing in 5 s, and an average color difference of 0.7 of 255. A tone that started together with a flash is 0.11 s early in the file.
- **Recording on the x64 PC,** also 800x600: 33 to 44 MB in the recorder, 53 MB with sound, and 2 MB in the taskbar process. Windows reads 30 pictures a second from the file. Missing pictures, colors and the timing of the sound were not checked there.
- **The frame around a recording** made no difference that could be measured, on GitHub's virtual PCs (x64 and ARM64), recording 800x600. The taskbar process needs 2.0 to 2.1 MB with it and without it, and no processor time in 10 s.
- **Growth:** 2.2 MB and 250 handles after 16 captures, 2.2 MB and 251 handles after 30. On the x64 PC 1.9 MB and 222 handles after 30, and the same after 100 with a build just before the final one.

## How fast the capture screen opens

A thread now reads the display while the main thread prepares the window, and dimming takes 4 ms instead of 23. Both versions in turn on the ARM64 PC, 32 captures each:

| Settings | Before | Now |
| --- | --- | --- |
| No highlighted windows, no magnifier | median 72 ms, worst 84 | median **54 ms**, worst 65 |
| As a new user has them, with both | median 76 to 77 ms, worst 86 | median **54 to 55 ms**, worst 69 |

30 more captures in a row with the default settings: median 55 ms, worst 64.

- **On the x64 PC** the median fell from 144 to 169 ms to 103 to 108 ms. The worst was 174 ms. About 65 ms pass until Windows has handed over the picture, and 30 ms on the ARM64 PC. boomrust can't make that faster. So the limit on Windows is a median of 120 ms.
- **The measuring itself slowed captures down.** Looking at a pixel makes other programs that read the screen wait. `tools/measure.ps1` now pauses until boomrust has its picture. An earlier number for the old version, 81 ms, still has that error. `BOOMRUST_WATCH_ALL=1` measures the old way.

## How fast the editor opens

Both PCs measured the editor's times in the tables above on 2026-12-26, after two mistakes in the measuring were removed. Neither saw another color before the picture. Until then, the test waited 300 ms before it asked for the editor. And `tools/measure.ps1` took every unknown color in the middle of the display for the editor. Some of those were too early: on the ARM64 PC, 4 of 15 openings counted after 26 to 36 ms, although the picture came after about 110 ms. Now only the colors of the picture count, and only once they no longer change.

GPUI shows a window before it has drawn it. Until then the window is see-through, and Windows 11 fades it in. boomrust now keeps it hidden until its first picture is drawn. Before and after, on GitHub's virtual PCs without a graphics card. Each time is the median of 60 editors, 2 runs before and 4 now:

| From the selection until the picture is complete | Before | Now |
| --- | --- | --- |
| Windows 11, ARM64 | 317 to 331 ms | **110 to 165 ms** |
| Windows Server 2025, x64, which does not fade windows | 152 to 153 ms | **108 to 146 ms** |

- **Before the picture,** another color can still show. In 240 openings on Windows 11 it did 28 times, and 26 of them were the window of another program, which Windows brings forward when the capture screen closes. The other 2 times it was that same color, seen through boomrust's window before it had drawn. The script names the program's kind of window.
- **With `-Edit`, the script gives no time for the capture screen.** It closes 1 ms after it opened, often before the display has shown it once.
- **On both PCs** the editor had its picture after 37 ms (ARM64) and 79 ms (x64), and had drawn after 80 and 134 ms. It can start a moment before the selection is complete, because boomrust starts it when the mouse button goes up.
- **Nothing leaks:** the handles rise once, from 184 to about 225 with the first captures, and then stay level: 222 after 10 captures and 223 after 100, with editors 229 and 230. The ARM64 PC stays at about 250 and the x64 PC at about 220, also after 100. `tools/measure.ps1 <boomrust.exe> -Captures 100` prints a count after every 10.
- **Many times are nearly equal,** because a display shows something new only at its own pace, every 16.7 ms at 60 Hz. The script prints that pace, and when the editor started, had the picture, opened its window and had drawn. On the virtual PCs, the picture was on the display 20 to 60 ms after it was drawn.

## Why the sizes are larger than on the Mac

The limits on the Mac are 4 and 7.05 MB. The Windows version can't keep them, so it has its own.

- **The installer:** the ARM64 app is 2.3 MB when compressed, the x64 app 2.6 MB. The other 2 MB are Inno Setup itself. No setting makes that smaller.
- **The app:** GPUI brings decoders for pictures that boomrust does not need, like EXR and TIFF, because its clipboard on Windows can read them all, and its own text and SVG drawing. On macOS, the system does more of this. boomrust can't turn them off, because GPUI chooses them. Linking the C library from Windows already saved 0.1 MB. Building the two libraries that draw and compress for size as well saves another 0.1 MB, but would slow down drawing.
- The uninstaller of Inno Setup adds 4.4 MB to the folder.

## Why windows needed 280 MB at first

GPUI sends each letter and icon to the graphics card by itself. Qualcomm's driver sets aside 4 MB for each of these and keeps them. A test program without GPUI showed the same: 64 small updates cost 262 MB. After Windows' call `Trim` it was 22 MB. The call takes 25 ms the first time and under 1 ms later. boomrust now makes it 0.25 s after a window draws. AMD's driver on the x64 PC does not keep the memory, and the call does no harm there.

## Not tested on Windows

- Windows 10, and graphics other than Qualcomm's and AMD's.
- Two displays, other scales than 175% and 200%, and HDR. For the frame around a recording, 100%, 125%, 150% and 200% were tested by telling only the frame about the scale. Unit tests cover the arithmetic, also with negative places.
- The microphone, logging out and in, and a real contrast theme. The colors of one were tried in a debug build.
- Fuzzing: the targets need nightly Rust, which this PC does not have. They test code that is the same on macOS.
- Everything in the Windows part of [hands-on-check.md](hands-on-check.md).

# Linux

Measured on 2026-12-26 with the installed x64 package, on **virtual desktops** of GitHub's computers: 4 shared processors, one 1280x800 display and no graphics card. A program used boomrust like a person, on a screen with a made-up picture. **Nobody has used it on a real desktop yet.**

| What | Limit | Measured | |
| --- | --- | --- | --- |
| `.deb` | 7 MB | **6.1 MB** | met |
| `.tar.gz` | 8.5 MB | **7.9 MB** | met |
| Program | 19 MB | **17.5 MB** | met |
| Memory, tray only | 20 MB | **8 to 10 MB**, 7 to 9 MB after captures | met |
| Shortcut to visible capture screen, X11 | median 100 ms | **36 to 63 ms**, worst 75 (medians of 15 captures each) | met |
| The same on Sway | median 100 ms | **54 to 73 ms**, worst 75 (medians of 15 captures each) | met |
| CPU while idle | 0 | **0 ms in 15 s** | met |
| Memory in the background during a recording | 20 MB | **4 to 7 MB** | met |

- **The times** start with the last key going down, and end when another program sees the capture screen. That program needs up to 10 ms to look, which is in the times.
- **On KDE 6.6** the same took 91 ms (median), and 95 ms at most.
- **On KDE 5.27** it took 0.6 to 1.7 s. KWin itself needs most of that: from 370 ms until it lets a new program in, and 200 ms to show a window without a graphics card. A picture of the screen takes 40 ms. Real KDE computers should be faster, but nobody has measured one.
- **On GNOME** it can't be measured this way, because GNOME takes only one picture at a time. By boomrust's own clock, 77 to 88 ms pass until the window is sent.
- **The capture screen** needs 7 to 10 MB while it is open, a pinned picture 1.5 to 3 MB.
- **The editor** needed 64 to 131 MB and Settings 58 to 108 MB, with the program that draws in place of a graphics card. It opened after 0.4 to 3.4 s. These numbers say little about real computers, so there are no limits for them yet.

- **Recording** 520x312 needs a process of its own with 36 to 45 MB, or 65 to 67 MB with sound. The videos had 30 pictures a second and the right length, and no color was off by more than 4 of 255. While something moved, 64 to 87% of the pictures were new. The encoder was x264. **No encoder of a graphics card was tested.**
- **The frame around a recording** needs less than 1 MB more in the recorder, while recording 800x600: 74.1 to 74.7 MB instead of 74.3 to 74.4 on X11, 78.4 to 78.9 instead of 78.0 to 78.1 on Sway, and 77.4 to 77.5 instead of 77.5 to 77.7 on KDE. The processor time stays the same.

## Which desktop was tested, and how

Every line is a real use of the installed package, with a fake mouse and keyboard. Every pixel of the copies and files was compared.

| | X11 (Openbox) | Sway 1.9 and 1.11 | GNOME 46 and 50 | KDE Plasma 5.27 and 6.6 |
| --- | --- | --- | --- | --- |
| Capture and copy | yes | yes | yes | yes |
| Save, `--copy`, cancel | yes | yes | yes | yes |
| Pin, move the pin, close it | yes | yes | yes | yes |
| Editor opens and copies | yes | yes | yes | yes |
| Settings on a second start | yes | yes | yes | yes |
| Icon, its menu, and Quit | yes, with a made-up panel | the same | the same | the same |
| Capture after a new start | yes | yes | yes | yes |
| Record a moving and a still picture, stop at once, save after a crash | yes | 1.11 only | yes | 6.6 only |
| Frame around a recording, at 100%, 125%, 150% and 200%, and not in the video | yes | 1.11 only | has none | 6.6 only |
| Record with sound, and until the disk is full | yes | not tested | not tested | not tested |
| Shortcut | its own | set in the desktop | 50: from its question. 46 has none, so by command | 6.6: from its question. 5.27 has none, so by command |

## Memory over many captures on Linux

It does not keep growing. On X11, GNOME 50 and KDE 6, 300 captures in a row, half of them copied. The numbers are what belongs to the process alone, and with its share of the libraries that others use too:

| Captures | X11 | GNOME 50 | KDE 6 |
| --- | --- | --- | --- |
| 0 | 7.2 / 9.5 MB | 7.3 / 9.5 MB | 6.8 / 9.3 MB |
| 50 | 8.2 / 10.7 MB | 8.0 / 10.5 MB | 8.5 / 10.8 MB |
| 150 | 8.9 / 11.0 MB | 8.4 / 10.7 MB | 8.7 / 11.0 MB |
| 300 | 9.0 / 11.1 MB | 8.4 / 10.7 MB | 8.4 / 10.8 MB |

The number of open files and threads stays the same. `BOOMRUST_SOAK=300 scripts/desktop-linux.sh gnome` measures it again.

## Not tested on Linux

- A real computer, a graphics card, and a real person. [hands-on-check.md](hands-on-check.md) lists what to try.
- **A finished recording on KDE Plasma 5.27.** Its question was answered with yes and everything was connected, but without a graphics card KWin sent no pictures. boomrust says so then, and leaves no file.
- **Recording on Sway in Ubuntu 24.04.** Version 0.7 of its helper takes only pictures that are in the memory of a graphics card. Version 0.8 in Ubuntu 26.04 takes others too.
- Two displays. At 125%, 150% and 200%, only the frame around a recording was tested.
- GNOME's question about pictures of the screen. The tests answer it beforehand.
- Paste into other programs, input methods, screen readers, and logging out and in.
- Fedora, Arch and others. The `.tar.gz` was not installed either, but it holds the same files as the `.deb`.

# Why GPUI does not draw the capture screen

Measured on 2026-12-23 with the first test builds.

| What | Limit | AppKit (shipped) | GPUI, in the tray's process | GPUI, in its own process |
| --- | --- | --- | --- | --- |
| Capture command to visible screen, median | 100 ms | **43 ms** | 76 ms | 247 ms |
| Same, worst (the first after launch) | 100 ms | **84 ms** | 139 ms | 253 ms |
| Memory, tray only | 20 MB | **13.6 MB** | 12.5 MB | same as AppKit |
| Memory during a capture | none set | 15.3 MB | 341 MB | not measured |
| Memory 5 s after it closes | 20 MB | **15.3 MB** | 48.7 MB | same as AppKit |
| Idle CPU | 0 | **0.85 ms in 20 s** (0.004%) | not measured | not measured |
| Installed app | 7 MB | **0.53 MB** | 4.8 MB | about 4.8 MB |
| Disk image | 4 MB | **0.41 MB** | 1.9 MB | about 1.9 MB |

GPUI misses the speed and memory limits for this window.
