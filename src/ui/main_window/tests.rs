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
