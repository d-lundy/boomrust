use std::rc::Rc;

use gpui::{Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::{
    core::{
        settings::Change,
        shortcut::{Purpose, Then},
        update::Version,
    },
    ui::{
        keys::bind,
        outside::Outside,
        permission_field::ASK,
        stand_in::{StandIn, check_controls, keys},
    },
};

type Opened<'a> = (Entity<Hub>, Rc<StandIn>, &'a mut VisualTestContext);

fn open<'a>(tools: &[Switch], cx: &'a mut TestAppContext) -> Opened<'a> {
    let outside = StandIn::new();
    for tool in tools {
        outside
            .settings_file()
            .save(&Change::Switch(*tool, true))
            .unwrap();
    }
    open_for(outside, false, cx)
}

/// What somebody new gets to see, with the settings that the menu bar process has made.
fn open_first<'a>(change: impl Fn(&StandIn), cx: &'a mut TestAppContext) -> Opened<'a> {
    let outside = StandIn::new();
    change(&outside);
    let can = |tool| outside.tool_problem(tool).is_none();
    outside.settings_file().begin(can).unwrap();
    open_for(outside, true, cx)
}

fn open_for(outside: Rc<StandIn>, is_new: bool, cx: &mut TestAppContext) -> Opened<'_> {
    cx.update(bind);
    let hub = cx.new(|_| Hub::new(outside.clone(), is_new));
    let shared = hub.clone();
    let (_, cx) = cx.add_window_view(|window, cx| MainWindow::new(shared, window, cx));
    cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
    cx.run_until_parked();
    (hub, outside, cx)
}

fn click(cx: &mut VisualTestContext, name: &'static str) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
    cx.simulate_click(at.center(), Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn only_areas_with_a_tool_are_there(cx: &mut TestAppContext) {
    let (hub, _, cx) = open(&[], cx);
    for name in ["Home", "Captures", "Settings", "Capture", "Record"] {
        assert!(cx.debug_bounds(name).is_some(), "{name}");
    }
    for name in ["Colors", "Clipboard", "Files", "Windows", "System", "Draw"] {
        assert!(cx.debug_bounds(name).is_none(), "{name}");
    }
    check_controls(cx, 6);
    // Its keys do nothing either.
    keys(cx, "cmd-3");
    hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Home));
    keys(cx, "cmd-2");
    hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Captures));
}

#[gpui::test]
fn every_area_can_be_opened_and_used(cx: &mut TestAppContext) {
    let (hub, outside, cx) = open(&Switch::TOOLS, cx);
    for area in Area::ALL {
        click(cx, area.name());
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, area));
        check_controls(cx, 9);
    }
    click(cx, "Settings");
    hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Settings));
    check_controls(cx, 19);
    assert!(outside.sent.borrow().is_empty());
    assert_eq!(cx.windows().len(), 1);
}

#[gpui::test]
fn settings_and_areas_follow_each_other(cx: &mut TestAppContext) {
    let (hub, outside, cx) = open(&[], cx);
    click(cx, "Settings");
    click(cx, "switch Files");
    // The new area is there at once.
    click(cx, "Files");
    hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Files));
    click(cx, "Settings");
    click(cx, "switch Files");
    assert!(cx.debug_bounds("Files").is_none());
    let changed = [FromWindow::SettingsChanged, FromWindow::SettingsChanged];
    assert_eq!(*outside.sent.borrow(), changed);

    // What happens elsewhere shows here.
    let on = Change::Switch(Switch::ColorPicker, true);
    outside.settings_file().save(&on).unwrap();
    hear(&hub, News::Message(ToWindow::SettingsChanged), cx);
    assert!(cx.debug_bounds("Copy colors as").is_some());
}

#[gpui::test]
fn going_elsewhere_ends_the_choice_of_keys(cx: &mut TestAppContext) {
    let (_, outside, cx) = open(&[], cx);
    click(cx, "Settings");
    click(cx, "Shortcuts");
    click(cx, "Change the copy shortcut");
    click(cx, "Home");
    // Then ⌘K is for the search again, and not one that boomrust would take.
    keys(cx, "cmd-k");
    let sent = [FromWindow::PauseShortcut, FromWindow::ResumeShortcut];
    assert_eq!(*outside.sent.borrow(), sent);
}

#[gpui::test]
fn a_shortcut_that_fails_opens_its_page(cx: &mut TestAppContext) {
    let (hub, _, cx) = open(&[], cx);
    let failed = ToWindow::ShortcutFailed(Purpose::Choose, "Taken.".into());
    hear(&hub, News::Message(failed), cx);
    hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Settings));
    assert!(cx.debug_bounds("Change the shortcut").is_some());
}

#[gpui::test]
fn a_newer_version_is_shown_in_settings(cx: &mut TestAppContext) {
    let (hub, _, cx) = open(&[], cx);
    let version = Version::parse("9.9.9").unwrap();
    let found = ToWindow::Update(Stage::Found(version, true));
    hear(&hub, News::Message(found), cx);
    click(cx, "Settings");
    click(cx, "General");
    assert!(sees(cx, "boomrust 9.9.9 is available."));
    // Elsewhere, one has to hear why it did not work.
    click(cx, "Home");
    let failed = ToWindow::Update(Stage::Failed("No luck.".into()));
    hear(&hub, News::Message(failed), cx);
    assert!(sees(cx, "No luck."));
}

/// A button that goes away takes the focus with it.
#[gpui::test]
fn the_keyboard_works_after_a_button_is_gone(cx: &mut TestAppContext) {
    let (_, _, cx) = open(&[Switch::ClipboardHistory], cx);
    click(cx, "Settings");
    click(cx, "More");
    click(cx, "Home");
    keys(cx, "cmd-w");
    assert!(cx.windows().is_empty());
}

mod first {
    use super::*;

    const CARDS: [&str; 3] = [
        "Capture the screen",
        "Find what you copied",
        "Arrange your windows",
    ];

    #[gpui::test]
    fn somebody_new_is_asked_what_to_do(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open_first(|_| {}, cx);
        for name in Area::ALL.map(Area::name).iter().chain(&CARDS) {
            assert!(cx.debug_bounds(name).is_some(), "{name}");
        }
        // Nothing listens, and nothing uses the network.
        let settings = outside.settings_file().load().settings;
        assert!(!settings.clipboard_history && !settings.updates);
        // Seven areas, Settings, the search, three cards and the updates.
        check_controls(cx, 13);
        click(cx, "switch Check for updates");
        assert!(outside.settings_file().load().settings.updates);
        outside.sent.take();

        // A try, and then Home has what came of it.
        click(cx, CARDS[0]);
        let sent = [FromWindow::Do(Request::Capture(Then::Choose))];
        assert_eq!(*outside.sent.borrow(), sent);
        hub.read_with(cx, |hub, _| assert!(!hub.is_new));
    }

    /// The window has to stay for the question, because GNOME shows it above that.
    #[gpui::test]
    fn a_capture_asks_for_the_permission_first(cx: &mut TestAppContext) {
        use crate::platform::permission::Permission;
        let missing = |outside: &StandIn| {
            *outside.permission.borrow_mut() = || Permission::Missing;
        };
        let (_, outside, cx) = open_first(missing, cx);
        // Not before it is needed.
        assert!(cx.debug_bounds(ASK).is_none());
        click(cx, CARDS[0]);
        assert!(outside.sent.borrow().is_empty());
        click(cx, ASK);
        assert_eq!(*outside.requests.borrow(), 1);

        *outside.permission.borrow_mut() = || Permission::Granted;
        cx.deactivate_window();
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        assert!(sees(cx, "boomrust can see your screen."));
        click(cx, CARDS[0]);
        let sent = [FromWindow::Do(Request::Capture(Then::Choose))];
        assert_eq!(*outside.sent.borrow(), sent);
    }

