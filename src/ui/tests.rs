//! Drives the settings and first-run windows.

use std::{fs, path::Path, rc::Rc};

use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

use super::{
    controls::{ANNOUNCED, Urgency},
    outside::Outside,
    question,
    settings::{SettingsWindow, UPDATES},
    shortcut_field::Step,
    stand_in::{StandIn, check_controls},
    welcome::Welcome,
    *,
};
use crate::core::{
    color::ColorFormat,
    files::Format,
    message::FromWindow,
    settings::{BEFORE, Change, Settings, Switch},
    shortcut::{Keeper, Purpose, Shortcut, Then},
    snippets::{Edit, Snippet, SnippetFile},
    update::{Stage, Version, Wish},
    words,
};
use crate::platform::permission::Permission;

fn open(cx: &mut TestAppContext) -> (Entity<SettingsWindow>, Rc<StandIn>, &mut VisualTestContext) {
    cx.update(keys::bind);
    let outside = StandIn::new();
    let shared: Shared = outside.clone();
    let (view, cx) =
        cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.simulate_resize(size(px(720.0), px(900.0)));
    cx.run_until_parked();
    (view, outside, cx)
}

/// Presses a control by its name for screen readers, with the keyboard if Tab reaches it.
fn click(cx: &mut VisualTestContext, name: &'static str) {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    let label = format!("\"label\": \"{name}\"");
    let nodes = || tree.split("\"accesskit_id\"").skip(1);
    if nodes().any(|node| node.contains(&label) && stand_in::is_choice(node)) {
        let at = cx.debug_bounds(name).unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        return;
    }
    // The order of the tree is the order of Tab.
    let position = nodes()
        .filter(|node| stand_in::is_tab_stop(node))
        .position(|node| node.contains(&label));
    let position = position.unwrap_or_else(|| panic!("there is no control named {name}"));
    cx.update(|window, cx| {
        window.blur(cx);
        for _ in 0..=position {
            window.focus_next(cx);
        }
    });
    cx.run_until_parked();
    stand_in::press(cx, "enter");
}

/// What a screen reader finds.
fn shown(cx: &mut VisualTestContext) -> String {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    tree.unwrap()
}

fn saved(outside: &StandIn) -> Settings {
    outside.settings_file().load().settings
}

#[gpui::test]
fn each_change_is_saved_at_once(cx: &mut TestAppContext) {
    let (_, outside, cx) = open(cx);
    click(cx, "Screenshots");
    click(cx, "Highlight windows");
    assert!(!saved(&outside).highlight_windows);
    click(cx, "Show the magnifier");
    assert!(!saved(&outside).magnifier);
    let mut switches = 10;
    for (page, name, is_on) in [
        (
            "Screenshots",
            "Include the mouse pointer",
            (|s| s.pointer) as fn(&Settings) -> bool,
        ),
        ("Screenshots", "Show the buttons as icons", |s| {
            s.icon_buttons
        }),
        ("Screenshots", "Copy and save at once", |s| {
            s.then == Then::Both
        }),
        ("Screenshots", "Wait 5 seconds", |s| s.delay == 5),
        ("Recording", "Record the computer's sound", |s| {
            s.record_sound
        }),
        ("Recording", "Record the microphone", |s| {
            s.record_microphone
        }),
        ("Recording", "Show the mouse pointer", |s| !s.record_pointer),
        ("General", "Keep a log of times and sizes", |s| s.log),
        ("Saving", "Play a sound", |s| s.sounds),
        ("Saving", "Say when it is done", |s| !s.confirmations),
    ] {
        click(cx, page);
        click(cx, name);
        assert!(is_on(&saved(&outside)), "{name}");
    }
    if cfg!(target_os = "macos") {
        click(cx, "General");
        click(cx, "Show in the Dock");
        assert!(saved(&outside).dock_icon);
        click(cx, "Saving");
        switches += 1;
    }
    // One for each switch.
    let sent = outside.sent.borrow().clone();
    assert_eq!(sent, vec![FromWindow::SettingsChanged; switches]);
    *outside.command.borrow_mut() = Some("upload \"$1\"".into());
    click(cx, "Set a command");
    assert_eq!(saved(&outside).command.as_deref(), Some("upload \"$1\""));
    click(cx, "Remove the command");
    assert_eq!(saved(&outside).command, None);
    click(cx, "JPEG");
    assert_eq!(saved(&outside).format, Format::Jpeg);
    click(cx, "Lower quality");
    assert_eq!(saved(&outside).jpeg_quality, 85);
    click(cx, "Higher quality");
    click(cx, "Higher quality");
    assert_eq!(saved(&outside).jpeg_quality, 95);
    click(cx, "General");
    click(cx, "Open the settings file");
    assert_eq!(*outside.requests.borrow(), 1);
    click(cx, "Start at login");
    assert!(*outside.at_login.borrow());
    click(cx, "Saving");

    click(cx, "Always use a folder…");
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| Some(vec![std::env::temp_dir()]));
    cx.run_until_parked();
    assert_eq!(saved(&outside).folder, Some(std::env::temp_dir()));
    click(cx, "Ask where to save");
    assert_eq!(saved(&outside).folder, None);
}

/// Every mix of tools that are on and off.
const MIXES: [(bool, bool); 4] = [(true, true), (true, false), (false, true), (false, false)];

/// A stand-in whose settings say which tools are on.
fn with_tools((screenshots, recording): (bool, bool)) -> Rc<StandIn> {
    let outside = StandIn::new();
    let file = outside.settings_file();
    for (tool, on) in [
        (Switch::Screenshots, screenshots),
        (Switch::Recording, recording),
    ] {
        file.save(&Change::Switch(tool, on)).unwrap();
    }
    outside
}

/// Which of these a screen reader finds as the name of something.
fn named<'a>(tree: &str, names: &[&'a str]) -> Vec<&'a str> {
    let has = |name: &&&str| {
        ["label", "value"]
            .iter()
            .any(|key| tree.contains(&format!("\"{key}\": \"{name}\"")))
    };
    names.iter().filter(has).copied().collect()
}

