# Working on boomrust

Read [SPEC.md](SPEC.md) first.

- [docs/decisions.md](docs/decisions.md) has the choices behind the code, and why. Add new ones there.
- Libraries come from crates.io, unmodified. The one exception is [boomdesign](https://github.com/d-lundy/boomdesign), the design that boomzip has too. After changing one, run `scripts/notice.sh`.
- boomrust is under GPL-3.0-only, but its libraries are not: `deny.toml` has the licenses they may have. Copy no code from GPL projects either.
- Commit messages and titles of pull requests follow [Conventional Commits](https://www.conventionalcommits.org): `feat`, `fix`, `perf`, `refactor`, `docs`, `test`, `build`, `ci` or `chore`, with `!` for a breaking change.
- GitHub runs all tests on every system for each pull request, unless only documents changed. On `main` they run again only when `Cargo.lock` or `ci.yml` changed, for the caches.
- The [README](README.md) stays short. What a tool does, with its picture, is in the [guide](docs/guide.md): change that with the tool. Pictures show made-up content only.

## Limits come before features

The limits are in the [spec](SPEC.md#speed-memory-and-size). Measure before and after a change that could affect them, and say what a new library adds to the app's size.

## Commands

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
scripts/package.sh                                                  # app, disk image, sizes
scripts/package.sh --features measure                               # an app for the next two; never share it
python3 tools/measure.py dist/boomrust.app/Contents/MacOS/boomrust  # speed and memory
python3 tools/soak.py dist/boomrust.app/Contents/MacOS/boomrust     # memory growth
scripts/fuzz.sh 60                                                  # all fuzz targets, needs nightly Rust
scripts/package-linux.sh                                            # Linux: .deb and .tar.gz, sizes
scripts/desktop-linux.sh x11|sway|gnome|kde                         # Linux: uses the program on a virtual desktop
scripts/package-windows.ps1                                         # Windows: both programs and installers, sizes
scripts/check-installer-windows.ps1 <setup> [<other setup>]         # installs, updates and removes it for real
tools/measure.ps1 <boomrust.exe> [-Edit] [-Default]                 # Windows: speed, memory, handles
tools/check-capture.ps1, check-keys.ps1, check-recording.ps1        # Windows: the finished program, for real
tools/window-pictures.ps1 <boomrust.exe> <folder>                   # Windows: pictures, title bar, memory
cargo deny check && cargo audit                                     # licenses, vulnerabilities
gh workflow run CI --ref <branch>                                   # all tests on every system, also without a pull request
scripts/icon.sh                                                     # draws the app icon again
```

## Where things are

| Folder | Job |
| --- | --- |
| `src/core/` | picture, document, drawing, files, settings, messages; no system calls, tested everywhere |
| `src/platform/macos/` | everything that talks to macOS: menu bar, shortcut, permission, capture screen, recording, clipboard, text |
| `src/platform/windows/` | the same for Windows, with the same names: taskbar icon, shortcut, capture screen, recorder, clipboard, text |
| `src/platform/linux/` | the same for Linux: `x11/` and `wayland/` have the capture screen, `bus.rs` talks to the desktop |
| `src/ui/` | the GPUI windows: main window, editor, the small windows over other programs; how they look: [docs/design.md](docs/design.md) |
| `fuzz/` | fuzz targets with small seeds; a workspace of its own, on nightly Rust |
| `docs/` | for users: `guide.md`, `install.md`, `building.md`; for this work: `decisions.md`, `design.md`, `measurements.md`, `hands-on-check.md`, `releasing.md` |
| `tests/` | drives the real capture screen and windows with key and mouse events |

`app.rs` in each platform folder is the menu bar, taskbar or panel process. It starts every GPUI window as its own
process (`boomrust --window <kind>`) and talks to it over pipes, in `link.rs`.

## Good to know

- The menu bar process must not start GPUI. Once started, it keeps about 35 MB until the process ends.
- boomrust is a toolbox: `Switch::TOOLS` in `core/settings.rs` lists the tools. `use_tools` in each `app.rs` is the only place that starts and ends what they need. Whatever runs for a tool belongs there, so that nothing is left when it is off. `tests/capture_screen/tools.rs` checks that with the real program.
- Nothing may poll. The only repeating timers show the time of a running recording, count down before one, keep the frame in its place on Linux while the bar for a recording is open, and look for new copies on a Mac while the clipboard history is on, and read the counters while the main window shows System or Home, or the panel at the icon is open. After ending a program, that window looks up to twelve times whether it is gone. The check for updates has one timer, for its next look.
- Before opening a dialog or starting a capture in `app.rs`, look at `run_now`, `say` and `dialog::is_open`. Events keep arriving while a dialog is open.
- Memory that macOS shares between processes is missing from Activity Monitor. `tools/soak.py` counts it.
- Updates: `core/update.rs` finds, downloads and checks them, `platform/updates.rs` decides when, and `install.rs` in each platform folder puts them in place. `BOOMRUST_UPDATE_PAGE` and `BOOMRUST_UPDATE_KEY` build in another page and key, to try an update. Without a key in `packaging/update.pub`, all of it is hidden.
- A release: test by hand, tag, publish the draft. See [docs/releasing.md](docs/releasing.md).
- Run a debug build after changing Objective-C calls. It checks argument types; release builds do not.
- The capture view is flipped and so are its layers: everything counts from the top left.
- Captures can show private data. Never commit one, and delete test pictures.
- The menu bar process never reads the clipboard for the history. `boomrust --keep-copy` does, and answers with one entry: `platform/history.rs`. On a Mac, `BOOMRUST_CLIPBOARD` gives tests a clipboard of their own.
- `platform/<system>/key_store.rs` keeps the key of a saved clipboard history. On a Mac, tests use a file instead of the Keychain, except on GitHub.
- The log (`log.rs`) holds times and sizes only. Never write anything there that came from the user.
- The command line reaches the running copy through a socket: `core/request.rs`, `platform/macos/requests.rs`.
- `scripts/package.sh` signs with the certificate `boomrust` if the keychain has it. Without it, a rebuild loses the Screen Recording permission.

## On Linux

- `scripts/desktop-linux.sh` changes the settings of the user who runs it. Use it only on GitHub or on a computer that nobody works on. Its pictures and logs are in `target/shots`.
- Capture, pins and the clipboard are processes of their own: `--select`, `--pin` and `--serve-clipboard`. They start `/proc/self/exe`, so they work after an update too.
- [docs/decisions.md](docs/decisions.md#linux) says what each desktop allows. Say what does not work instead of promising it.
- `BOOMRUST_TIMING=1` prints steps with their times.
- Packages are built on Ubuntu 24.04, so that glibc 2.39 is enough. A newer system makes packages that don't run there.

## On Windows

- The scripts in `tools/*.ps1` use the real desktop. They cover it with a test pattern first, and stop if somebody used the PC in the last minute. boomrust's own dummy key counts too, so wait a minute between them.
- Tests must not touch the user's clipboard. `tests/clipboard.rs` shows how to get a separate one.
- `graphics.rs` replaces one function that GPUI imports, to give the driver's memory back. After updating GPUI, check the memory with `tools/window-pictures.ps1`. If GPUI trims its device itself one day, remove the file.
- Everything outside GPUI counts in real pixels from the top left of the first display, so places can be negative.
- The hidden window `boomrust.events` gets every event. Closing it from outside means "quit", and the installer uses that.
- Before running another program or loading a DLL, look at `system.rs`: only Windows' own folder is searched.
- Simulated keys don't reach system menus.