    #[gpui::test]
    fn remembering_copies_is_turned_on_and_shown(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open_first(|_| {}, cx);
        click(cx, CARDS[1]);
        assert!(outside.settings_file().load().settings.clipboard_history);
        assert_eq!(*outside.sent.borrow(), [FromWindow::SettingsChanged]);
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Clipboard));
        click(cx, "Home");
        assert!(cx.debug_bounds(CARDS[1]).is_none(), "it asks only once");
    }

    #[gpui::test]
    fn the_keys_for_windows_are_in_sight(cx: &mut TestAppContext) {
        let (hub, _, cx) = open_first(|_| {}, cx);
        click(cx, CARDS[2]);
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Settings));
        let place = cx.debug_bounds("Change Snap to the left half");
        let window = cx.update(|window, _| window.viewport_size());
        let place = place.expect("the keys for the left half");
        assert!(
            place.top() > px(0.0) && place.bottom() < window.height,
            "{place:?}"
        );
    }

    #[gpui::test]
    fn what_can_not_work_here_is_not_offered(cx: &mut TestAppContext) {
        let change = |outside: &StandIn| {
            *outside.tool_problem.borrow_mut() = Some((Switch::SnapWindows, "Not possible here"));
            *outside.has_no_tray.borrow_mut() = true;
            *outside.has_no_updates.borrow_mut() = true;
        };
        let (_, outside, cx) = open_first(change, cx);
        assert!(!outside.settings_file().load().settings.snap_windows);
        assert!(cx.debug_bounds(CARDS[2]).is_none());
        assert!(cx.debug_bounds("switch Check for updates").is_none());
        assert!(sees(
            cx,
            "This desktop has no place for boomrust's icon. Open boomrust again to get back to this \
             window."
        ));
        click(cx, "Pick a color");
        let sent = [FromWindow::Do(Request::Capture(Then::Color))];
        assert_eq!(*outside.sent.borrow(), sent);
    }

    #[gpui::test]
    fn all_of_it_can_be_reached_in_a_small_window(cx: &mut TestAppContext) {
        let change = |outside: &StandIn| *outside.has_no_tray.borrow_mut() = true;
        let (_, _, cx) = open_first(change, cx);
        cx.simulate_resize(size(px(LEAST.0), px(LEAST.1)));
        check_controls(cx, 13);
        for card in CARDS {
            let card = cx.debug_bounds(card).unwrap();
            assert!(
                card.right() < px(LEAST.0) && card.top() > px(BAR),
                "{card:?}"
            );
        }
    }
}

#[gpui::test]
fn recent_captures_are_among_the_captures(cx: &mut TestAppContext) {
    use crate::core::history::{Content, Kept};

    let (hub, _, cx) = open(&[], cx);
    hear(&hub, News::Message(ToWindow::Show(Request::Recent)), cx);
    hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Captures));
    // Without them, one hears why there are only the saved ones.
    let why = "To find captures here that you did not save, turn on Keep recent captures in Settings, under \
               Captures.";
    assert!(sees(cx, why));
    let (hub, _, cx) = open(&[Switch::RecentCaptures], cx);
    hear(&hub, News::Message(ToWindow::Show(Request::Recent)), cx);
    hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Captures));
    assert!(!sees(cx, why));
    // The list can arrive later, and the keys work then too.
    let entry = |id| Entry {
        id,
        time: id * 100,
        is_pinned: false,
        content: Content::Picture(Kept {
            width: 8,
            height: 6,
            size: 1,
            mark: id,
        }),
    };
    let news = News::History(
        Source::Recent,
        Key::new().unwrap(),
        vec![entry(2), entry(1)],
    );
    hear(&hub, news, cx);
    keys(cx, "right");
    let chosen = hub.read_with(cx, |hub, _| hub.chosen.as_ref().map(|item| item.time));
    assert_eq!(chosen, Some(100));
}

#[gpui::test]
fn it_goes_away_for_what_looks_at_the_screen(cx: &mut TestAppContext) {
    let (hub, outside, cx) = open(&[], cx);
    click(cx, "Record");
    let record = FromWindow::Do(Request::Capture(Then::Record));
    assert_eq!(*outside.sent.borrow(), [record]);
    assert!(cx.windows().is_empty());
    hub.read_with(cx, |hub, _| assert!(hub.resting.is_some()));
}

#[gpui::test]
fn an_area_that_was_turned_off_closes(cx: &mut TestAppContext) {
    let (hub, outside, cx) = open(&[Switch::ColorPicker], cx);
    click(cx, "Colors");
    let off = Change::Switch(Switch::ColorPicker, false);
    outside.settings_file().save(&off).unwrap();
    let news = News::Message(ToWindow::SettingsChanged);
    hub.update(cx, |hub, cx| hub.hear(news, cx));
    cx.run_until_parked();
    hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Home));
    assert!(cx.debug_bounds("Colors").is_none());
}

#[test]
fn cards_have_the_keys_of_their_tool() {
    for one in starts::of_home() {
        let tool = one.request.tool();
        if let Some(purpose) = one.purpose {
            assert_eq!(Some(purpose.tool()), tool, "{}", one.name);
        }
    }
}

fn hear(hub: &Entity<Hub>, news: News, cx: &mut VisualTestContext) {
    hub.update(cx, |hub, cx| hub.hear(news, cx));
    cx.run_until_parked();
}

fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
    let name: &'static str = crate::ui::controls::text_name(text).leak();
    cx.debug_bounds(name).is_some()
}

mod captures {
    use std::{cell::RefCell, path::PathBuf};

    use super::*;
    use crate::{
        core::{
            files, history::Content, history::Kept, library::Saved, message::Act, picture::Picture,
        },
        ui::main_window::shelf::Place,
    };

    thread_local! {
        static SAVED: RefCell<Vec<Saved>> = const { RefCell::new(Vec::new()) };
    }

    /// Opens the page with three real pictures, the last one the newest, and one that is no picture.
    fn open_full(cx: &mut TestAppContext) -> (Vec<PathBuf>, Opened<'_>) {
        let (hub, outside, cx) = open(&[], cx);
        let mut paths = Vec::new();
        for (time, side) in (1..).zip([3, 4, 5]) {
            let picture = Picture::new(side, 2, vec![255; side as usize * 8]).unwrap();
            let bytes = files::encode_png(&picture).unwrap();
            let path = outside.folder.path().join(format!("{side}.png"));
            std::fs::write(&path, bytes).unwrap();
            SAVED.with_borrow_mut(|all| {
                all.insert(
                    0,
                    Saved {
                        path: path.clone(),
                        time,
                    },
                );
            });
            paths.insert(0, path);
        }
        let path = outside.folder.path().join("broken.png");
        std::fs::write(&path, "no picture").unwrap();
        SAVED.with_borrow_mut(|all| all.push(Saved { path, time: 0 }));
        outside
            .saved_files
            .replace(|| SAVED.with_borrow(Clone::clone));
        changed(&hub, cx);
        click(cx, "Captures");
        (paths, (hub, outside, cx))
    }

    fn changed(hub: &Entity<Hub>, cx: &mut VisualTestContext) {
        let news = News::Message(ToWindow::Captures);
        hub.update(cx, |hub, cx| hub.hear(news, cx));
        cx.run_until_parked();
    }

    fn chosen(hub: &Entity<Hub>, cx: &mut VisualTestContext) -> Option<Place> {
        hub.read_with(cx, |hub, _| {
            hub.chosen.as_ref().map(|item| item.place.clone())
        })
    }

    #[gpui::test]
    fn saved_files_are_shown_and_used(cx: &mut TestAppContext) {
        let (paths, (hub, outside, cx)) = open_full(cx);
        assert!(cx.debug_bounds("text: 4 captures").is_some());
        check_controls(cx, 11);
        // Without a choice, the newest one is in the card.
        click(cx, "Copy");
        assert_eq!(outside.copied.borrow()[0].size(), (5, 2));
        assert!(cx.debug_bounds("text: Copied").is_some());
        click(cx, "capture 1");
        assert_eq!(chosen(&hub, cx), Some(Place::File(paths[1].clone())));
        click(cx, "Pin");
        assert_eq!(outside.pinned.borrow()[0].size(), (4, 2));
        click(cx, "Show File");
        assert_eq!(*outside.shown_files.borrow(), [paths[1].clone()]);
        outside.sent.borrow_mut().clear();
        click(cx, "Edit");
        let edit = FromWindow::Now(Request::Edit(paths[1].clone()));
        assert_eq!(*outside.sent.borrow(), [edit]);
        // What is no picture says so, and has nothing that can't work.
        click(cx, "capture 3");
        assert!(cx.debug_bounds("Edit").is_none());
        assert!(cx.debug_bounds("Remove…").is_some());
    }

    #[gpui::test]
    fn the_keyboard_is_enough(cx: &mut TestAppContext) {
        let (paths, (hub, outside, cx)) = open_full(cx);
        click(cx, "Home");
        keys(cx, "cmd-2 right");
        assert_eq!(chosen(&hub, cx), Some(Place::File(paths[1].clone())));
        keys(cx, "left left left");
        assert_eq!(chosen(&hub, cx), Some(Place::File(paths[0].clone())));
        outside.sent.borrow_mut().clear();
        // Also if the key is held.
        keys(cx, "enter enter enter");
        let edit = FromWindow::Now(Request::Edit(paths[0].clone()));
        assert_eq!(*outside.sent.borrow(), [edit]);
        keys(cx, "cmd-c");
        assert_eq!(outside.copied.borrow().len(), 1);
        // Down reaches the last one, although nothing is right below.
        keys(cx, "right down");
        let last = outside.folder.path().join("broken.png");
        assert_eq!(chosen(&hub, cx), Some(Place::File(last)));
    }