#[gpui::test]
fn only_tools_that_are_on_have_pages(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    const PAGES: [&str; 6] = [
        "Tools",
        "Recording",
        "Screenshots",
        "Shortcuts",
        "Saving",
        "General",
    ];
    for mix in MIXES {
        let (screenshots, recording) = mix;
        let outside = with_tools(mix);
        let shared: Shared = outside.clone();
        let (view, cx) =
            cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
        cx.simulate_resize(size(px(720.0), px(900.0)));
        // The switches keep the names of the tools on this page, so look from another one.
        click(cx, "General");
        let tree = shown(cx);
        let any = screenshots || recording;
        let expected = PAGES.into_iter().filter(|page| match *page {
            "Screenshots" => screenshots,
            "Recording" => recording,
            "Shortcuts" | "Saving" => any,
            _ => true,
        });
        assert_eq!(named(&tree, &PAGES), expected.collect::<Vec<_>>());
        assert!(any || !tree.contains("ermission"), "{mix:?}");
        if any {
            click(cx, "Shortcuts");
            let rows = named(
                &shown(cx),
                &["Change the shortcut", "Change the record shortcut"],
            );
            assert_eq!(
                rows.len(),
                usize::from(screenshots) + usize::from(recording)
            );
            click(cx, "Saving");
            let rows = named(&shown(cx), &["PNG", "Set a command", "Ask where to save"]);
            assert_eq!(rows.len(), if screenshots { 3 } else { 1 }, "{mix:?}");
        }
        if recording {
            click(cx, "Recording");
            let tree = shown(cx);
            assert!(tree.contains("Record the microphone"));
            // Somewhere it has to be.
            assert_eq!(tree.contains("Show the magnifier"), !screenshots);
            assert_eq!(tree.contains("During a capture"), screenshots);
        }
        hear(&view, ToWindow::ShowTools, cx);
        assert!(shown(cx).contains("Its settings are kept"));
        check_controls(cx, 4);
    }
}

#[gpui::test]
fn the_color_picker_works_without_the_others(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let outside = with_tools((false, false));
    let on = Change::Switch(Switch::ColorPicker, true);
    outside.settings_file().save(&on).unwrap();
    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.simulate_resize(size(px(720.0), px(900.0)));
    click(cx, "Color Picker");
    let tree = shown(cx);
    assert!(tree.contains("Blue is #0000FF"));
    assert!(tree.contains("Say when it is done"));
    assert!(!tree.contains("During a capture"));
    assert_eq!(named(&tree, &["Saving", "Shortcuts"]), ["Shortcuts"]);
    check_controls(cx, 6);
    check_texts(cx, "the color picker");
    click(cx, "HSL");
    assert_eq!(saved(&outside).color_format, ColorFormat::Hsl);
    assert!(shown(cx).contains("Blue is hsl(240, 100%, 50%)"));
    click(cx, "Shortcuts");
    click(cx, "Change the color shortcut");
    cx.simulate_keystrokes("cmd-shift-k");
    cx.run_until_parked();
    let asked = outside.sent.borrow().last().cloned();
    let keys = "cmd+shift+k".parse().unwrap();
    assert_eq!(asked, Some(FromWindow::TryShortcut(Purpose::Color, keys)));

    let shared: Shared = outside.clone();
    let open = |shared, cx: &mut TestAppContext| {
        let build = |window: &mut Window, cx: &mut Context<SettingsWindow>| {
            SettingsWindow::new(shared, true, window, cx)
        };
        let (_, cx) = cx.add_window_view(build);
        shown(cx)
    };
    // The list shows the keys that a tool has.
    let keys = Change::Shortcut(Purpose::Color, Some(keys));
    assert!(!open(shared, cx).contains(&Shortcut::default().symbols()));
    outside.settings_file().save(&keys).unwrap();
    let shared: Shared = outside.clone();
    let keys = "cmd+shift+k".parse::<Shortcut>().unwrap().symbols();
    assert!(open(shared, cx).contains(&keys));
}

#[gpui::test]
fn copying_text_works_without_the_others(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let outside = with_tools((false, false));
    let on = Change::Switch(Switch::CopyText, true);
    outside.settings_file().save(&on).unwrap();
    let missing = "boomrust reads text with a program that is not installed.";
    for problem in [None, Some(missing)] {
        *outside.text_problem.borrow_mut() = problem;
        let shared: Shared = outside.clone();
        let (_, cx) =
            cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
        cx.simulate_resize(size(px(720.0), px(900.0)));
        click(cx, "Copy Text");
        let tree = shown(cx);
        assert!(tree.contains("If there is a QR code"));
        assert!(tree.contains("Say when it is done"));
        assert_eq!(tree.contains(missing), problem.is_some());
        check_controls(cx, 5);
        check_texts(cx, "copying text");
    }
}

