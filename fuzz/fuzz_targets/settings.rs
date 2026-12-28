//! Reads any text as the settings file, changes one setting in it, and takes it to another computer.
#![no_main]

use boomrust_fuzz::core::{
    files::Format,
    moving::{self, Moved},
    settings::{self, Amount, Change, LONGEST_DELAY, Settings, Switch, Tool},
    shortcut::{Purpose, Then},
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (u8, bool, u8, &str)| {
    let (which, on, number, text) = input;
    let _ = Moved::read(text);
    if let Ok(file) = moving::write(text, &[], "linux") {
        // What it can't read, it refuses.
        if let Ok(moved) = Moved::read(&file) {
            let new = moved.settings_over("", "linux").expect("it was checked");
            let (new, _) = Settings::parse(&new).unwrap();
            assert!(new.command.is_none() && new.folder.is_none() && !new.clipboard_history);
        }
    }
    let change = match which % 14 {
        0 => Change::Folder(on.then(|| format!("/{number}/\"quoted\"/ü").into())),
        1 => Change::Format(Format::ALL[usize::from(number) % 3]),
        2 => Change::JpegQuality(number.clamp(1, 100)),
        3 => Change::Switch(Switch::ALL[usize::from(number) % Switch::ALL.len()], on),
        4 => Change::Command(on.then(|| format!("upload '{number}' \"$1\""))),
        5 => Change::Color(
            Tool::ALL[usize::from(number) % Tool::ALL.len()],
            [number, 0, 255],
        ),
        6 => Change::Size(
            Tool::ALL[usize::from(number) % Tool::ALL.len()],
            f32::from(number).clamp(1.0, 400.0),
        ),
        7 => Change::LastTool(Tool::ALL[usize::from(number) % Tool::ALL.len()]),
        9 => Change::Then(Then::ALL[usize::from(number) % Then::ALL.len()]),
        10 => Change::Delay(u32::from(number) % (LONGEST_DELAY + 1)),
        11 => Change::LastFolder(format!("/folder {number}").into()),
        8 => {
            let purpose = Purpose::ALL[1 + usize::from(number) % (Purpose::COUNT - 1)];
            Change::Shortcut(purpose, on.then(|| "cmd+shift+c".parse().unwrap()))
        }
        12 => match number % 3 {
            0 => Change::Amount(Amount::Entries, 10 + u32::from(number)),
            1 => Change::Amount(Amount::Days, 1 + u32::from(number)),
            _ => Change::Amount(Amount::Disk, 10 + u32::from(number)),
        },
        _ => Change::Shortcut(Purpose::Choose, "ctrl+shift+x".parse().ok()),
    };
    let before = Settings::parse(text);
    let after = settings::edit(text, &change);
    match (&before, &after) {
        (Err(_), Ok(_)) => panic!("a broken file is never changed"),
        // For example `tools = 8`. The app tells the user instead of throwing it away.
        (Ok(_), Err(reason)) => assert!(reason.contains("is not a table"), "{reason}"),
        _ => {}
    }
    let (Ok((mut expected, _)), Ok(after)) = (before, after) else {
        return;
    };
    // The new file has the change, and every other setting stayed the same.
    expected.apply(&change);
    let (read, _) = Settings::parse(&after).expect("an edited file can be read");
    assert_eq!(read, expected);
    // Comments survive.
    for line in text.lines().filter(|line| line.starts_with("# keep")) {
        assert!(after.contains(line));
    }
});