    #[gpui::test]
    fn a_file_is_only_deleted_if_the_user_says_so(cx: &mut TestAppContext) {
        let (paths, (hub, outside, cx)) = open_full(cx);
        outside.sent.borrow_mut().clear();
        click(cx, "Remove…");
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert!(outside.sent.borrow().is_empty());
        let forget = FromWindow::Forget(Some(paths[0].clone()));
        click(cx, "Remove…");
        cx.simulate_prompt_answer("Remove from List");
        cx.run_until_parked();
        assert!(cx.debug_bounds("text: Removed from the list").is_some());
        assert_eq!(*outside.sent.borrow(), std::slice::from_ref(&forget));
        assert!(paths[0].exists(), "the file stays");
        // The next one is chosen, and the message goes with the next choice.
        assert_eq!(chosen(&hub, cx), Some(Place::File(paths[1].clone())));
        click(cx, "capture 0");
        assert!(cx.debug_bounds("text: Removed from the list").is_none());
        click(cx, "Remove…");
        cx.simulate_prompt_answer(&format!("Move to {}", crate::core::words::TRASH));
        cx.run_until_parked();
        assert_eq!(*outside.sent.borrow(), [forget.clone(), forget]);
        assert!(!paths[0].exists());
        // It is gone now, so that fails, and the list stays as it is.
        click(cx, "capture 0");
        outside.sent.borrow_mut().clear();
        click(cx, "Remove…");
        cx.simulate_prompt_answer(&format!("Move to {}", crate::core::words::TRASH));
        cx.run_until_parked();
        assert!(outside.sent.borrow().is_empty());
        click(cx, "Clear List…");
        cx.simulate_prompt_answer("Clear List");
        cx.run_until_parked();
        assert_eq!(*outside.sent.borrow(), [FromWindow::Forget(None)]);
    }

    #[gpui::test]
    fn captures_that_were_not_saved_are_there_once(cx: &mut TestAppContext) {
        let (_, (hub, outside, cx)) = open_full(cx);
        let entry = |id, time, width, height| Entry {
            id,
            time,
            is_pinned: false,
            content: Content::Picture(Kept {
                width,
                height,
                size: 1,
                mark: id,
            }),
        };
        // The last one is the same as a saved one. The one before only comes from the same moment.
        let all = vec![entry(4, 100, 8, 6), entry(3, 3, 8, 6), entry(2, 3, 5, 2)];
        let news = News::History(Source::Recent, Key::new().unwrap(), all);
        hub.update(cx, |hub, cx| hub.hear(news, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("text: 6 captures").is_some());
        assert!(cx.debug_bounds("text: Not saved").is_some());
        assert!(cx.debug_bounds("Show File").is_none());
        outside.sent.borrow_mut().clear();
        click(cx, "Edit");
        click(cx, "Remove…");
        let asked =
            [Act::Edit(4), Act::Remove(4)].map(|act| FromWindow::History(Source::Recent, act));
        assert_eq!(*outside.sent.borrow(), asked);
    }

    #[gpui::test]
    fn an_empty_page_says_what_to_do(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[], cx);
        click(cx, "Captures");
        check_controls(cx, 6);
        let off = Change::Switch(Switch::ListCaptures, false);
        outside.settings_file().save(&off).unwrap();
        let news = News::Message(ToWindow::SettingsChanged);
        hub.update(cx, |hub, cx| hub.hear(news, cx));
        cx.run_until_parked();
        click(cx, "Turn It On");
        assert!(outside.settings_file().load().settings.list_captures);
        assert!(outside.sent.borrow().contains(&FromWindow::SettingsChanged));
        click(cx, "Capture");
        assert!(cx.windows().is_empty());
    }
}

mod home {
    use super::*;
    use crate::core::{
        awake::{Awake, Length, Wish},
        history::Content,
        monitor::{Counters, Part},
        timer::{self, Span, Timer},
    };

    fn text(id: u64, text: &str) -> Entry {
        Entry {
            id,
            time: 1,
            is_pinned: id == 2,
            content: Content::Text(text.into(), None),
        }
    }

