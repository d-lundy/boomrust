use std::rc::Rc;

use gpui::{Modifiers, TestAppContext, VisualTestContext};

use super::*;
use crate::{
    core::{
        settings::Change,
        shortcut::{Purpose, Then},
    },
    ui::{
        keys::bind,
        outside::Outside,
        stand_in::{StandIn, check_controls, keys},
    },
};

type Opened<'a> = (Entity<Hub>, Rc<StandIn>, &'a mut VisualTestContext);

fn open<'a>(tools: &[Switch], cx: &'a mut TestAppContext) -> Opened<'a> {
    cx.update(bind);
    let outside = StandIn::new();
    for tool in tools {
        outside
            .settings_file()
            .save(&Change::Switch(*tool, true))
            .unwrap();
    }
    let hub = cx.new(|_| Hub::new(outside.clone()));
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
    click(cx, "Files");
    click(cx, "Convert pictures");
    click(cx, "Search or calculate");
    click(cx, "Settings");
    let now = [Request::Convert, Request::Search, Request::Settings].map(FromWindow::Now);
    assert_eq!(*outside.sent.borrow(), now);
    assert_eq!(cx.windows().len(), 1);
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
    for area in Area::ALL {
        for one in starts::of_area(area).into_iter().chain(starts::of_home()) {
            let tool = one.request.tool();
            if let Some(purpose) = one.purpose {
                assert_eq!(Some(purpose.tool()), tool, "{}", one.name);
            }
            if area != Area::Home && one.request == Request::Ports {
                assert_eq!(one.purpose, Some(Purpose::Ports));
            }
        }
    }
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
        check_controls(cx, 12);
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

    fn hear(hub: &Entity<Hub>, news: News, cx: &mut VisualTestContext) {
        hub.update(cx, |hub, cx| hub.hear(news, cx));
        cx.run_until_parked();
    }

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
        check_controls(cx, 12);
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
            let hub = cx.new(|_| Hub::new(outside.clone()));
            let shared = hub.clone();
            let (_, cx) = cx.add_window_view(|window, cx| MainWindow::new(shared, window, cx));
            cx.run_until_parked();
            (hub, (), cx)
        };
        assert!(wait(cx) > 2);
        click(cx, "Load");
        hub.read_with(cx, |hub, _| assert_eq!(hub.area, Area::System));
        let before = LOOKS.get();
        assert_eq!(wait(cx), before);
    }
}