#[gpui::test]
fn settings_are_taken_to_another_computer(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let from = with_tools((true, false));
    let file = from.settings_file();
    file.save(&Change::Switch(Switch::Timer, true)).unwrap();
    file.save(&Change::Command(Some("secret".into()))).unwrap();
    let snippet = Snippet::new("Greeting", "Hello");
    let snippets = SnippetFile::beside(file.path());
    snippets.save(&Edit::Add(snippet.clone())).unwrap();
    let moved = from.folder.path().join("moved.toml");

    let shared: Shared = from.clone();
    let (_, cx) = cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.simulate_resize(size(px(720.0), px(900.0)));
    click(cx, "General");
    click(cx, "Save settings and snippets to a file");
    cx.simulate_new_path_selection(|_| Some(moved.clone()));
    cx.run_until_parked();
    assert!(shown(cx).contains("Saved, without your folder"));
    check_texts(cx, "a saved file");

    let to = with_tools((false, true));
    let file = to.settings_file();
    file.save(&Change::Command(Some("own".into()))).unwrap();
    let old = fs::read_to_string(file.path()).unwrap();
    let shared: Shared = to.clone();
    let (_, cx) = cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.simulate_resize(size(px(720.0), px(900.0)));
    click(cx, "General");
    let load = |cx: &mut VisualTestContext, path: &Path| {
        click(cx, "Load settings and snippets from a file");
        cx.simulate_path_prompt_response(|_| Some(vec![path.into()]));
        cx.run_until_parked();
    };
    load(cx, file.path());
    assert!(!cx.has_pending_prompt());
    assert!(shown(cx).contains("This is not a file with settings"));
    load(cx, &moved);
    let (_, detail) = cx.pending_prompt().unwrap();
    assert!(detail.contains("1 snippet is added"), "{detail}");
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(fs::read_to_string(file.path()).unwrap(), old);

    load(cx, &moved);
    cx.simulate_prompt_answer("Use Them");
    cx.run_until_parked();
    assert!(shown(cx).contains("Loaded. boomrust uses them now."));
    let new = saved(&to);
    assert!(new.timer && new.screenshots && !new.recording);
    assert_eq!(new.command.as_deref(), Some("own"));
    assert_eq!(SnippetFile::beside(file.path()).load(), Ok(vec![snippet]));
    let before = file.path().with_file_name(BEFORE);
    assert_eq!(fs::read_to_string(before).unwrap(), old);
    assert!(to.sent.borrow().contains(&FromWindow::SettingsChanged));
    // Its page is there at once.
    click(cx, "Timer");
    // The same file again adds nothing.
    click(cx, "General");
    load(cx, &moved);
    assert!(!cx.pending_prompt().unwrap().1.contains("added"));
}

#[gpui::test]
fn keeping_awake_needs_no_screen(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let outside = with_tools((false, false));
    let on = Change::Switch(Switch::KeepAwake, true);
    outside.settings_file().save(&on).unwrap();
    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.simulate_resize(size(px(720.0), px(900.0)));
    click(cx, "Keep Awake");
    let tree = shown(cx);
    assert!(tree.contains("It also ends when you quit"));
    assert!(named(&tree, &["Saving", "Shortcuts"]).is_empty());
    check_controls(cx, 7);
    check_texts(cx, "keeping awake");
    click(cx, "Later");
    click(cx, "Later");
    assert_eq!(saved(&outside).awake_until.to_string(), "19:00");
    click(cx, "Earlier");
    assert!(shown(cx).contains("Until 18:30"));
    click(cx, "Let the display turn off");
    assert!(saved(&outside).display_sleeps);

    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
    cx.simulate_resize(size(px(welcome::WIDTH), px(900.0)));
    let tree = shown(cx);
    assert!(!tree.contains("see the screen"));
}

#[gpui::test]
fn the_clipboard_history_says_how_much_it_keeps(cx: &mut TestAppContext) {
    let outside = with_tools((false, false));
    let on = Change::Switch(Switch::ClipboardHistory, true);
    outside.settings_file().save(&on).unwrap();
    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.simulate_resize(size(px(720.0), px(900.0)));
    click(cx, "Clipboard History");
    click(cx, "500 MB");
    click(cx, "1 day");
    let settings = saved(&outside);
    assert_eq!((settings.history_disk, settings.history_days), (500, 1));
    assert_eq!(settings.history_entries, 200);
    let told = outside.sent.borrow();
    assert_eq!(
        *told,
        [FromWindow::SettingsChanged, FromWindow::SettingsChanged]
    );
}

#[gpui::test]
fn a_tool_that_can_not_work_here_has_no_switch(cx: &mut TestAppContext) {
    let (_, outside, cx) = open(cx);
    *outside.tool_problem.borrow_mut() = Some((Switch::ClipboardHistory, "Not possible here"));
    click(cx, "Tools");
    let tree = shown(cx);
    assert!(tree.contains("Not possible here"));
    assert!(cx.debug_bounds("switch Clipboard History").is_none());
    assert!(cx.debug_bounds("switch Keep Awake").is_some());
}

#[gpui::test]
fn the_history_is_kept_only_where_a_key_is_safe(cx: &mut TestAppContext) {
    let outside = with_tools((false, false));
    let on = Change::Switch(Switch::ClipboardHistory, true);
    outside.settings_file().save(&on).unwrap();
    let shared: Shared = outside.clone();
    let (view, cx) =
        cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.simulate_resize(size(px(720.0), px(900.0)));
    click(cx, "Clipboard History");
    assert!(shown(cx).contains("Everything is forgotten when you quit"));
    click(cx, "Keep after quitting");
    click(cx, "Clean links");
    let settings = saved(&outside);
    assert!(settings.save_history && settings.clean_links);
    assert!(!shown(cx).contains("Everything is forgotten when you quit"));

    *outside.save_history_problem.borrow_mut() = Some("There is no store");
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let tree = shown(cx);
    assert!(tree.contains("There is no store") && tree.contains("Everything is forgotten"));
    assert!(cx.debug_bounds("switch Keep after quitting").is_none());
}

#[gpui::test]
fn tools_are_turned_on_and_off_at_once(cx: &mut TestAppContext) {
    let (view, outside, cx) = open(cx);
    // Something of each tool, which has to stay.
    for change in [
        Change::Switch(Switch::RecordSound, true),
        Change::Shortcut(Purpose::Record, "ctrl+alt+r".parse().ok()),
        Change::Shortcut(Purpose::Copy, "ctrl+alt+c".parse().ok()),
    ] {
        outside.settings_file().save(&change).unwrap();
    }
    hear(&view, ToWindow::ShowTools, cx);
    // All tools can be seen without scrolling.
    cx.simulate_resize(size(px(720.0), px(1400.0)));
    cx.run_until_parked();
    let before = saved(&outside);
    // Both names are pages too, which come first, so press the switches with the mouse.
    let mut press = |name: &'static str| {
        let switch = bounds(cx, name).center();
        cx.simulate_click(switch, Modifiers::default());
        cx.run_until_parked();
    };
    press("switch Recording");
    assert!(!saved(&outside).recording && saved(&outside).screenshots);
    press("switch Screenshots");
    assert!(!saved(&outside).screenshots);
    press("switch Recording");
    press("switch Screenshots");
    assert_eq!(saved(&outside), before);
    let sent = outside.sent.borrow().clone();
    assert_eq!(sent, vec![FromWindow::SettingsChanged; 4]);
}