    #[gpui::test]
    fn what_was_copied_can_be_copied_again(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[Switch::ClipboardHistory], cx);
        assert!(
            cx.debug_bounds("text: What you copy appears here.")
                .is_some()
        );
        let all = (1..=9).map(|id| text(id, &format!("Text {id}"))).collect();
        hear(
            &hub,
            News::History(Source::Copied, Key::new().unwrap(), all),
            cx,
        );
        click(cx, "last copy 1");
        assert_eq!(*outside.copied_text.borrow(), ["Text 2"]);
        assert!(cx.debug_bounds("text: Copied").is_some());
        assert!(cx.debug_bounds("last copy 5").is_none(), "only a few");
        check_controls(cx, 11);
    }

    #[gpui::test]
    fn the_history_can_be_turned_on_here(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[], cx);
        click(cx, "Remember What I Copy");
        assert!(hub.read_with(cx, |hub, _| hub.settings.clipboard_history));
        assert_eq!(*outside.sent.borrow(), [FromWindow::SettingsChanged]);
        assert!(cx.debug_bounds("Clipboard").is_some(), "its area is there");
    }

    #[gpui::test]
    fn it_is_not_offered_where_it_can_not_work(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[], cx);
        *outside.tool_problem.borrow_mut() = Some((Switch::ClipboardHistory, "Not here"));
        hub.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(cx.debug_bounds("Remember What I Copy").is_none());
    }

    #[gpui::test]
    fn a_picked_color_is_seen_in_all_formats(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[Switch::ColorPicker], cx);
        click(cx, "Colors");
        check_controls(cx, 5);
        let pick = Request::Capture(Then::Color);
        let see = |colors: &[[u8; 3]], cx: &mut VisualTestContext| {
            hear(&hub, News::Message(ToWindow::Colors(colors.to_vec())), cx);
        };
        let blue = [47, 111, 235];
        see(&[blue, [255; 3]], cx);
        assert!(sees(cx, "#2F6FEB") && sees(cx, "Picked from the screen"));
        click(cx, "copy Swift");
        let swift = "Color(red: 0.18, green: 0.44, blue: 0.92)";
        assert!(sees(cx, &format!("Copied {swift}")));
        assert!(sees(cx, "4.57:1, easy to read"));
        // A shade takes the place of the color, and the shades stay.
        click(cx, "Shade 0");
        assert!(sees(cx, "A shade of #2F6FEB") && !sees(cx, &format!("Copied {swift}")));
        click(cx, "copy HEX");
        click(cx, "Last color 1");
        assert!(sees(cx, "#FFFFFF"));
        // Another list with the same newest one changes nothing.
        see(&[blue], cx);
        assert!(sees(cx, "#FFFFFF"));
        see(&[[0; 3], blue], cx);
        assert!(sees(cx, "#000000"));
        *outside.fails.borrow_mut() = true;
        click(cx, "copy RGB");
        assert!(sees(cx, "This could not be copied. it is only a test"));
        assert_eq!(
            *outside.copied_text.borrow(),
            [swift, "#E0E9FC", "rgb(0, 0, 0)"]
        );
        check_controls(cx, 11);
        cx.simulate_resize(size(px(LEAST.0), px(LEAST.1)));
        cx.run_until_parked();
        for name in ["copy Swift", "Last color 1", "Shade 10"] {
            let place = cx.debug_bounds(name).unwrap();
            assert!(place.bottom() < px(LEAST.1) && place.right() < px(LEAST.0));
        }
        click(cx, "Pick a Color");
        assert_eq!(*outside.sent.borrow(), [FromWindow::Do(pick)]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn colors_are_chosen_with_the_keyboard(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[Switch::ColorPicker], cx);
        keys(cx, "cmd-2");
        click(cx, "Colors");
        let all = (1..=8).map(|gray| [gray; 3]).collect();
        hear(&hub, News::Message(ToWindow::Colors(all)), cx);
        // The button, and a copy button for each format.
        for _ in 0..12 {
            keys(cx, "tab");
            let here = hub.read_with(cx, |hub, _| hub.color);
            keys(cx, "right");
            if hub.read_with(cx, |hub, _| hub.color) != here {
                break;
            }
        }
        keys(cx, "left left up down enter");
        keys(cx, "tab right down enter up right up down enter");
        assert_eq!(
            *outside.copied_text.borrow(),
            ["#2C2C2C", "#080808", "#030303"]
        );
    }

    #[gpui::test]
    fn a_window_goes_where_the_user_clicks(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[Switch::SnapWindows], cx);
        click(cx, "Windows");
        check_controls(cx, 15);
        // The place is seen before anything moves.
        let fill = cx.debug_bounds("Fill").unwrap().center();
        cx.simulate_mouse_move(fill, None, Modifiers::default());
        cx.run_until_parked();
        assert!(outside.sent.borrow().is_empty());
        click(cx, "Choose Keys in Settings…");
        assert!(sees(
            cx,
            "Click the keys to choose others. They work in every program."
        ));
        click(cx, "Windows");
        cx.simulate_resize(size(px(LEAST.0), px(LEAST.1)));
        cx.run_until_parked();
        for name in ["Put It Back", "Middle", "Choose Keys in Settings…"] {
            let place = cx.debug_bounds(name).unwrap();
            assert!(place.bottom() < px(LEAST.1) && place.right() < px(LEAST.0));
        }
        click(cx, "Top right");
        assert_eq!(
            *outside.sent.borrow(),
            [FromWindow::Do(Request::Snap(Place::TopRight))]
        );
        assert!(cx.windows().is_empty(), "it makes room");
        // It is still known when the window comes back.
        assert_eq!(hub.read_with(cx, |hub, _| hub.place), Place::TopRight);
    }

    #[cfg(target_os = "macos")]
    #[gpui::test]
    fn without_the_permission_it_asks_first(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(&[Switch::SnapWindows], cx);
        *outside.permission_to_move.borrow_mut() =
            || crate::platform::permission::Permission::Missing;
        cx.deactivate_window();
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        click(cx, "Windows");
        click(cx, "Left half");
        click(cx, "Put It Back");
        assert!(outside.sent.borrow().is_empty());
        click(cx, "Ask macOS");
        assert_eq!(*outside.requests.borrow(), 1);
        check_controls(cx, 6);
    }

    #[gpui::test]
    fn where_no_window_can_be_moved_it_says_so(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[Switch::SnapWindows], cx);
        click(cx, "Windows");
        *outside.tool_problem.borrow_mut() = Some((Switch::SnapWindows, "Not here"));
        hub.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(sees(cx, "Not here") && cx.debug_bounds("Fill").is_none());
    }

    #[gpui::test]
    fn keep_awake_and_the_timer_start_and_stop(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[Switch::KeepAwake, Switch::Timer], cx);
        let wishes = |cx: &mut VisualTestContext| {
            for name in ["For 1 hour", "Until I stop it", "Keep awake: off"] {
                click(cx, name);
            }
            for name in ["Timer: 25 minutes", "Timer: off"] {
                click(cx, name);
            }
        };
        wishes(cx);
        let span: Span = "25m".parse().unwrap();
        let asked = [
            Request::Awake(Wish::Start(Length::Hour)),
            Request::Awake(Wish::Start(Length::UntilStopped)),
            Request::Awake(Wish::Stop),
            Request::Timer(timer::Wish::Start(span)),
            Request::Timer(timer::Wish::Stop),
        ];
        assert_eq!(*outside.sent.borrow(), asked.map(FromWindow::Now));
        // What runs is shown, also if it was started in another way.
        let now = outside.now();
        let running = Running {
            awake: Awake::from_word("on"),
            timer: Timer::from_word(&format!("45m@{}", now + 125)),
        };
        hear(&hub, News::Message(ToWindow::Running(running)), cx);
        assert!(cx.debug_bounds("text: On until you stop it").is_some());
        assert!(cx.debug_bounds("text: 2:05 left").is_some());
        assert!(cx.debug_bounds("Timer: 45 minutes").is_some());
        hear(
            &hub,
            News::Message(ToWindow::Running(Running::default())),
            cx,
        );
        assert!(cx.debug_bounds("text: 2:05 left").is_none());
        assert!(cx.debug_bounds("text: Off").is_some());
    }

    #[gpui::test]
    fn the_computer_is_watched_only_while_it_is_shown(cx: &mut TestAppContext) {
        use std::{
            cell::Cell,
            time::{Duration, Instant},
        };

        thread_local! {
            static LOOKS: Cell<u64> = const { Cell::new(0) };
        }
        let (_, outside, cx) = open(&[], cx);
        *outside.counters.borrow_mut() = || {
            let look = LOOKS.replace(LOOKS.get() + 1);
            let part = Part { used: 1, all: 4 };
            Ok(Counters {
                time: Instant::now() + Duration::from_secs(look),
                busy: look * 50,
                all: look * 100,
                memory: part,
                disk: part,
                received: 0,
                sent: 0,
                processes: Vec::new(),
            })
        };
        let wait = |cx: &mut VisualTestContext| {
            cx.executor().advance_clock(Duration::from_secs(10));
            cx.run_until_parked();
            LOOKS.get()
        };
        assert_eq!(wait(cx), 0, "the tool is off");
        let on = Change::Switch(Switch::SystemMonitor, true);
        outside.settings_file().save(&on).unwrap();
        let (hub, _, cx) = {
            let hub = cx.new(|_| Hub::new(outside.clone(), false));
            let shared = hub.clone();
            let (_, cx) = cx.add_window_view(|window, cx| MainWindow::new(shared, window, cx));
            cx.run_until_parked();
            (hub, (), cx)
        };
        assert!(wait(cx) > 2);
        click(cx, "Load");
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::System));
        click(cx, "Captures");
        let before = LOOKS.get();
        assert_eq!(wait(cx), before);
    }
}

mod system {
    use std::{cell::Cell, sync::OnceLock, thread::available_parallelism, time::Instant};

    use super::*;
    use crate::{
        core::{
            awake::{self, Length},
            monitor::{Part, Process},
            ports::Open,
            timer,
        },
        ui::main_window::system::{BETWEEN, LOOKS, port_name},
    };

    thread_local! {
        static LOOK: Cell<u64> = const { Cell::new(0) };
        static ONLY_SYSTEM: Cell<bool> = const { Cell::new(false) };
    }

    const TOOLS: [Switch; 4] = [
        Switch::SystemMonitor,
        Switch::PortFinder,
        Switch::KeepAwake,
        Switch::Timer,
    ];
    const END: &str = if cfg!(target_os = "macos") {
        "cmd-backspace"
    } else {
        "ctrl-backspace"
    };

    /// Each look is a second after the last one, and half of the computer was busy.
    fn made_up() -> Result<Counters, String> {
        static START: OnceLock<Instant> = OnceLock::new();
        let look = LOOK.replace(LOOK.get() + 1);
        let cores = available_parallelism().map_or(1, usize::from) as u64;
        let one = |number: u32, name: &str, busy, memory| Process {
            number,
            name: name.into(),
            busy: Duration::from_millis(look * busy * cores),
            memory,
        };
        let mut processes = vec![one(3, "Services", 2, 1 << 20)];
        if !ONLY_SYSTEM.get() {
            processes.push(one(1, "Browser", 100, 3 << 30));
            processes.push(one(2, "Compiler", 300, 1 << 30));
        }
        processes.push(one(4, "boomrust", 1, 1 << 21));
        let long = "a very long name ".repeat(20);
        processes.extend((5..60).map(|number| one(number, &format!("{long}{number}"), 1, 1 << 20)));
        Ok(Counters {
            time: *START.get_or_init(Instant::now) + Duration::from_secs(look),
            busy: look * 50,
            all: look * 100,
            memory: Part {
                used: 8 << 30,
                all: 16 << 30,
            },
            disk: Part {
                used: 250_000_000_000,
                all: 1_000_000_000_000,
            },
            received: look * 2_500_000,
            sent: look * 40_000,
            processes,
        })
    }

    fn port(port: u16, number: u32, name: &str) -> Open {
        Open {
            port,
            process: Some((number, name.into())),
            is_public: port < 5000,
        }
    }

    fn some_ports() -> Vec<Open> {
        let other = Open {
            process: None,
            ..port(22, 0, "")
        };
        vec![
            other,
            port(3000, 7, "node"),
            port(3001, 7, "node"),
            port(5432, 9, "postgres"),
        ]
    }

