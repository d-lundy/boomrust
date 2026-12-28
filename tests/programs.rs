//! Tests of the real list of programs, and of starting one.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use boomrust::{core::search::Program, platform::programs};

fn wait(what: &str, is_done: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(30), "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn check(programs: &[Program]) {
    for program in programs {
        assert!(!program.name.is_empty() && !program.place.is_empty());
        assert!(program.name != "boomrust");
    }
}

/// A program that only writes a file, to see that it ran.
#[cfg(unix)]
fn write_program(path: &Path, sign: &Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = format!("#!/bin/sh\necho \"$#\" > '{}'\n", sign.display());
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(target_os = "macos")]
#[test]
fn programs_are_found_and_started() {
    let all = programs::list();
    check(&all);
    for place in [
        "/System/Library/CoreServices/Finder.app",
        "/System/Applications/Calculator.app",
        "/System/Applications/Utilities/Terminal.app",
    ] {
        let found = all.iter().find(|program| program.place == place);
        assert!(!found.unwrap().name.ends_with(".app"));
    }

    let folder = tempfile::tempdir().unwrap();
    let (app, sign) = (folder.path().join("Test it.app"), folder.path().join("ran"));
    write_program(&app.join("Contents/MacOS/test"), &sign);
    let about = r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>test</string>
<key>CFBundleIdentifier</key><string>io.github.d-lundy.boomrust.test-program</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>LSUIElement</key><true/>
</dict></plist>"#;
    std::fs::write(app.join("Contents/Info.plist"), about).unwrap();
    let mut program = Program {
        name: "Test it".into(),
        place: app.to_string_lossy().into_owned(),
    };
    programs::start(&program).unwrap();
    wait("it did not start", || sign.exists());
    program.place.push_str(".gone");
    assert!(programs::start(&program).is_err());
}

#[cfg(target_os = "linux")]
#[test]
fn programs_are_found_and_started() {
    let folder = tempfile::tempdir().unwrap();
    let (first, second) = (folder.path().join("first"), folder.path().join("second"));
    let (tool, sign) = (folder.path().join("my tool"), folder.path().join("ran"));
    write_program(&tool, &sign);
    let write = |data: &Path, id: &str, name: &str, more: &str| {
        let path = data.join("applications").join(id);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let tool = tool.display();
        let text = format!(
            "[Desktop Entry]\nType=Application\nName={name}\nExec=\"{tool}\" one %U\n{more}\n"
        );
        std::fs::write(path, text).unwrap();
    };
    write(&first, "one.desktop", "Mine", "");
    write(&first, "hidden.desktop", "Hidden", "NoDisplay=true");
    write(&second, "one.desktop", "Theirs", "");
    write(&second, "hidden.desktop", "Hidden", "");
    write(&second, "kde/two.desktop", "Two", "");
    write(&second, "gone.desktop", "Gone", "TryExec=/nowhere/at/all");
    write(&second, "io.github.d-lundy.boomrust.desktop", "Itself", "");
    // SAFETY: this is the only test in this program, so nobody reads them meanwhile.
    unsafe {
        std::env::set_var("XDG_DATA_HOME", &first);
        std::env::set_var("XDG_DATA_DIRS", &second);
    }
    let all = programs::list();
    check(&all);
    let names: Vec<_> = all.iter().map(|program| &*program.name).collect();
    assert_eq!(names, ["Mine", "Two"]);

    programs::start(&all[0]).unwrap();
    let said = || std::fs::read_to_string(&sign).unwrap_or_default();
    wait("it did not start", || said() == "1\n");
    std::fs::remove_file(first.join("applications/one.desktop")).unwrap();
    assert!(programs::start(&all[0]).is_err());
}

#[cfg(windows)]
#[test]
fn programs_are_found_and_started() {
    let all = programs::list();
    check(&all);
    // The Character Map is small, and nothing else uses it.
    let map = all.iter().find(|one| one.place.ends_with("charmap.exe"));
    let map = map.unwrap_or_else(|| panic!("{all:?}"));
    programs::start(map).unwrap();
    let end = || {
        let mut end = std::process::Command::new("taskkill");
        end.args(["/F", "/IM", "charmap.exe"]).output().unwrap()
    };
    wait("it did not start", || end().status.success());
    let _: &Path = map.place.as_ref();
}