#[gpui::test]
fn turning_a_tool_off_ends_the_choice_of_its_keys(cx: &mut TestAppContext) {
    let (view, outside, cx) = open(cx);
    click(cx, "Shortcuts");
    click(cx, "Change the record shortcut");
    assert_eq!(step(&view, cx), Step::Listening);
    let off = Change::Switch(Switch::Recording, false);
    outside.settings_file().save(&off).unwrap();
    hear(&view, ToWindow::SettingsChanged, cx);
    assert_eq!(step(&view, cx), Step::Resting);
    let sent = outside.sent.borrow().clone();
    assert_eq!(
        sent,
        [FromWindow::PauseShortcut, FromWindow::ResumeShortcut]
    );
}

#[gpui::test]
fn two_shortcuts_can_not_have_the_same_keys(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let outside = with_tools((true, false));
    // It belongs to a tool that is off, so the system does not know it.
    let record = Change::Shortcut(Purpose::Record, "cmd+shift+k".parse().ok());
    outside.settings_file().save(&record).unwrap();
    let shared: Shared = outside.clone();
    let (view, cx) =
        cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.simulate_resize(size(px(720.0), px(900.0)));
    click(cx, "Shortcuts");
    click(cx, "Change the copy shortcut");
    cx.simulate_keystrokes("cmd-shift-k");
    cx.run_until_parked();
    assert_eq!(step(&view, cx), Step::Listening, "the user can try others");
    assert!(shown(cx).contains("already uses it for “Record”"));
    cx.simulate_keystrokes("cmd-shift-j");
    assert_eq!(
        step(&view, cx),
        Step::Asking("cmd+shift+j".parse().unwrap())
    );
}

#[gpui::test]
fn the_welcome_window_follows_the_tools(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    for mix in MIXES {
        let (screenshots, recording) = mix;
        let outside = with_tools(mix);
        *outside.permission.borrow_mut() = || Permission::Missing;
        let shared: Shared = outside.clone();
        let (_, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
        cx.simulate_resize(size(px(welcome::WIDTH), px(900.0)));
        let tree = shown(cx);
        let any = screenshots || recording;
        for tool in Switch::TOOLS {
            assert!(tree.contains(tool.tool_name()), "{mix:?}: {tool:?}");
        }
        assert_eq!(tree.contains("Change the shortcut"), screenshots, "{mix:?}");
        assert_eq!(tree.contains("Let boomrust see the screen"), any, "{mix:?}");
        assert_eq!(tree.contains("While all tools are off"), !any);
        check_controls(cx, 4);
        check_texts(cx, &format!("{mix:?}"));
        click(cx, "Recording");
        assert_eq!(saved(&outside).recording, !recording);
        assert_eq!(outside.sent.borrow()[..], [FromWindow::SettingsChanged]);
    }
}

#[gpui::test]
fn a_broken_file_is_shown_and_kept(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let outside = StandIn::new();
    let path = outside.settings_file().path().to_owned();
    std::fs::write(&path, "this is = = not toml").unwrap();
    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
    cx.run_until_parked();
    click(cx, "Screenshots");
    click(cx, "Highlight windows");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "this is = = not toml"
    );
    let is_told = ANNOUNCED.with_borrow(|all| {
        let is_it = |(text, urgency): &(String, Urgency)| {
            text.contains("could not be saved") && *urgency == Urgency::AtOnce
        };
        all.iter().any(is_it)
    });
    assert!(is_told);
}

#[gpui::test]
fn a_change_in_the_menu_shows_at_once(cx: &mut TestAppContext) {
    let (view, outside, cx) = open(cx);
    let change = Change::Switch(Switch::Magnifier, false);
    outside.settings_file().save(&change).unwrap();
    hear(&view, ToWindow::SettingsChanged, cx);
    click(cx, "Screenshots");
    // It turns on what the file says is off.
    click(cx, "Show the magnifier");
    assert!(saved(&outside).magnifier);
}

fn step(view: &Entity<SettingsWindow>, cx: &VisualTestContext) -> Step {
    view.read_with(cx, |view, cx| view.shortcut.read(cx).step().clone())
}

fn hear(view: &Entity<SettingsWindow>, message: ToWindow, cx: &mut VisualTestContext) {
    view.update(cx, |view, cx| view.hear(message, cx));
    cx.run_until_parked();
}

#[gpui::test]
fn a_new_shortcut_counts_only_after_it_arrived(cx: &mut TestAppContext) {
    let (view, outside, cx) = open(cx);
    click(cx, "Shortcuts");
    click(cx, "Change the shortcut");
    assert_eq!(step(&view, cx), Step::Listening);
    // Without a modifier it is refused, and the field keeps listening.
    cx.simulate_keystrokes("k");
    assert_eq!(step(&view, cx), Step::Listening);
    // The place on the keyboard counts, not the letter. ⌘W must not close the window.
    *outside.pressed.borrow_mut() = Some("w");
    cx.simulate_keystrokes("cmd-shift-z");
    let new = "cmd+shift+w".parse().unwrap();
    assert_eq!(step(&view, cx), Step::Asking(new));
    hear(&view, ToWindow::ShortcutArrived, cx);
    assert_eq!(step(&view, cx), Step::Asking(new), "it was not ready yet");
    hear(&view, ToWindow::ShortcutReady, cx);
    assert_eq!(saved(&outside).shortcut, Default::default());
    hear(&view, ToWindow::ShortcutArrived, cx);
    assert_eq!(step(&view, cx), Step::Works);
    assert_eq!(saved(&outside).shortcut, new);
    assert_eq!(
        outside.sent.borrow()[..],
        [
            FromWindow::PauseShortcut,
            FromWindow::TryShortcut(Purpose::Choose, new),
            FromWindow::KeepShortcut
        ]
    );
}