    /// As the menu opens it.
    fn open_at<'a>(wish: Request, tools: &[Switch], cx: &'a mut TestAppContext) -> Opened<'a> {
        LOOK.set(0);
        ONLY_SYSTEM.set(false);
        let (hub, outside, cx) = open(tools, cx);
        *outside.counters.borrow_mut() = made_up;
        *outside.ports.borrow_mut() = some_ports();
        let news = News::Message(ToWindow::Show(wish));
        hub.update(cx, |hub, cx| hub.hear(news, cx));
        cx.run_until_parked();
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::System));
        (hub, outside, cx)
    }

    fn wait(cx: &mut VisualTestContext, time: Duration) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn it_shows_what_the_computer_does(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open_at(Request::Monitor, &TOOLS, cx);
        // One look alone says nothing.
        assert!(sees(cx, "Looking…"));
        for _ in 0..3 {
            wait(cx, Duration::from_secs(1));
        }
        let window = px(HEIGHT);
        for name in ["gauge Processor", "gauge Network", "End Program…", "Other…"] {
            let bounds = cx.debug_bounds(name);
            assert!(bounds.is_none_or(|at| at.bottom() < window), "{name}");
        }
        // The first one works most, and then the one that needs most memory.
        click(cx, "row 0");
        keys(cx, END);
        assert_eq!(cx.pending_prompt().unwrap().0, "End Compiler?");
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        click(cx, "Most memory first");
        click(cx, "row 0");
        keys(cx, END);
        assert_eq!(cx.pending_prompt().unwrap().0, "End Browser?");
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert!(outside.ended_all.borrow().is_empty());
        check_controls(cx, 13);

        // A problem is said, and goes away again.
        *outside.counters.borrow_mut() = || Err("Nobody knows.".into());
        wait(cx, Duration::from_secs(2));
        assert!(sees(cx, "Nobody knows."));
        *outside.counters.borrow_mut() = made_up;
        wait(cx, Duration::from_secs(2));
        assert!(!sees(cx, "Nobody knows."));

        // It looks every two seconds, and only as long as somebody can see it.
        let before = LOOK.get();
        for _ in 0..20 {
            wait(cx, Duration::from_secs(1));
        }
        assert_eq!(LOOK.get(), before + 10);
        click(cx, "Captures");
        let before = LOOK.get();
        for _ in 0..5 {
            wait(cx, Duration::from_secs(1));
        }
        assert!(LOOK.get() <= before + 1);
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Captures));
    }

    #[gpui::test]
    fn a_program_is_found_and_ended(cx: &mut TestAppContext) {
        let (_, outside, cx) = open_at(Request::Monitor, &TOOLS, cx);
        for _ in 0..3 {
            wait(cx, Duration::from_secs(1));
        }
        // The keyboard is in the field already.
        cx.simulate_input("brow");
        assert!(cx.debug_bounds("row 1").is_none());
        keys(cx, END);
        cx.simulate_prompt_answer("End");
        cx.run_until_parked();
        let asked = ("Browser".to_owned(), false);
        assert_eq!(outside.ended_all.borrow()[0], asked);
        assert!(sees(cx, "Ending Browser…"));
        for _ in 0..LOOKS {
            wait(cx, BETWEEN);
        }
        if cfg!(windows) {
            assert!(cx.debug_bounds("End at Once").is_none());
        } else {
            assert!(sees(cx, "Browser was asked to end, but it still runs."));
            ONLY_SYSTEM.set(true);
            click(cx, "End at Once");
            let at_once = ("Browser".to_owned(), true);
            assert_eq!(*outside.ended_all.borrow(), [asked, at_once]);
            assert!(sees(cx, "Browser has ended"));
        }
        // boomrust itself is ended in its menu.
        keys(cx, "backspace backspace backspace backspace");
        cx.simulate_input("boomrust");
        keys(cx, END);
        assert!(!cx.has_pending_prompt());
        assert!(sees(cx, "To end boomrust, choose Quit in its menu."));
        cx.simulate_input("nothing");
        assert!(sees(cx, "Nothing here has this name."));
    }

    #[gpui::test]
    fn an_address_is_found_and_copied(cx: &mut TestAppContext) {
        let (_, outside, cx) = open_at(Request::Ports, &TOOLS, cx);
        // Nothing is chosen yet.
        keys(cx, "enter");
        assert!(outside.copied_text.borrow().is_empty());
        cx.simulate_input("node");
        assert!(cx.debug_bounds("row 1").is_some() && cx.debug_bounds("row 2").is_none());
        keys(cx, "down down down up down enter");
        assert_eq!(*outside.copied_text.borrow(), ["localhost:3001"]);
        assert!(sees(cx, "Copied localhost:3001"));
        check_controls(cx, 11);
        *outside.fails.borrow_mut() = true;
        keys(cx, "enter");
        assert!(sees(cx, "This could not be copied. it is only a test"));
        // The keys of the whole window still work from here.
        keys(cx, "cmd-,");
        assert!(cx.debug_bounds("Areas of boomrust").is_some());
    }

    #[gpui::test]
    fn who_has_a_port_is_ended_after_a_question(cx: &mut TestAppContext) {
        let (_, outside, cx) = open_at(Request::Ports, &TOOLS, cx);
        // Nobody knows whose the first one is.
        keys(cx, "down");
        keys(cx, END);
        assert!(!cx.has_pending_prompt());
        assert!(sees(cx, "This one can only be ended by who started it."));
        cx.simulate_input("3000");
        keys(cx, END);
        let (title, text) = cx.pending_prompt().unwrap();
        assert_eq!(title, "End node?");
        assert!(text.contains("the ports 3000 and 3001"), "{text}");
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert!(outside.ended.borrow().is_empty());
        keys(cx, END);
        cx.simulate_prompt_answer("End");
        cx.run_until_parked();
        assert_eq!(*outside.ended.borrow(), [port(3000, 7, "node")]);
        assert!(sees(cx, "node has ended"));

        // What does not end is said, and why it could not.
        *outside.stays.borrow_mut() = true;
        for _ in 0..4 {
            keys(cx, "backspace");
        }
        cx.simulate_input("postgres");
        keys(cx, END);
        cx.simulate_prompt_answer("End");
        for _ in 0..LOOKS {
            wait(cx, BETWEEN);
        }
        if !cfg!(windows) {
            assert!(sees(cx, "postgres was asked to end, but it still runs."));
            click(cx, "End at Once");
            assert!(sees(cx, "postgres has ended"));
        }
        *outside.ports.borrow_mut() = some_ports();
        click(cx, "Programs");
        click(cx, "Open ports");
        keys(cx, "down down");
        *outside.fails.borrow_mut() = true;
        keys(cx, END);
        cx.simulate_prompt_answer("End");
        cx.run_until_parked();
        assert!(sees(cx, "postgres could not be ended. it is only a test"));
    }

    #[gpui::test]
    fn a_long_list_can_be_reached(cx: &mut TestAppContext) {
        let (_, outside, cx) = open_at(Request::Ports, &TOOLS, cx);
        let long = "a very long name ".repeat(20);
        *outside.ports.borrow_mut() = (1..60).map(|number| port(number, 1, &long)).collect();
        click(cx, "Programs");
        click(cx, "Open ports");
        for size in [(WIDTH, HEIGHT), LEAST] {
            cx.simulate_resize(gpui::size(px(size.0), px(size.1)));
            for _ in 0..70 {
                keys(cx, "down");
            }
            let list = cx.debug_bounds("rows").unwrap();
            let row = cx.debug_bounds("row 58").unwrap();
            assert!(
                row.bottom() <= list.bottom() && row.right() <= list.right(),
                "{row:?} {list:?}"
            );
            assert!(list.size.height > px(64.0), "{list:?}");
            let end = cx.debug_bounds("Other time for the timer").unwrap();
            assert!(end.bottom() < px(size.1) && end.right() < px(size.0));
            for _ in 0..70 {
                keys(cx, "up");
            }
        }
    }

    #[gpui::test]
    fn any_time_can_be_typed(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open_at(Request::Monitor, &TOOLS, cx);
        outside.sent.borrow_mut().clear();
        click(cx, "Other time for the timer");
        check_controls(cx, 14);
        cx.simulate_input("soon");
        keys(cx, "enter");
        assert!(sees(cx, "Type a time such as 45 min, or 1h30m."));
        assert!(outside.sent.borrow().is_empty());
        keys(cx, "backspace backspace backspace backspace");
        assert!(!sees(cx, "Type a time such as 45 min, or 1h30m."));
        cx.simulate_input("1h30m");
        keys(cx, "enter");
        let wish = timer::Wish::Start("1h30m".parse().unwrap());
        assert_eq!(outside.sent.take(), [FromWindow::Now(Request::Timer(wish))]);
        assert!(cx.debug_bounds("Start").is_none());

        // Escape leaves it as it was.
        click(cx, "Other time to keep awake");
        keys(cx, "escape");
        assert!(cx.debug_bounds("Start").is_none());
        assert_eq!(cx.windows().len(), 1);
        click(cx, "Other time to keep awake");
        cx.simulate_input("20:15");
        click(cx, "Start");
        let clock = "20:15".parse().unwrap();
        let wish = awake::Wish::Start(Length::Until(clock));
        let sent = outside.sent.take();
        assert_eq!(sent.last(), Some(&FromWindow::Now(Request::Awake(wish))));
        // It is offered the next time as well.
        hub.read_with(cx, |hub, _| assert_eq!(hub.settings.awake_until, clock));
        assert!(cx.debug_bounds("Until 20:15").is_some());
    }

    #[gpui::test]
    fn only_what_is_on_is_there(cx: &mut TestAppContext) {
        let (_, _, cx) = open_at(Request::Ports, &[Switch::PortFinder], cx);
        wait(cx, Duration::from_secs(5));
        assert_eq!(LOOK.get(), 0, "the system monitor is off");
        for name in ["gauge Processor", "Programs", "Keep awake for", "Timer for"] {
            assert!(cx.debug_bounds(name).is_none(), "{name}");
        }
        assert!(cx.debug_bounds("row 3").is_some());
    }

    #[test]
    fn a_screen_reader_hears_everything() {
        let web = |number| port_name(&port(number, 1, "web"));
        assert_eq!(web(80), "80, web, open to other computers");
        assert_eq!(web(8080), "8080, web");
    }
}

