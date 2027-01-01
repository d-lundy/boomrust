#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
compile_error!("boomrust runs only on Linux, macOS and Windows");

use std::{io::Write, path::Path, process::ExitCode};

use boomrust::{
    core::{
        history::Source,
        request::{self, Request},
    },
    platform::{self, Start},
    ui,
};

fn main() -> ExitCode {
    #[cfg(windows)]
    platform::console::protect();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--window", kind] => ui::run(kind),
        ["--check-permission"] => {
            if !platform::permission::granted() {
                return ExitCode::FAILURE;
            }
        }
        [order @ ("--read" | "--read-text")] => {
            if !platform::reader::run(order == "--read") {
                return ExitCode::FAILURE;
            }
        }
        [order @ ("--keep-copy" | "--keep-capture")] => {
            let source = match order {
                "--keep-copy" => Source::Copied,
                _ => Source::Recent,
            };
            if !platform::history::keep(source) {
                return ExitCode::FAILURE;
            }
        }
        ["--scroll", order, area] => {
            if !platform::scroll::run(order, area) {
                return ExitCode::FAILURE;
            }
        }
        #[cfg(any(target_os = "linux", windows))]
        ["--record", order, path] => {
            if !platform::recorder::run(order, path) {
                return ExitCode::FAILURE;
            }
        }
        #[cfg(target_os = "linux")]
        ["--select", then] => platform::select::run(then),
        #[cfg(target_os = "linux")]
        ["--serve-clipboard", kind] => {
            if !platform::clipboard::serve(kind) {
                return ExitCode::FAILURE;
            }
        }
        #[cfg(target_os = "linux")]
        ["--pin", ref place @ ..] => {
            if !platform::pin::run(place.first().copied()) {
                return ExitCode::FAILURE;
            }
        }
        ["--at-login"] => platform::run_tray(Start::AtLogin),
        ["--after-restart"] => platform::run_tray(Start::AfterRestart),
        ["--request", line] => platform::run_tray(Start::For(Request::from_line(line))),
        ["--version" | "-V"] => print(&format!("boomrust {}\n", env!("CARGO_PKG_VERSION"))),
        ["--help" | "-h"] => print(&format!("{}\n{}\n", request::HELP, request::LEGAL)),
        [] => platform::run_tray(Start::ByHand),
        // macOS can add arguments of its own, such as -NSSomething.
        #[cfg(target_os = "macos")]
        [first, ..] if first.starts_with('-') && !first.starts_with("--") => {
            platform::run_tray(Start::ByHand);
        }
        _ => {
            #[cfg(windows)]
            platform::console::attach();
            if let Err(reason) = ask(&arguments) {
                eprintln!("{reason}");
                return ExitCode::FAILURE;
            }
        }
    }
    ExitCode::SUCCESS
}

fn print(text: &str) {
    #[cfg(windows)]
    platform::console::attach();
    // Whoever reads this may have stopped, for example `head`.
    let _ = std::io::stdout().write_all(text.as_bytes());
}

fn ask(arguments: &[String]) -> Result<(), String> {
    let folder = std::env::current_dir().map_err(|error| boomrust::core::files::reason(&error))?;
    let request = request::parse(arguments, &folder)
        .map_err(|reason| format!("{reason}\n\n{}", request::HELP))?;
    if let Request::Edit(path) | Request::Trim(Some(path)) = &request {
        check(path)?;
    }
    #[cfg(target_os = "linux")]
    if request == Request::Quit {
        // Nothing starts only to end.
        return platform::requests::pass_on(&request).map(drop);
    }
    platform::requests::send(&request)
}

fn check(path: &Path) -> Result<(), String> {
    if path.is_file() {
        Ok(())
    } else {
        Err(format!("There is no file {}.", path.display()))
    }
}