#[gpui::test]
fn a_shortcut_that_copies_can_be_set_and_removed(cx: &mut TestAppContext) {
    let (view, outside, cx) = open(cx);
    click(cx, "Shortcuts");
    click(cx, "Change the copy shortcut");
    cx.simulate_keystrokes("cmd-shift-c");
    hear(&view, ToWindow::ShortcutReady, cx);
    hear(&view, ToWindow::ShortcutArrived, cx);
    let new = "cmd+shift+c".parse().ok();
    assert_eq!(saved(&outside).copy_shortcut, new);
    assert_eq!(saved(&outside).shortcut, Default::default());
    // Leaving one half changed for another drops the first.
    click(cx, "Change the save shortcut");
    cx.simulate_keystrokes("cmd-shift-s");
    hear(&view, ToWindow::ShortcutReady, cx);
    click(cx, "Remove the copy shortcut");
    assert_eq!(saved(&outside).save_shortcut, None);
    assert_eq!(step(&view, cx), Step::Resting);
    assert_eq!(saved(&outside).copy_shortcut, None);
    assert_eq!(
        outside.sent.borrow().last(),
        Some(&FromWindow::DropShortcut(Purpose::Copy))
    );
}

#[gpui::test]
fn a_refused_or_cancelled_shortcut_keeps_the_old_one(cx: &mut TestAppContext) {
    let (view, outside, cx) = open(cx);
    click(cx, "Shortcuts");
    click(cx, "Change the shortcut");
    cx.simulate_keystrokes("cmd-k");
    hear(&view, ToWindow::ShortcutRefused("Taken.".into()), cx);
    assert_eq!(step(&view, cx), Step::Resting);
    let error = view.read_with(cx, |view, cx| {
        view.shortcut.read(cx).error().map(str::to_owned)
    });
    assert!(error.unwrap().contains("Taken."));

    click(cx, "Change the shortcut");
    cx.simulate_keystrokes("escape");
    assert_eq!(step(&view, cx), Step::Resting);
    assert_eq!(
        outside.sent.borrow().last(),
        Some(&FromWindow::ResumeShortcut)
    );
    click(cx, "Test the shortcut");
    hear(&view, ToWindow::ShortcutReady, cx);
    click(cx, "Do not change the shortcut");
    assert_eq!(
        outside.sent.borrow().last(),
        Some(&FromWindow::ResumeShortcut)
    );
    assert_eq!(saved(&outside).shortcut, Default::default());
}

#[gpui::test]
fn a_shortcut_that_fails_at_the_start_is_explained(cx: &mut TestAppContext) {
    let (view, _, cx) = open(cx);
    // This opens the page with the shortcuts.
    let failed = ToWindow::ShortcutFailed(Purpose::Choose, "Taken.".into());
    hear(&view, failed, cx);
    let error = view.read_with(cx, |view, cx| {
        view.shortcut.read(cx).error().map(str::to_owned)
    });
    let keys = Settings::default().shortcut.symbols();
    let expected = format!("{keys} does not work now. Taken.");
    assert!(error.unwrap().starts_with(&expected));
    click(cx, "Change the shortcut");
    assert_eq!(step(&view, cx), Step::Listening);
    view.read_with(cx, |view, cx| {
        assert!(view.shortcut.read(cx).error().is_none());
    });
}

#[gpui::test]
fn a_shortcut_of_the_system_is_explained_until_it_is_free(cx: &mut TestAppContext) {
    let shown = |cx: &mut VisualTestContext| {
        cx.simulate_accessibility_activation();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        let tree = cx.update(|window, _| window.debug_a11y_tree_json());
        let keys = Settings::default().shortcut.symbols();
        tree.unwrap()
            .contains(&format!("{} uses {keys} itself", words::SYSTEM))
    };
    cx.update(keys::bind);
    let outside = StandIn::new();
    *outside.used_by_system.borrow_mut() = Some(Settings::default().shortcut);
    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
    cx.simulate_resize(size(px(480.0), px(700.0)));
    cx.run_until_parked();
    let written = std::fs::read_to_string(outside.settings_file().path()).unwrap();
    assert_eq!(written, "", "nobody has chosen anything yet");
    assert!(shown(cx));
    click(cx, "Open Keyboard Settings");
    assert_eq!(*outside.requests.borrow(), 1);

    // The user turns it off there and comes back.
    *outside.used_by_system.borrow_mut() = None;
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    assert!(!shown(cx));
}