mod clipboard {
    use super::*;
    use crate::core::{
        history::{Content, Kept, Look},
        message::Act,
        password::Wish,
        snippets::{Edit, Snippet, SnippetFile},
    };

    fn open_view<'a>(
        request: Request,
        tools: &[Switch],
        cx: &'a mut TestAppContext,
    ) -> (
        Entity<MainWindow>,
        Entity<Hub>,
        Rc<StandIn>,
        &'a mut VisualTestContext,
    ) {
        let (hub, outside, cx) = open(tools, cx);
        let view = cx.update(|window, _| window.root::<MainWindow>().flatten().unwrap());
        hub.update(cx, |hub, cx| {
            hub.hear(News::Message(ToWindow::Show(request)), cx);
        });
        cx.run_until_parked();
        (view, hub, outside, cx)
    }

    fn password(view: &Entity<MainWindow>, cx: &VisualTestContext) -> String {
        view.read_with(cx, |view, _| {
            view.passwords.password.clone().unwrap().unwrap()
        })
    }

    #[gpui::test]
    fn a_password_is_copied_as_a_secret(cx: &mut TestAppContext) {
        let (view, hub, outside, cx) = open_view(Request::Password, &[Switch::PasswordMaker], cx);
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Clipboard));
        let made = password(&view, cx);
        assert_eq!(made.len(), 20);
        *outside.fails.borrow_mut() = true;
        keys(cx, "enter");
        *outside.fails.borrow_mut() = false;
        keys(cx, "enter");
        click(cx, "Copy");
        let same = [made.clone(), made.clone(), made.clone()];
        assert_eq!(*outside.secrets.borrow(), same);
        assert!(outside.copied_text.borrow().is_empty());
        check_controls(cx, 10);
        // It is gone with the page, and the next visit makes another.
        click(cx, "Home");
        view.read_with(cx, |view, _| assert!(view.passwords.password.is_none()));
        click(cx, "Clipboard");
        assert_ne!(password(&view, cx), made);
    }

    #[gpui::test]
    fn every_change_makes_another_password(cx: &mut TestAppContext) {
        let (view, _, _, cx) = open_view(Request::Password, &[Switch::PasswordMaker], cx);
        let first = password(&view, cx);
        click(cx, "New One");
        assert_ne!(password(&view, cx), first);
        click(cx, "switch Digits");
        click(cx, "switch Symbols");
        let letters = password(&view, cx);
        assert!(letters.bytes().all(|sign| sign.is_ascii_alphabetic()));
        click(cx, "switch Easy to read");
        assert!(!password(&view, cx).contains(['l', 'I', 'O']));
        click(cx, "32");
        assert_eq!(password(&view, cx).len(), 32);
        cx.simulate_resize(size(px(LEAST.0), px(LEAST.1)));
        cx.run_until_parked();
        let shown = cx.debug_bounds("password").unwrap();
        assert!(shown.right() < px(LEAST.0) && shown.bottom() < px(LEAST.1));
        view.update(cx, |view, cx| view.wish(Wish::default(), cx));
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui::test]
    fn a_snippet_is_copied_and_the_page_stays(cx: &mut TestAppContext) {
        let (_, _, outside, cx) = open_view(Request::Snippets, &[Switch::TextSnippets], cx);
        assert!(cx.debug_bounds("text: No snippets yet").is_none());
        check_controls(cx, 5);
        click(cx, "New Snippet");
        cx.simulate_input("Address");
        keys(cx, "enter");
        cx.simulate_input("1 Main Street");
        keys(cx, "cmd-enter");
        assert!(cx.debug_bounds("text: Saved").is_some());
        check_controls(cx, 9);
        click(cx, "Copy");
        assert_eq!(*outside.copied_text.borrow(), ["1 Main Street"]);
        assert!(cx.debug_bounds("text: Copied “Address”").is_some());
        // There is nothing to go back to.
        keys(cx, "escape");
        assert_eq!(cx.windows().len(), 1);
    }

    /// Something else can need the window, or the user closes it.
    #[gpui::test]
    fn a_snippet_that_is_not_saved_is_not_lost(cx: &mut TestAppContext) {
        let (_, hub, outside, cx) = open_view(Request::Snippets, &Switch::TOOLS, cx);
        let file = SnippetFile::beside(outside.settings_file().path());
        click(cx, "New Snippet");
        cx.simulate_input("Half");
        keys(cx, "enter");
        cx.simulate_input("an idea");
        click(cx, "Home");
        keys(cx, "cmd-w");
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Clipboard));
        // The same when boomrust quits.
        click(cx, "Home");
        assert!(cx.cx.update(|cx| asks_to_close(&hub, cx)));
        cx.run_until_parked();
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        click(cx, "Save");
        assert!(!cx.cx.update(|cx| asks_to_close(&hub, cx)));
        assert_eq!(file.load().unwrap(), [Snippet::new("Half", "an idea")]);
        keys(cx, "cmd-w");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn snippets_from_another_program_are_seen(cx: &mut TestAppContext) {
        let (_, _, outside, cx) = open_view(Request::Snippets, &Switch::TOOLS, cx);
        let file = SnippetFile::beside(outside.settings_file().path());
        file.save(&Edit::Add(Snippet::new("Tea", "Green"))).unwrap();
        click(cx, "Home");
        click(cx, "Clipboard");
        click(cx, "Snippets");
        assert!(cx.debug_bounds("text: Green").is_some());
    }

    fn text(id: u64, text: &str) -> Entry {
        Entry {
            id,
            time: 1_000_000 - id * 3600,
            is_pinned: false,
            content: Content::Text(text.into(), None),
        }
    }

    fn give(hub: &Entity<Hub>, all: Vec<Entry>, cx: &mut VisualTestContext) {
        let news = News::History(Source::Copied, Key::new().unwrap(), all);
        hub.update(cx, |hub, cx| hub.hear(news, cx));
        cx.run_until_parked();
    }

    const BOTH: [Switch; 2] = [Switch::ClipboardHistory, Switch::ChangeText];

    fn some() -> Vec<Entry> {
        let kept = Kept {
            width: 30,
            height: 20,
            size: 100,
            mark: 1,
        };
        let html = Look::Html((*b"<b>Tea</b>").into());
        vec![
            text(1, "b\na"),
            text(2, "https://example.com/?utm_source=mail"),
            Entry {
                content: Content::Picture(kept),
                ..text(3, "")
            },
            Entry {
                is_pinned: true,
                ..text(4, "Pinned")
            },
            Entry {
                content: Content::Text("Tea".into(), Some(html)),
                ..text(5, "")
            },
        ]
    }

    #[gpui::test]
    fn a_copied_text_is_changed(cx: &mut TestAppContext) {
        let (_, hub, outside, cx) = open_view(Request::Change, &BOTH, cx);
        give(&hub, vec![], cx);
        assert!(sees(cx, "What you copy from now on appears here."));
        give(&hub, some(), cx);
        // The newest one, although a pinned one is above it.
        assert!(sees(cx, "b\na"));
        click(cx, "UPPER CASE");
        assert!(sees(cx, "B\nA"));
        click(cx, "Sort lines");
        click(cx, "Copy");
        assert_eq!(*outside.copied_text.borrow(), ["a\nb"]);
        assert!(sees(cx, "Copied"));
        assert!(cx.debug_bounds("From Base64").is_none());
        click(cx, "More…");
        click(cx, "Shorten JSON");
        assert!(sees(cx, "This is not JSON: line 1."));
        click(cx, "Copy");
        assert_eq!(outside.copied_text.borrow().len(), 1);
        // Another one starts as it is.
        keys(cx, "down");
        // Past the three buttons before them, the arrow keys go through the changes.
        keys(cx, "tab tab tab tab left right right right right");
        assert!(sees(cx, "https://example.com/?utm_source=mail"));
        keys(cx, "left left enter");
        let loud = "HTTPS://EXAMPLE.COM/?UTM_SOURCE=MAIL";
        assert_eq!(outside.copied_text.borrow()[1], loud);
        keys(cx, "shift-tab shift-tab shift-tab shift-tab");
        click(cx, "Clean link");
        keys(cx, "enter");
        let link = "https://example.com/";
        assert_eq!(outside.copied_text.borrow()[2], link);
        check_controls(cx, 13);
    }

    #[gpui::test]
    fn the_list_is_used_with_the_keyboard(cx: &mut TestAppContext) {
        let (_, hub, outside, cx) = open_view(Request::History, &BOTH, cx);
        give(&hub, some(), cx);
        cx.simulate_input("tea");
        assert!(sees(cx, "Tea"));
        keys(cx, "enter");
        assert!(outside.look.borrow().is_some());
        keys(cx, "shift-enter");
        assert!(outside.look.borrow().is_none());
        click(cx, "As it is");
        keys(cx, "enter");
        click(cx, "Plain text");
        keys(cx, "enter");
        assert!(outside.look.borrow().is_none());
        cx.simulate_input("nothing like this");
        assert!(sees(cx, "Nothing found"));
        keys(cx, "enter cmd-p cmd-backspace down up cmd-e");
        assert!(outside.sent.borrow().is_empty());
        assert_eq!(*outside.copied_text.borrow(), ["Tea"; 4]);
    }

    #[gpui::test]
    fn the_menu_bar_keeps_the_list(cx: &mut TestAppContext) {
        let (_, hub, outside, cx) = open_view(Request::History, &BOTH, cx);
        give(&hub, some(), cx);
        let at = cx.debug_bounds("copy 3").unwrap().center();
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
        check_controls(cx, 10);
        keys(cx, "cmd-e cmd-p");
        click(cx, "Edit");
        click(cx, "Remove");
        // The next one is chosen before the new list comes.
        assert!(sees(cx, "Tea") && sees(cx, "Removed"));
        click(cx, "Clear History…");
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        click(cx, "Clear History…");
        cx.simulate_prompt_answer("Clear History");
        cx.run_until_parked();
        let all = [
            Act::Edit(3),
            Act::Pin(3),
            Act::Edit(3),
            Act::Remove(3),
            Act::Clear,
        ];
        let all = all.map(|act| FromWindow::History(Source::Copied, act));
        assert_eq!(*outside.sent.borrow(), all);
        let refused = News::Message(ToWindow::HistoryRefused("No room".into()));
        hub.update(cx, |hub, cx| hub.hear(refused, cx));
        cx.run_until_parked();
        assert!(sees(cx, "No room"));
        keys(cx, "down");
        assert!(!sees(cx, "No room"));
    }

    #[gpui::test]
    fn two_copies_are_compared(cx: &mut TestAppContext) {
        let (_, hub, outside, cx) = open_view(Request::History, &BOTH, cx);
        let new = text(1, "one\n2\nthree\nfour\nfive\nsix");
        give(&hub, vec![new.clone()], cx);
        click(cx, "Compare…");
        assert!(sees(
            cx,
            "Copy the other text, too. Then it is in this list, and you can choose it."
        ));
        let old = text(7, "one\ntwo\nthree\nfour\nfive");
        let picture = some().remove(2);
        give(&hub, vec![new, picture, old], cx);
        click(cx, "Compare…");
        keys(cx, "enter");
        assert!(sees(cx, "That is the same one. Choose another."));
        keys(cx, "down enter");
        assert!(sees(cx, "That is a picture. Choose a text."));
        keys(cx, "down enter");
        assert!(sees(cx, "2 differences"));
        let [first, last] = ["line 1", "line 5"].map(|name| cx.debug_bounds(name).unwrap());
        assert!(first.top() < last.top() && last.right() < px(WIDTH));
        check_controls(cx, 7);
        keys(cx, "down");
        assert!(sees(cx, "Difference 1 of 2"));
        keys(cx, "down down");
        assert!(sees(cx, "Difference 2 of 2"));
        keys(cx, "up");
        click(cx, "Next");
        assert!(sees(cx, "Difference 2 of 2"));
        keys(cx, "escape");
        assert!(
            sees(cx, "one\n2\nthree\nfour\nfive\nsix"),
            "back at the first"
        );
        // And once with the mouse, and back before choosing.
        click(cx, "Compare…");
        let at = cx.debug_bounds("copy 2").unwrap().center();
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
        click(cx, "Done");
        click(cx, "Compare…");
        keys(cx, "escape");
        assert!(cx.debug_bounds("UPPER CASE").is_some());
        assert!(outside.copied_text.borrow().is_empty());
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui::test]
    fn too_long_texts_are_not_compared(cx: &mut TestAppContext) {
        let (_, hub, _, cx) = open_view(Request::History, &BOTH, cx);
        give(
            &hub,
            vec![text(1, "one"), text(2, &"\n".repeat(300_000))],
            cx,
        );
        click(cx, "Compare…");
        keys(cx, "down enter");
        assert!(sees(cx, "These texts are too long to compare."));
        click(cx, "Cancel");
        click(cx, "QR Code");
        assert!(cx.debug_bounds("code").is_some());
        keys(cx, "down");
        assert!(cx.debug_bounds("code").is_none());
    }

    #[gpui::test]
    fn a_text_becomes_a_code(cx: &mut TestAppContext) {
        let (_, hub, outside, cx) = open_view(Request::History, &BOTH, cx);
        give(
            &hub,
            vec![
                text(1, "https://example.com"),
                text(2, &"long ".repeat(2000)),
            ],
            cx,
        );
        click(cx, "UPPER CASE");
        click(cx, "QR Code");
        let code = cx.debug_bounds("code").unwrap();
        assert_eq!(code.size.width, code.size.height);
        assert!(code.right() < px(WIDTH) && code.bottom() < px(HEIGHT));
        keys(cx, "enter");
        let copied = outside.copied.borrow()[0].clone();
        assert_eq!(crate::core::qr::codes(&copied), ["HTTPS://EXAMPLE.COM"]);
        click(cx, "Show Text");
        assert!(sees(cx, "HTTPS://EXAMPLE.COM"));
        keys(cx, "down");
        click(cx, "QR Code");
        assert!(sees(cx, "This text is too long for a QR code."));
        keys(cx, "enter");
        assert_eq!(outside.copied.borrow().len(), 1);
        assert!(outside.copied_text.borrow().is_empty());
    }

    /// Who only wants to change texts does not need the history.
    #[gpui::test]
    fn without_the_history_it_is_what_is_copied_now(cx: &mut TestAppContext) {
        let (view, hub, outside, cx) = open_view(Request::Change, &[Switch::ChangeText], cx);
        assert!(cx.debug_bounds("text: nothing").is_none());
        check_controls(cx, 4);
        let copy = |cx: &mut VisualTestContext, text: Option<&str>| {
            *outside.from_outside.borrow_mut() = text.map(Into::into);
            view.update(cx, |view, cx| view.look_at_clipboard(cx));
            cx.run_until_parked();
        };
        copy(cx, Some("one"));
        assert!(sees(cx, "one"));
        copy(cx, None);
        copy(cx, Some("two"));
        copy(cx, Some("three"));
        assert!(sees(cx, "three") && cx.debug_bounds("copy 2").is_none());
        click(cx, "UPPER CASE");
        keys(cx, "enter cmd-p cmd-backspace");
        assert_eq!(*outside.copied_text.borrow(), ["THREE"]);
        assert!(outside.sent.borrow().is_empty());
        keys(cx, "down");
        assert!(sees(cx, "two"));
        // With the history, this is forgotten.
        click(cx, "Remember What I Copy");
        assert!(hub.read_with(cx, |hub, _| hub.settings.clipboard_history));
        assert!(!sees(cx, "two"));
    }

    #[gpui::test]
    fn a_desktop_without_a_history_can_still_change_a_text(cx: &mut TestAppContext) {
        let (view, _, outside, cx) = open_view(Request::Settings, &BOTH, cx);
        let reason = "Not possible here";
        *outside.tool_problem.borrow_mut() = Some((Switch::ClipboardHistory, reason));
        *outside.from_outside.borrow_mut() = Some("one".into());
        view.update_in(cx, |view, window, cx| {
            view.open(&Request::Change, window, cx);
        });
        cx.run_until_parked();
        assert!(sees(cx, "one"));
        click(cx, "UPPER CASE");
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["ONE"]);
        click(cx, "Home");
        assert!(!sees(cx, "What you copy appears here."));

        // Without that, the page says why it has nothing.
        let (view, _, outside, cx) = open_view(Request::Settings, &[Switch::ClipboardHistory], cx);
        *outside.tool_problem.borrow_mut() = Some((Switch::ClipboardHistory, reason));
        view.update_in(cx, |view, window, cx| {
            view.open(&Request::History, window, cx);
        });
        cx.run_until_parked();
        assert!(sees(cx, reason));
    }

    #[gpui::test]
    fn it_fits_into_the_smallest_window(cx: &mut TestAppContext) {
        let (_, hub, _, cx) = open_view(Request::History, &BOTH, cx);
        give(&hub, some(), cx);
        cx.simulate_resize(size(px(LEAST.0), px(LEAST.1)));
        cx.run_until_parked();
        for name in ["copied-text", "Base64", "Copy"] {
            let Some(place) = cx.debug_bounds(name) else {
                continue;
            };
            assert!(
                place.bottom() < px(LEAST.1) && place.right() < px(LEAST.0),
                "{name}"
            );
        }
    }
}