#[gpui::test]
fn where_boomrust_has_no_shortcut_it_says_what_to_do(cx: &mut TestAppContext) {
    let tree = |cx: &mut VisualTestContext| {
        cx.simulate_accessibility_activation();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.update(|window, _| window.debug_a11y_tree_json())
            .unwrap()
    };
    cx.update(keys::bind);
    let outside = StandIn::new();
    *outside.keeper.borrow_mut() = Keeper::User;
    *outside.has_no_tray.borrow_mut() = true;
    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
    cx.simulate_resize(size(px(480.0), px(700.0)));
    cx.run_until_parked();
    let shown = tree(cx);
    assert!(shown.contains("boomrust capture") && shown.contains("no place"));
    assert!(shown.contains("Add it in the settings"));
    assert!(!shown.contains("Press these keys") && !shown.contains("click a window"));
    click(cx, "Copy the command");
    assert_eq!(outside.copied_text.borrow()[..], ["boomrust capture"]);

    let outside = StandIn::new();
    *outside.keeper.borrow_mut() = Keeper::Desktop;
    let shared: Shared = outside.clone();
    let (view, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
    cx.run_until_parked();
    assert!(tree(cx).contains("Asking the desktop"));
    let keys = ToWindow::ShortcutIs(Purpose::Choose, Some("Meta+Print".into()));
    view.update(cx, |view, cx| view.hear(keys, cx));
    cx.run_until_parked();
    let shown = tree(cx);
    assert!(shown.contains("Meta+Print") && !shown.contains("Asking the desktop"));
}

#[gpui::test]
fn settings_say_what_wayland_does_not_allow(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    for keeper in [Keeper::Boomrust, Keeper::User] {
        let outside = StandIn::new();
        *outside.keeper.borrow_mut() = keeper;
        let shared: Shared = outside.clone();
        let (_, cx) =
            cx.add_window_view(|window, cx| SettingsWindow::new(shared, false, window, cx));
        cx.simulate_resize(size(px(744.0), px(664.0)));
        click(cx, "Screenshots");
        let shown = cx.update(|window, _| window.debug_a11y_tree_json());
        let shown = shown.unwrap();
        let is_wayland = keeper != Keeper::Boomrust;
        assert_eq!(shown.contains("On Wayland"), is_wayland);
        assert_eq!(shown.contains("Highlight windows"), !is_wayland);
        click(cx, "Recording");
        let shown = cx.update(|window, _| window.debug_a11y_tree_json());
        let shown = shown.unwrap();
        assert_eq!(
            shown.contains("which display boomrust may record"),
            is_wayland
        );
    }
}

/// Windows needs no permission for this.
#[cfg(target_os = "macos")]
#[gpui::test]
fn the_welcome_window_leads_to_the_permission(cx: &mut TestAppContext) {
    use crate::platform::permission::Permission;
    cx.update(keys::bind);
    let outside = StandIn::new();
    *outside.permission.borrow_mut() = || Permission::Missing;
    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
    cx.run_until_parked();
    assert!(outside.settings_file().exists(), "it shows only once");
    click(cx, "Open System Settings");
    assert_eq!(*outside.requests.borrow(), 1);

    // The user comes back from System Settings.
    *outside.permission.borrow_mut() = || Permission::NeedsRestart;
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    click(cx, "Restart boomrust");
    assert_eq!(outside.sent.borrow()[..], [FromWindow::Restart]);
    click(cx, "Done");
    assert!(cx.windows().is_empty());
}

/// Only macOS asks.
#[cfg(target_os = "macos")]
#[gpui::test]
fn turning_on_snap_windows_says_what_it_needs(cx: &mut TestAppContext) {
    let (_, outside, cx) = open(cx);
    *outside.permission_to_move.borrow_mut() = || Permission::Missing;
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.simulate_resize(size(px(720.0), px(1400.0)));
    assert!(!shown(cx).contains("Accessibility"));
    click(cx, "Snap Windows");
    assert!(saved(&outside).snap_windows);
    assert!(shown(cx).contains("needs the Accessibility permission"));
    // Nothing asks before the user has read why.
    assert_eq!(*outside.requests.borrow(), 0);
    click(cx, "Ask macOS");
    assert_eq!(*outside.requests.borrow(), 1);

    *outside.permission_to_move.borrow_mut() = || Permission::Granted;
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    let tree = shown(cx);
    assert!(tree.contains("macOS lets boomrust move windows") && !tree.contains("Ask macOS"));
    click(cx, "Choose Keys");
    let tree = shown(cx);
    for purpose in Purpose::ALL.iter().filter(|one| one.place().is_some()) {
        assert!(tree.contains(purpose.name()), "{purpose:?}");
    }
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn the_answer_of_the_desktop_shows_without_a_click(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let outside = StandIn::new();
    *outside.permission.borrow_mut() = || Permission::Missing;
    let shared: Shared = outside.clone();
    let (view, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
    cx.run_until_parked();
    let needs_help = |cx: &mut VisualTestContext| {
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(2));
        cx.run_until_parked();
        view.read_with(cx, |view, cx| view.permission.read(cx).needs_help())
    };
    click(cx, "Ask now");
    assert_eq!(*outside.requests.borrow(), 1);
    assert!(needs_help(cx));
    *outside.permission.borrow_mut() = || Permission::Granted;
    assert!(!needs_help(cx));
}

#[gpui::test]
fn updates_are_offered_and_never_forced(cx: &mut TestAppContext) {
    let (view, outside, cx) = open(cx);
    let version = Version::parse("9.9.9").unwrap();
    click(cx, "General");
    assert!(
        !saved(&outside).updates,
        "nothing uses the network at first"
    );
    click(cx, "Check for updates");
    assert!(saved(&outside).updates);
    click(cx, "Check Now");
    for (stage, button, text) in [
        (Stage::Looking, "", "Looking for"),
        (Stage::Newest, "Check Now", "the newest version"),
        (Stage::Found(version, true), "Update", "9.9.9 is available"),
        (
            Stage::Found(version, false),
            "Download…",
            "9.9.9 is available",
        ),
        (Stage::Found(version, true), "What's New", "newer version"),
        (Stage::Getting(version, 40), "Cancel", "9.9.9: 40%"),
        (Stage::Ready(version), "", "is ready"),
        (Stage::Failed("No luck.".into()), "Check Now", "No luck."),
    ] {
        hear(&view, ToWindow::Update(stage), cx);
        assert!(shown(cx).contains(text), "{text}");
        if !button.is_empty() {
            click(cx, button);
        }
    }
    let sent = outside.sent.borrow().clone();
    let wishes = [
        Wish::Look,
        Wish::Look,
        Wish::Update,
        Wish::Update,
        Wish::News,
        Wish::Cancel,
        Wish::Look,
    ];
    assert_eq!(sent[0], FromWindow::SettingsChanged);
    assert_eq!(sent[1..], wishes.map(FromWindow::Update));

    // Built without a key, there is nothing to turn on.
    *outside.has_no_updates.borrow_mut() = true;
    hear(&view, ToWindow::Update(Stage::Quiet), cx);
    let shown = shown(cx);
    assert!(shown.contains("Version "));
    assert!(!shown.contains(UPDATES) && !shown.contains("Check Now"));
}

#[gpui::test]
fn the_welcome_window_asks_about_updates(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let outside = StandIn::new();
    let shared: Shared = outside.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
    cx.run_until_parked();
    assert!(!saved(&outside).updates);
    click(cx, "Check for updates");
    assert!(saved(&outside).updates);
    assert_eq!(outside.sent.borrow()[..], [FromWindow::SettingsChanged]);
    click(cx, "Check for updates");
    assert!(!saved(&outside).updates);
}

#[gpui::test]
fn all_controls_have_names_and_can_be_reached(cx: &mut TestAppContext) {
    let (_, _, cx) = open(cx);
    for (page, controls) in [
        ("Tools", 8),
        ("Screenshots", 12),
        ("Recording", 8),
        ("Shortcuts", 11),
        ("Saving", 13),
        ("General", if cfg!(target_os = "macos") { 12 } else { 11 }),
    ] {
        click(cx, page);
        if page == "Saving" {
            click(cx, "JPEG");
        }
        check_controls(cx, controls);
    }
    stand_in::keys(cx, "cmd-w");
    cx.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn tab_scrolls_to_what_it_reaches(cx: &mut TestAppContext) {
    let (view, _, cx) = open(cx);
    click(cx, "Screenshots");
    cx.simulate_resize(size(px(720.0), px(320.0)));
    cx.run_until_parked();
    let scrolled = |cx: &VisualTestContext| view.read_with(cx, |view, _| view.page.scrolled());
    assert_eq!(scrolled(cx), px(0.0));
    // Up the list on the side, and around to the last control.
    for _ in 0..3 {
        stand_in::press(cx, "shift-tab");
    }
    let bottom = scrolled(cx);
    assert!(bottom > px(200.0), "{bottom:?}");
    // Back to the list on the side, and on to the first choice.
    for _ in 0..8 {
        stand_in::press(cx, "tab");
    }
    let top = scrolled(cx);
    assert!(top < bottom, "{top:?} {bottom:?}");
    click(cx, "Shortcuts");
    assert_eq!(scrolled(cx), px(0.0), "another page starts at its top");
}

#[gpui::test]
fn the_mouse_works_too(cx: &mut TestAppContext) {
    let (_, outside, cx) = open(cx);
    click(cx, "Screenshots");
    // Look for the switch by clicking down the page, under the title bar.
    let mut y = 60.0;
    while saved(&outside).highlight_windows && y < 600.0 {
        cx.simulate_click(gpui::point(px(230.0), px(y)), Modifiers::default());
        cx.run_until_parked();
        y += 8.0;
    }
    assert!(!saved(&outside).highlight_windows);
}

#[gpui::test]
fn arrow_keys_go_through_choices(cx: &mut TestAppContext) {
    let (_, outside, cx) = open(cx);
    click(cx, "Screenshots");
    // The first control after the pages.
    for _ in 0..4 {
        cx.simulate_keystrokes("tab");
    }
    for (key, then) in [
        ("right", Then::Copy),
        ("left", Then::Choose),
        ("left", Then::Both),
        ("down", Then::Choose),
    ] {
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert_eq!(saved(&outside).then, then, "{key}");
    }
}

/// Bounds of something with this name for tests.
fn bounds(cx: &mut VisualTestContext, name: &'static str) -> gpui::Bounds<gpui::Pixels> {
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("there is no {name}"))
}

#[gpui::test]
fn a_question_fits_and_listens_to_the_keyboard(cx: &mut TestAppContext) {
    let (_, _, cx) = open(cx);
    cx.update(|_, cx| cx.set_prompt_builder(question::ask));
    const TEXT: &str =
        "They are lost if you close the window without saving or copying the picture.";
    let ask = |cx: &mut VisualTestContext| {
        let answer = cx.update(|window, cx| {
            window.prompt(
                gpui::PromptLevel::Warning,
                "Save your changes?",
                Some(
                    "They are lost if you close the window without saving or copying the picture.",
                ),
                &[
                    gpui::PromptButton::ok("Save"),
                    gpui::PromptButton::new("Don't Save"),
                    gpui::PromptButton::cancel("Cancel"),
                ],
                cx,
            )
        });
        cx.run_until_parked();
        assert!(cx.update(|window, _| window.has_active_prompt()));
        answer
    };
    for (keys, answer) in [
        (&["enter"][..], 0),
        (&["escape"], 2),
        (&["tab", "enter"], 0),
        (&["tab", "tab", "enter"], 1),
        (&["shift-tab", "enter"], 2),
    ] {
        let mut answered = ask(cx);
        for key in keys {
            stand_in::press(cx, key);
        }
        assert_eq!(answered.try_recv(), Ok(Some(answer)), "{keys:?}");
        assert!(!cx.update(|window, _| window.has_active_prompt()));
    }
    let mut answered = ask(cx);
    let at = bounds(cx, "Don't Save").center();
    cx.simulate_click(at, Modifiers::default());
    assert_eq!(answered.try_recv(), Ok(Some(1)));

    // The smallest window.
    cx.simulate_resize(size(px(welcome::WIDTH), px(320.0)));
    let _answer = ask(cx);
    let card = bounds(cx, "question");
    let text = controls::text_name(TEXT).leak();
    for part in [text, "Save", "Don't Save", "Cancel"] {
        let part = bounds(cx, part);
        assert!(card.contains(&part.origin) && card.contains(&part.bottom_right()));
    }
    let line = cx.update(|window, _| window.line_height());
    assert!(bounds(cx, text).size.height > line);
}

/// Checks that every text wraps before the edge, and returns how many there are.
fn check_texts(cx: &mut VisualTestContext, state: &str) -> usize {
    cx.simulate_accessibility_activation();
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let tree = cx.update(|window, _| window.debug_a11y_tree_json());
    let tree: Vec<String> = tree.unwrap().lines().map(str::to_owned).collect();
    let labels = tree.iter().filter_map(|line| {
        let line = line.trim();
        let label = line.strip_prefix("\"label\": \"");
        let label = label.or_else(|| line.strip_prefix("\"value\": \""))?;
        Some(label.trim_end_matches(',').trim_end_matches('"').to_owned())
    });
    let edge = cx.update(|window, _| window.viewport_size().width);
    let mut count = 0;
    for label in labels {
        let name = controls::text_name(&label).leak();
        if let Some(text) = cx.debug_bounds(name) {
            count += 1;
            assert!(text.right() <= edge, "{state}: “{label}” is cut off");
        }
    }
    count
}

#[gpui::test]
fn no_text_is_cut_off(cx: &mut TestAppContext) {
    let (_, _, settings) = open(cx);
    for page in [
        "Tools",
        "Screenshots",
        "Recording",
        "Shortcuts",
        "Saving",
        "General",
    ] {
        click(settings, page);
        assert!(check_texts(settings, page) > 0);
    }
    for keeper in [Keeper::Boomrust, Keeper::Desktop, Keeper::User] {
        for permission in [
            (|| Permission::Missing) as fn() -> Permission,
            || Permission::NeedsRestart,
            || Permission::Granted,
        ] {
            let outside = StandIn::new();
            *outside.keeper.borrow_mut() = keeper;
            *outside.has_no_tray.borrow_mut() = true;
            *outside.permission.borrow_mut() = permission;
            let shared: Shared = outside.clone();
            let (_, cx) = cx.add_window_view(|window, cx| Welcome::new(shared, window, cx));
            // Narrower than it opens, because some fonts are wider than others.
            cx.simulate_resize(size(px(400.0), px(900.0)));
            cx.run_until_parked();
            assert!(check_texts(cx, &format!("{keeper:?}, {:?}", permission())) > 1);
        }
    }
}

#[gpui::test]
async fn the_welcome_window_fits_what_it_shows(cx: &mut TestAppContext) {
    cx.update(keys::bind);
    let empty = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        for _ in 0..3 {
            // The stand-in for a window tells nobody that it was resized.
            cx.update(|window, cx| window.bounds_changed(cx));
            cx.run_until_parked();
        }
        let height = cx.update(|window, _| window.viewport_size().height);
        height - cx.debug_bounds("Done").unwrap().bottom()
    };
    for (no_tray, no_updates) in [(false, false), (true, false), (false, true), (true, true)] {
        let outside = StandIn::new();
        *outside.has_no_tray.borrow_mut() = no_tray;
        *outside.has_no_updates.borrow_mut() = no_updates;
        *outside.permission.borrow_mut() = || Permission::Missing;
        // With their shortcut, it would be higher than the screen of this test.
        let off = Change::Switch(Switch::Screenshots, false);
        outside.settings_file().save(&off).unwrap();
        let shared: Shared = outside.clone();
        let opens = welcome::height(&shared);
        let bounds = Bounds::new(point(px(0.0), px(0.0)), size(px(welcome::WIDTH), px(opens)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let window = cx.update(|cx| {
            let build =
                |window: &mut Window, cx: &mut App| cx.new(|cx| Welcome::new(shared, window, cx));
            cx.open_window(options, build)
        });
        let window = window.await.unwrap();
        let view = window.root(cx).unwrap();
        let cx = &mut VisualTestContext::from_window(window.into(), cx);
        let around = px(24.0)..px(26.0);
        assert!(around.contains(&empty(cx)), "{:?}", empty(cx));
        let asks = cx.update(|window, _| window.viewport_size().height);

        *outside.permission.borrow_mut() = || Permission::Granted;
        cx.deactivate_window();
        cx.update(|window, _| window.activate_window());
        assert!(around.contains(&empty(cx)), "{:?}", empty(cx));
        let ready = cx.update(|window, _| window.viewport_size().height);
        assert!(ready < asks);

        // A desktop that answers late with a size from before is told again, but not forever.
        for (wide, late) in [
            (welcome::WIDTH, asks),
            (welcome::WIDTH, px(opens)),
            (welcome::WIDTH + 24.0, px(opens) + px(24.0)),
            (welcome::WIDTH, asks),
            (welcome::WIDTH, ready + px(1.0)),
        ] {
            cx.simulate_resize(size(px(wide), late));
            assert!(around.contains(&empty(cx)), "{:?}", empty(cx));
        }
        cx.executor()
            .advance_clock(std::time::Duration::from_secs(2));
        cx.simulate_resize(size(px(welcome::WIDTH), asks));
        empty(cx);
        assert_eq!(cx.update(|window, _| window.viewport_size().height), asks);

        // On a low window, the button is still in sight.
        cx.simulate_resize(size(px(welcome::WIDTH), px(400.0)));
        assert!(around.contains(&empty(cx)), "{:?}", empty(cx));

        // From then on it is as large as the user makes it.
        cx.simulate_resize(size(px(600.0), px(800.0)));
        view.update(cx, |_, cx| cx.notify());
        empty(cx);
        let now = cx.update(|window, _| window.viewport_size());
        assert_eq!(now, size(px(600.0), px(800.0)));
    }
}

/// A button that goes away takes the focus with it.
#[gpui::test]
fn the_keyboard_works_after_a_button_is_gone(cx: &mut TestAppContext) {
    let (_, outside, cx) = open(cx);
    *outside.command.borrow_mut() = Some("upload".into());
    click(cx, "Saving");
    click(cx, "Set a command");
    click(cx, "Remove the command");
    assert_eq!(saved(&outside).command, None);
    stand_in::keys(cx, "cmd-w");
    assert!(cx.windows().is_empty());
}

#[test]
fn tools_are_in_the_order_of_the_alphabet() {
    assert!(Switch::TOOLS.map(Switch::tool_name).is_sorted());
}