mod files {
    use std::path::PathBuf;

    use gpui::{ExternalPaths, FileDropEvent, point};

    use super::*;
    use crate::{
        core::{files, files::Format, picture::Picture},
        ui::main_window::files::Work,
    };

    const BOTH: [Switch; 2] = [Switch::ConvertPictures, Switch::RenameFiles];

    fn picture(folder: &std::path::Path, name: &str) -> PathBuf {
        let path = folder.join(name);
        let picture = Picture::new(20, 10, [9, 9, 9, 255].repeat(200)).unwrap();
        std::fs::write(&path, files::encode(&picture, Format::Png, 0).unwrap()).unwrap();
        path
    }

    fn drop_files(cx: &mut VisualTestContext, paths: &[PathBuf]) {
        // On the list of areas, because the whole window takes them.
        let position = point(px(20.0), px(400.0));
        let paths = ExternalPaths(paths.iter().cloned().collect());
        for event in [
            FileDropEvent::Entered { position, paths },
            FileDropEvent::Submit { position },
        ] {
            cx.simulate_event(event);
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn dropped_files_become_others(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&BOTH, cx);
        click(cx, "Files");
        assert!(cx.debug_bounds("Choose Pictures…").is_some());
        let folder = outside.folder.path();
        let one = picture(folder, "one.png");
        drop_files(cx, std::slice::from_ref(&one));
        assert!(sees(cx, "one.jpg"), "it is said before");
        check_controls(cx, 11);
        for size_ in [LEAST, (WIDTH, HEIGHT)] {
            cx.simulate_resize(size(px(size_.0), px(size_.1)));
            cx.run_until_parked();
            for name in ["Convert", "Add Files…", "Longest side"] {
                let place = cx.debug_bounds(name).unwrap();
                assert!(place.bottom() < px(size_.1) && place.right() < px(size_.0));
            }
        }
        keys(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-s"
            } else {
                "ctrl-s"
            },
        );
        cx.run_until_parked();
        assert!(folder.join("one.jpg").exists() && one.exists());
        assert!(sees(cx, "1 new file is next to the old one."));
        click(cx, "Show File");
        assert_eq!(*outside.shown_files.borrow(), [folder.join("one.jpg")]);
        click(cx, "Clear List");
        assert!(cx.debug_bounds("Choose Pictures…").is_some());
        hub.read_with(cx, |hub, _| assert_eq!(hub.files.open, Work::Convert));
    }

    #[gpui::test]
    fn each_page_keeps_its_files(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&BOTH, cx);
        hear(&hub, News::Message(ToWindow::Show(Request::Rename)), cx);
        assert!(cx.debug_bounds("Choose Files…").is_some());
        let one = picture(outside.folder.path(), "one.png");
        drop_files(cx, std::slice::from_ref(&one));
        // The keyboard is in the first field already.
        cx.simulate_input("one");
        cx.run_until_parked();
        assert!(sees(cx, "one.png") && sees(cx, "Nothing is left of the name"));
        // The fields, the kinds, and all around them.
        check_controls(cx, 12);
        hear(&hub, News::Message(ToWindow::Show(Request::Convert)), cx);
        assert!(cx.debug_bounds("Choose Pictures…").is_some());
        hear(&hub, News::Message(ToWindow::Show(Request::Rename)), cx);
        assert!(sees(cx, "one.png"));
    }

    #[gpui::test]
    fn the_window_stays_until_a_file_is_complete(cx: &mut TestAppContext) {
        let (hub, _, cx) = open(&BOTH, cx);
        click(cx, "Files");
        let page = hub.read_with(cx, |hub, _| hub.files.convert.clone().unwrap());
        page.update(cx, |page, _| page.pretend_to_work(true));
        click(cx, "Home");
        keys(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-w"
            } else {
                "ctrl-w"
            },
        );
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Files));
        page.update(cx, |page, _| page.pretend_to_work(false));
        keys(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-w"
            } else {
                "ctrl-w"
            },
        );
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
    }
}

mod searching {
    use super::*;
    use crate::core::timer;

    const OPEN: &str = if cfg!(target_os = "macos") {
        "cmd-k"
    } else {
        "ctrl-k"
    };

    fn is_open(cx: &mut VisualTestContext) -> bool {
        cx.debug_bounds("search-card").is_some()
    }

    #[gpui::test]
    fn it_lies_over_the_page(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[Switch::SystemMonitor], cx);
        click(cx, "Search or calculate");
        assert!(is_open(cx));
        cx.simulate_resize(size(px(LEAST.0), px(LEAST.1)));
        cx.run_until_parked();
        let card = cx.debug_bounds("search-card").unwrap();
        assert!(card.bottom() < px(LEAST.1) && card.left() > px(0.0));
        // A click on it does nothing, and one next to it closes it.
        let low = gpui::point(card.center().x, card.bottom() - px(8.0));
        cx.simulate_click(low, Modifiers::none());
        cx.run_until_parked();
        assert!(is_open(cx));
        cx.simulate_click(gpui::point(px(4.0), px(LEAST.1 - 4.0)), Modifiers::none());
        cx.run_until_parked();
        assert!(!is_open(cx));
        keys(cx, OPEN);
        keys(cx, "escape");
        assert!(!is_open(cx));
        assert_eq!(cx.windows().len(), 1);
        // What has a page opens there.
        keys(cx, OPEN);
        cx.simulate_input("cpu");
        keys(cx, "enter");
        assert!(!is_open(cx));
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::System));
        assert!(outside.sent.borrow().is_empty());
    }

    #[gpui::test]
    fn results_are_copied_and_it_stays(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(&[], cx);
        keys(cx, OPEN);
        cx.simulate_input("24*7");
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["168"]);
        assert!(is_open(cx) && sees(cx, "Copied 168"));
        // Tab stays in the field, because all others are behind it.
        keys(cx, "tab");
        cx.simulate_input("+1");
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["168", "169"]);
    }

    #[gpui::test]
    fn a_timer_starts_and_stops_from_here(cx: &mut TestAppContext) {
        let (hub, outside, cx) = open(&[Switch::Timer, Switch::ColorPicker], cx);
        click(cx, "Colors");
        keys(cx, OPEN);
        cx.simulate_input("timer 10 min");
        keys(cx, "enter");
        let start = Request::from_line("timer 10m").unwrap();
        assert_eq!(outside.sent.take(), [FromWindow::Now(start)]);
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::Home));
        let timer = timer::Timer::from_word(&format!("10m@{}", outside.now() + 600));
        let running = Running {
            timer,
            ..Running::default()
        };
        keys(cx, OPEN);
        hear(&hub, News::Message(ToWindow::Running(running)), cx);
        cx.simulate_input("stop");
        keys(cx, "enter");
        let stop = Request::Timer(timer::Wish::Stop);
        assert_eq!(outside.sent.take(), [FromWindow::Now(stop)]);
    }

    #[gpui::test]
    fn what_looks_at_the_screen_gets_it_free(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(&[], cx);
        keys(cx, OPEN);
        cx.simulate_input("screenshot");
        keys(cx, "enter");
        let capture = FromWindow::Do(Request::Capture(Then::Choose));
        assert_eq!(*outside.sent.borrow(), [capture]);
        assert!(cx.windows().is_empty());
    }
}
