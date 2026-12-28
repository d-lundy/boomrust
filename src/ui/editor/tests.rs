//! Drives the editor window with keys and the mouse.

use std::rc::Rc;

use gpui::{
    Entity, EntityInputHandler, Modifiers, MouseButton, MouseDownEvent, TestAppContext,
    VisualTestContext,
};

use super::*;
use crate::core::frame::Background;
use crate::core::style::{Dash, Heads};
use crate::ui::{
    keys,
    outside::Outside,
    stand_in::{StandIn, check_controls, press},
};

const NONE: Modifiers = Modifiers {
    control: false,
    alt: false,
    shift: false,
    platform: false,
    function: false,
};
const GRAY: [u8; 4] = [100, 100, 100, 255];

struct Driver<'a> {
    editor: Entity<Editor>,
    outside: Rc<StandIn>,
    cx: &'a mut VisualTestContext,
}

fn open(cx: &mut TestAppContext) -> Driver<'_> {
    open_with(cx, StandIn::new())
}

/// A gray picture of 400 x 300 pixels, shown at 100%.
fn open_with(cx: &mut TestAppContext, outside: Rc<StandIn>) -> Driver<'_> {
    cx.update(keys::bind);
    let picture = Picture::new(400, 300, GRAY.repeat(400 * 300)).unwrap();
    let shared: Shared = outside.clone();
    let (editor, cx) = cx.add_window_view(|window, cx| Editor::new(picture, shared, window, cx));
    cx.simulate_resize(gpui::size(gpui::px(1000.0), gpui::px(700.0)));
    cx.run_until_parked();
    Driver {
        editor,
        outside,
        cx,
    }
}

impl Driver<'_> {
    fn read<R>(&mut self, f: impl FnOnce(&Editor) -> R) -> R {
        self.editor.read_with(self.cx, |editor, _| f(editor))
    }

    fn at(&mut self, x: f32, y: f32) -> gpui::Point<Pixels> {
        self.read(|editor| editor.to_window(point(x, y)))
    }

    /// Drags between two points of the picture.
    fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        let (from, to) = (self.at(from.0, from.1), self.at(to.0, to.1));
        let middle = gpui::point((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
        self.cx.simulate_mouse_down(from, MouseButton::Left, NONE);
        self.cx.simulate_mouse_move(middle, MouseButton::Left, NONE);
        self.cx.simulate_mouse_move(to, MouseButton::Left, NONE);
        self.cx.simulate_mouse_up(to, MouseButton::Left, NONE);
        self.cx.run_until_parked();
    }

    fn click(&mut self, x: f32, y: f32) {
        let at = self.at(x, y);
        self.cx.simulate_click(at, NONE);
        self.cx.run_until_parked();
    }

    /// The middle of a button.
    fn control(&mut self, name: &'static str) -> gpui::Point<gpui::Pixels> {
        self.cx.debug_bounds(name).unwrap().center()
    }

    fn double_click(&mut self, x: f32, y: f32) {
        self.click(x, y);
        let position = self.at(x, y);
        self.cx.simulate_event(MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: NONE,
            click_count: 2,
            first_mouse: false,
        });
        self.cx.simulate_mouse_up(position, MouseButton::Left, NONE);
        self.cx.run_until_parked();
    }

    fn keys(&mut self, keys: &'static str) {
        crate::ui::stand_in::keys(self.cx, keys);
        self.cx.run_until_parked();
    }

    fn type_in(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn shapes(&mut self) -> Vec<Shape> {
        self.read(|editor| {
            let items = &editor.document.state().items;
            items.iter().map(|item| item.shape.clone()).collect()
        })
    }

    fn text(&mut self) -> Option<String> {
        self.shapes().into_iter().find_map(|shape| match shape {
            Shape::Text { text, .. } => Some(text.to_string()),
            _ => None,
        })
    }

    fn status(&mut self) -> Option<(String, bool)> {
        self.read(|editor| {
            let status = editor.status.as_ref()?;
            Some((status.text.to_string(), status.is_error))
        })
    }

    /// Copies the picture and returns the pixel at a point.
    fn copied_pixel(&mut self, x: usize, y: usize) -> [u8; 4] {
        self.keys("cmd-c");
        let copied = self.outside.copied.borrow();
        let picture = copied.last().unwrap();
        let at = (y * picture.size().0 as usize + x) * 4;
        picture.rgba()[at..at + 4].try_into().unwrap()
    }
}

#[gpui::test]
fn every_tool_has_a_key(cx: &mut TestAppContext) {
    let mut app = open(cx);
    for (key, tool) in [
        ("p", Tool::PEN),
        ("h", Tool::HIGHLIGHTER),
        ("a", Tool::ARROW),
        ("l", Tool::LINE),
        ("r", Tool::RECTANGLE),
        ("t", Tool::TEXT),
        ("x", Tool::HIDE),
        ("e", Tool::ELLIPSE),
        ("n", Tool::MARKER),
        ("s", Tool::SPOTLIGHT),
        ("f", Tool::Frame),
        ("c", Tool::Crop),
        ("v", Tool::Select),
    ] {
        app.keys(key);
        assert_eq!(app.read(|editor| editor.tool), tool, "{key}");
    }
}

#[gpui::test]
fn dragging_draws_each_shape(cx: &mut TestAppContext) {
    let mut app = open(cx);
    for key in ["p", "h", "a", "r", "x"] {
        app.keys(key);
        app.drag((50.0, 50.0), (150.0, 120.0));
    }
    let shapes = app.shapes();
    assert!(matches!(&shapes[0], Shape::Pen { points } if points.len() == 3));
    assert!(matches!(&shapes[1], Shape::Highlighter { .. }));
    assert_eq!(
        shapes[2],
        Shape::Arrow {
            from: point(50.0, 50.0),
            to: point(150.0, 120.0),
            bend: None,
        }
    );
    assert_eq!(
        shapes[3],
        Shape::Rectangle {
            from: point(50.0, 50.0),
            to: point(150.0, 120.0)
        }
    );
    assert_eq!(
        shapes[4],
        Shape::Hide {
            area: Area::new(50, 50, 150, 120),
            cover: Cover::Solid,
            outside: false
        }
    );
    // Each is one undo step.
    for left in (0..5).rev() {
        app.keys("cmd-z");
        assert_eq!(app.shapes().len(), left);
    }
    app.keys("cmd-shift-z cmd-shift-z");
    assert_eq!(app.shapes().len(), 2);
}

#[gpui::test]
fn a_click_without_a_drag_draws_no_box(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r");
    app.click(50.0, 50.0);
    app.keys("x");
    app.click(50.0, 50.0);
    assert!(app.shapes().is_empty());
    assert!(!app.read(|editor| editor.document.can_undo()));
}

#[gpui::test]
fn an_item_can_be_moved_resized_copied_ordered_and_deleted(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    app.drag((50.0, 50.0), (100.0, 100.0));
    let area = |app: &mut Driver, index: usize| match app.shapes()[index] {
        Shape::Hide { area, .. } => area,
        _ => panic!("only boxes are drawn here"),
    };
    app.keys("v");
    app.drag((75.0, 75.0), (95.0, 85.0));
    assert_eq!(area(&mut app, 0), Area::new(70, 60, 120, 110));
    app.drag((120.0, 110.0), (150.0, 160.0));
    assert_eq!(area(&mut app, 0), Area::new(70, 60, 150, 160));
    app.keys("left shift-down alt-right alt-shift-up");
    assert_eq!(area(&mut app, 0), Area::new(69, 70, 150, 160));
    app.keys("cmd-d");
    assert_eq!(area(&mut app, 1), Area::new(81, 82, 162, 172));
    app.keys("cmd-[");
    assert_eq!(area(&mut app, 0), Area::new(81, 82, 162, 172));
    app.keys("cmd-]");
    assert_eq!(area(&mut app, 1), Area::new(81, 82, 162, 172));
    app.keys("backspace");
    assert_eq!(app.shapes().len(), 1);
    app.keys(". delete");
    assert!(app.shapes().is_empty());
}

#[gpui::test]
fn a_new_window_is_ready_to_draw_with_the_last_tool(cx: &mut TestAppContext) {
    let outside = StandIn::new();
    {
        let mut app = open_with(cx, outside.clone());
        app.drag((50.0, 50.0), (150.0, 120.0));
        assert!(matches!(app.shapes()[0], Shape::Arrow { .. }));
        app.keys("x v");
    }
    let mut app = open_with(cx, outside);
    assert_eq!(app.read(|editor| editor.tool), Tool::HIDE);
}

#[gpui::test]
fn a_new_shape_can_be_adjusted_at_once(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    app.drag((50.0, 50.0), (100.0, 100.0));
    let hidden = |app: &mut Driver, index: usize| match app.shapes()[index] {
        Shape::Hide { area, .. } => area,
        _ => panic!("only boxes are drawn here"),
    };
    // The middle moves it, a corner resizes it, and a drag elsewhere draws another one.
    app.drag((75.0, 75.0), (85.0, 75.0));
    assert_eq!(hidden(&mut app, 0), Area::new(60, 50, 110, 100));
    app.drag((110.0, 100.0), (130.0, 120.0));
    assert_eq!(hidden(&mut app, 0), Area::new(60, 50, 130, 120));
    app.drag((200.0, 200.0), (250.0, 250.0));
    assert_eq!(app.shapes().len(), 2);
    // Only the selected one is in the way of drawing.
    app.drag((70.0, 60.0), (90.0, 80.0));
    assert_eq!(app.shapes().len(), 3);
    // A click selects what is there.
    app.click(225.0, 225.0);
    assert_eq!(app.read(|editor| editor.tool), Tool::Select);
    app.keys("delete");
    assert_eq!(app.shapes().len(), 2);
    app.keys("cmd-z cmd-z cmd-z cmd-z cmd-z");
    assert_eq!(hidden(&mut app, 0), Area::new(50, 50, 100, 100));
}

#[gpui::test]
fn the_bar_stays_next_to_the_selected_item(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    assert!(app.cx.debug_bounds("Duplicate").is_none());
    app.drag((150.0, 50.0), (250.0, 100.0));
    assert!(app.cx.debug_bounds("Duplicate").is_none());
    app.click(200.0, 75.0);
    let at = app.control("Duplicate");
    let item = app.at(200.0, 100.0);
    assert!(at.y > item.y && at.y < item.y + gpui::px(60.0));
    // A click on the bar does not reach the picture under it.
    app.cx.simulate_click(at, NONE);
    app.cx.run_until_parked();
    assert_eq!(app.shapes().len(), 2);
    let at = app.control("Delete");
    app.cx.simulate_click(at, NONE);
    app.cx.run_until_parked();
    assert_eq!(app.shapes().len(), 1);

    // It stays inside the window, however large the item is.
    app.keys("x");
    app.drag((0.0, 0.0), (400.0, 300.0));
    app.keys("v cmd-= cmd-= cmd-= cmd-=");
    let place = app.read(|editor| editor.place.get().0);
    for name in ["Duplicate", "Delete"] {
        let bounds = app.cx.debug_bounds(name).unwrap();
        assert!(place.contains(&bounds.origin) && place.contains(&bounds.bottom_right()));
    }
}

#[gpui::test]
fn sizes_and_covers_can_be_clicked(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r");
    let at = app.control("Line width 8");
    app.cx.simulate_click(at, NONE);
    app.cx.run_until_parked();
    assert_eq!(app.read(|editor| editor.style().unwrap().size), 8.0);
    app.keys("x");
    assert!(app.cx.debug_bounds("Strength 8").is_none());
    let at = app.control("Blur");
    app.cx.simulate_click(at, NONE);
    app.cx.run_until_parked();
    assert!(app.cx.debug_bounds("Strength 8").is_some());
    app.drag((50.0, 50.0), (100.0, 100.0));
    assert!(matches!(
        app.shapes()[0],
        Shape::Hide {
            cover: Cover::Blur,
            ..
        }
    ));
}

#[gpui::test]
fn cropping_starts_with_everything(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("c");
    assert_eq!(
        app.read(|editor| editor.crop),
        Some(Area::new(0, 0, 400, 300))
    );
    // Nothing is cut, so Return changes nothing.
    app.keys("enter");
    assert_eq!(app.read(|editor| editor.tool), Tool::Crop);
    app.drag((400.0, 300.0), (300.0, 200.0));
    app.keys("escape");
    assert_eq!(
        app.read(|editor| editor.crop),
        Some(Area::new(0, 0, 400, 300))
    );
    app.drag((400.0, 300.0), (300.0, 200.0));
    let at = app.control("Rotate right");
    app.cx.simulate_click(at, NONE);
    app.cx.run_until_parked();
    assert_eq!(
        app.read(|editor| editor.crop.map(Area::size)),
        Some((300, 400))
    );
    app.keys("escape");
    assert_eq!(app.read(|editor| editor.tool), Tool::Select);
    assert_eq!(app.read(|editor| editor.crop), None);
}

#[gpui::test]
fn everything_fits_in_the_smallest_window(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.cx
        .simulate_resize(gpui::size(gpui::px(760.0), gpui::px(480.0)));
    for (key, controls) in [
        ("a", ["Undo", "Copy", "Line width 16", "Color as text"]),
        (
            "a",
            ["Solid line", "A tip at both ends", "More opaque", "Format"],
        ),
        (
            "r",
            ["Color inside", "Dotted line", "Rounder", "More opaque"],
        ),
        ("t", ["Red", "Font", "Italic", "Larger by one"]),
        (
            "t",
            ["Font", "Box behind the text", "More opaque", "Pin on top"],
        ),
        ("n", ["Red", "One less", "More opaque", "Larger by one"]),
        (
            "x",
            ["Solid box", "White", "Show all keys", "Color as text"],
        ),
        ("f", ["No frame", "Shadow", "One color", "Turn right"]),
        (
            "c",
            ["Rotate left", "Crop", "Copy text in the picture", "Reset"],
        ),
    ] {
        app.keys(key);
        if key == "f" {
            // The widest that these rows get.
            click_on(&mut app, "Ember");
            click_on(&mut app, "Your own background");
        }
        for name in controls {
            let bounds = app
                .cx
                .debug_bounds(name)
                .unwrap_or_else(|| panic!("{name}"));
            assert!(
                bounds.bottom() <= gpui::px(480.0),
                "{name} is cut off: {bounds:?}"
            );
            assert!(
                bounds.left() >= gpui::px(0.0) && bounds.right() <= gpui::px(760.0),
                "{name} is cut off: {bounds:?}"
            );
        }
    }
}

/// With and without "Save As…", and with a short and a long size of the picture.
#[gpui::test]
fn nothing_in_the_title_bar_overlaps(cx: &mut TestAppContext) {
    let widths = [760.0, 800.0, 850.0, 900.0, 950.0, 1000.0, 1100.0, 1300.0];
    for (width, height, has_folder) in [(400, 300, false), (400, 300, true), (12000, 1000, true)] {
        let app = open(cx);
        let pixels = GRAY.repeat(width as usize * height as usize);
        let picture = Picture::new(width, height, pixels).unwrap();
        app.editor.update(app.cx, |editor, cx| {
            editor.document = Document::new(picture);
            editor.settings.folder = has_folder.then(|| "folder".into());
            // The widest name.
            editor.settings.format = Format::WebP;
            cx.notify();
        });
        let mut before = 0;
        for wide in widths {
            app.cx
                .simulate_resize(gpui::size(gpui::px(wide), gpui::px(480.0)));
            app.cx.run_until_parked();
            let mut end = gpui::px(0.0);
            let mut shown = 0;
            for name in [
                "boomrust",
                "Undo",
                "Redo",
                "Zoom out",
                "Zoom in",
                "dimensions",
                "Show all keys",
                "Copy text in the picture",
                "Pin on top",
                "Save",
                "Format",
                "Save As…",
                "Copy",
                "Minimize",
                "Maximize",
                "Close window",
            ] {
                let Some(bounds) = app.cx.debug_bounds(name) else {
                    let may_go = match name {
                        "boomrust" | "dimensions" => wide < 1300.0,
                        "Save As…" => !has_folder,
                        "Minimize" | "Maximize" | "Close window" => !cfg!(windows),
                        _ => false,
                    };
                    assert!(may_go, "{name} is missing at {wide}");
                    continue;
                };
                assert!(bounds.left() >= end, "{name} is covered at {wide}");
                end = bounds.right();
                shown += 1;
            }
            assert!(end <= gpui::px(wide), "cut off at {wide}");
            assert!(shown >= before, "a wider window shows less at {wide}");
            before = shown;
        }
    }
}

#[gpui::test]
fn hidden_pixels_are_gone_from_the_copy(cx: &mut TestAppContext) {
    let mut app = open(cx);
    assert_eq!(app.copied_pixel(75, 75), GRAY);
    app.keys("x");
    app.drag((50.0, 50.0), (100.0, 100.0));
    assert_eq!(app.copied_pixel(75, 75), [0, 0, 0, 255]);
    assert_eq!(app.copied_pixel(101, 101), GRAY);
    assert_eq!(app.status(), Some(("Copied".into(), false)));
}

#[gpui::test]
fn color_and_size_are_remembered_for_each_tool(cx: &mut TestAppContext) {
    let outside = StandIn::new();
    {
        let mut app = open_with(cx, outside.clone());
        app.keys("r");
        app.editor
            .update(app.cx, |editor, cx| editor.set_color([0, 122, 255], cx));
        app.keys("] ]");
        app.drag((50.0, 50.0), (150.0, 150.0));
        assert_eq!(app.copied_pixel(50, 100), [0, 122, 255, 255]);
    }
    let settings = outside.settings_file().load().settings;
    let style = settings.tool(settings::Tool::Rectangle);
    assert_eq!((style.color, style.size), ([0, 122, 255], 8.0));
    assert_eq!(
        settings.tool(settings::Tool::Arrow),
        Settings::default().tool(settings::Tool::Arrow)
    );
    let mut app = open_with(cx, outside);
    app.keys("r");
    assert_eq!(app.read(|editor| editor.style().unwrap().size), 8.0);
}

#[gpui::test]
fn shapes_stay_wherever_the_drag_starts(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    app.drag((50.3, 50.3), (150.3, 120.3));
    app.keys("a");
    app.drag((50.0, 100.0), (180.0, 99.0));
    app.keys("r");
    app.drag((150.0, 40.0), (50.0, 40.6));
    assert_eq!(app.shapes().len(), 3);
    // A click still draws nothing.
    app.drag((60.4, 60.4), (60.6, 60.6));
    assert_eq!(app.shapes().len(), 3);
}

#[gpui::test]
fn clicking_a_control_does_not_stop_typing(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("t");
    app.click(50.0, 60.0);
    app.type_in("ab");
    app.editor.update_in(app.cx, |editor, window, _| {
        assert!(editor.focus.is_focused(window));
    });
    let at = app.control("Blue");
    app.cx.simulate_click(at, NONE);
    app.type_in("cd");
    assert_eq!(app.text().as_deref(), Some("abcd"));
    assert_eq!(
        app.read(|editor| editor.document.state().items[0].color),
        [0, 122, 255]
    );
}

#[gpui::test]
fn the_keys_panel_keeps_keys_from_the_picture(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r");
    app.drag((50.0, 50.0), (150.0, 150.0));
    app.keys("v");
    app.click(50.0, 100.0);
    app.keys("? backspace cmd-d left tab cmd-z");
    assert!(app.read(|editor| editor.shows_keys));
    assert_eq!(app.shapes().len(), 1);
    app.keys("escape");
    assert!(!app.read(|editor| editor.shows_keys));
    app.keys("? ? backspace");
    assert!(app.shapes().is_empty());
}

#[gpui::test]
fn panning_ends_when_the_focus_moves(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("space");
    assert!(app.read(|editor| editor.holds_space));
    app.keys("tab");
    assert!(!app.read(|editor| editor.holds_space));
}

#[gpui::test]
fn the_style_of_a_selected_item_changes(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    app.drag((50.0, 50.0), (100.0, 100.0));
    app.keys("v");
    app.click(75.0, 75.0);
    app.editor
        .update(app.cx, |editor, cx| editor.set_cover(Cover::Blur, cx));
    assert!(matches!(
        app.shapes()[0],
        Shape::Hide {
            cover: Cover::Blur,
            ..
        }
    ));
    app.keys("cmd-z");
    assert!(matches!(
        app.shapes()[0],
        Shape::Hide {
            cover: Cover::Solid,
            ..
        }
    ));
}

#[gpui::test]
fn text_can_be_typed_and_edited_again(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("t");
    app.click(50.0, 60.0);
    // These letters are also the keys of tools.
    app.type_in("pave");
    app.keys("enter");
    app.type_in("x");
    assert_eq!(app.text().as_deref(), Some("pave\nx"));
    assert_eq!(app.read(|editor| editor.tool), Tool::TEXT);
    app.keys("up home shift-right backspace escape");
    assert_eq!(app.text().as_deref(), Some("ave\nx"));
    assert!(app.read(|editor| editor.typing.is_none()));

    app.keys("v");
    app.double_click(60.0, 60.0);
    assert!(app.read(|editor| editor.typing.is_some()));
    app.keys("cmd-a");
    app.type_in("new");
    app.keys("cmd-enter");
    assert_eq!(app.text().as_deref(), Some("new"));
    app.keys("cmd-z");
    assert_eq!(app.text().as_deref(), Some("ave\nx"));
    app.keys("cmd-z");
    assert_eq!(app.text(), None);
}

#[gpui::test]
fn empty_text_leaves_nothing(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("t");
    app.click(50.0, 60.0);
    app.type_in("  ");
    app.click(300.0, 200.0);
    assert!(app.shapes().is_empty());
    assert!(!app.read(|editor| editor.document.can_undo()));
}

#[gpui::test]
fn letters_can_be_cut_and_pasted(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("t");
    app.click(50.0, 60.0);
    app.type_in("one two");
    app.keys("shift-left shift-left shift-left cmd-x cmd-up cmd-v");
    assert_eq!(app.text().as_deref(), Some("twoone "));
    app.keys("shift-right cmd-c cmd-v cmd-v");
    assert_eq!(
        app.text().as_deref(),
        Some("twooone "),
        "⌘C copies letters here"
    );
    assert!(app.outside.copied.borrow().is_empty());
}

/// What an input method for Japanese does.
#[gpui::test]
fn an_input_method_can_write(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("t");
    app.click(50.0, 60.0);
    app.type_in("a👍");
    let editor = app.editor.clone();
    app.cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            editor.replace_and_mark_text_in_range(None, "に", None, window, cx);
            editor.replace_and_mark_text_in_range(None, "にほん", Some(1..2), window, cx);
            assert_eq!(editor.marked_text_range(window, cx), Some(3..6));
            assert_eq!(
                editor.selected_text_range(false, window, cx).unwrap().range,
                4..5
            );
            let place = Bounds::default();
            let list = editor.bounds_for_range(3..6, place, window, cx).unwrap();
            let start = editor.bounds_for_range(0..1, place, window, cx).unwrap();
            assert!(list.left() > start.left());
            editor.replace_text_in_range(None, "日本", window, cx);
            assert_eq!(editor.marked_text_range(window, cx), None);
            let mut adjusted = None;
            assert_eq!(
                editor
                    .text_for_range(1..4, &mut adjusted, window, cx)
                    .as_deref(),
                Some("👍日")
            );
        });
    });
    app.cx.run_until_parked();
    assert_eq!(app.text().as_deref(), Some("a👍日本"));
}

/// The corners of a small item must not get in the way of moving it.
#[gpui::test]
fn a_small_item_can_be_moved_by_its_middle(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    app.drag((50.0, 50.0), (62.0, 62.0));
    app.keys("v");
    app.click(56.0, 56.0);
    app.drag((56.0, 56.0), (76.0, 56.0));
    assert!(matches!(
        app.shapes()[0],
        Shape::Hide { area, .. } if area == Area::new(70, 50, 82, 62)
    ));
}

#[gpui::test]
fn turned_text_can_still_be_edited(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("t");
    app.click(50.0, 60.0);
    app.type_in("Hello world");
    app.keys("escape cmd-r v");
    let (low, high) = app.read(|editor| editor.document.state().items[0].bounds());
    assert!(high.y - low.y > high.x - low.x, "the text runs down");
    // Turned to the right, the text ends at the bottom.
    app.double_click(f32::midpoint(low.x, high.x), high.y - 1.0);
    app.type_in("!");
    assert_eq!(app.text().as_deref(), Some("Hello world!"));
    let (from, to) = app.read(|editor| editor.caret().unwrap());
    assert!((from.y - to.y).abs() < 0.01, "the cursor lies on its side");
}

#[gpui::test]
fn cropping_keeps_the_chosen_part(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("c");
    app.drag((100.0, 100.0), (200.0, 150.0));
    app.keys("right alt-shift-down");
    app.drag((101.0, 100.0), (91.0, 90.0));
    assert_eq!(
        app.read(|editor| editor.crop),
        Some(Area::new(91, 90, 201, 160))
    );
    app.keys("enter");
    assert_eq!(
        app.read(|editor| editor.document.state().crop),
        Area::new(91, 90, 201, 160)
    );
    app.keys("cmd-c");
    assert_eq!(app.outside.copied.borrow()[0].size(), (110, 70));
    app.keys("cmd-z");
    assert_eq!(
        app.read(|editor| editor.document.state().crop.size()),
        (400, 300)
    );
}

#[gpui::test]
fn everything_can_be_added_without_a_mouse(cx: &mut TestAppContext) {
    let mut app = open(cx);
    for key in ["p", "h", "a", "r", "x", "e", "n", "s"] {
        app.keys(key);
        app.keys("enter right");
        assert!(app.read(|editor| editor.selected.is_some()));
    }
    app.keys("t enter");
    app.type_in("hi");
    app.keys("escape");
    assert_eq!(app.shapes().len(), 9);
    app.keys("c alt-left enter");
    assert_eq!(
        app.read(|editor| editor.document.state().crop.size()),
        (399, 300)
    );
}

#[gpui::test]
fn turning_and_flipping(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    app.drag((0.0, 0.0), (50.0, 50.0));
    app.keys("cmd-r");
    app.keys("cmd-c");
    assert_eq!(app.outside.copied.borrow()[0].size(), (300, 400));
    assert_eq!(app.copied_pixel(290, 10), [0, 0, 0, 255]);
    app.keys("cmd-shift-h");
    assert_eq!(app.copied_pixel(10, 10), [0, 0, 0, 255]);
    app.keys("cmd-shift-v");
    assert_eq!(app.copied_pixel(10, 390), [0, 0, 0, 255]);
    app.keys("cmd-l");
    assert_eq!(
        app.outside.copied.borrow().last().unwrap().size(),
        (300, 400)
    );
    assert_eq!(app.copied_pixel(390, 290), [0, 0, 0, 255]);
}

#[gpui::test]
fn zooming_and_panning(cx: &mut TestAppContext) {
    let mut app = open(cx);
    let scale = |app: &mut Driver| app.read(|editor| editor.view.scale());
    assert_eq!(scale(&mut app), 1.0);
    app.keys("cmd-= cmd-=");
    assert_eq!(scale(&mut app), 2.0);
    app.keys("cmd--");
    assert_eq!(scale(&mut app), 1.5);
    app.keys("cmd-= cmd-= cmd-= cmd-=");
    assert_eq!(scale(&mut app), 8.0);
    let before = app.at(200.0, 150.0);
    app.keys("space");
    app.read(|editor| assert!(editor.holds_space));
    app.drag((200.0, 150.0), (210.0, 155.0));
    let after = app.at(200.0, 150.0);
    assert!(after.x > before.x && after.y > before.y);
    assert!(app.shapes().is_empty());
    app.keys("cmd-0");
    assert_eq!(scale(&mut app), 1.0);
    app.keys("cmd-9");
    app.read(|editor| assert!(editor.view.is_fitted()));
}

#[gpui::test]
fn saving_asks_for_a_place_or_uses_the_folder(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("cmd-s");
    assert!(app.outside.sent.borrow().is_empty(), "the user cancelled");
    let chosen = app.outside.folder.path().join("chosen.jpg");
    *app.outside.save_as.borrow_mut() = Some(chosen.clone());
    app.keys("cmd-s");
    assert_eq!(
        app.outside.sent.borrow()[..],
        [FromWindow::Saved(chosen.clone())]
    );
    assert_eq!(files::open(&chosen).unwrap().size(), (400, 300));

    let folder = app.outside.folder.path().join("shots");
    std::fs::create_dir(&folder).unwrap();
    let file = app.outside.settings_file();
    file.save(&Change::Folder(Some(folder.clone()))).unwrap();
    // The second one starts once the first is done.
    app.keys("cmd-s");
    app.keys("cmd-s");
    let mut names: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            // The format is the one from the dialog.
            "boomrust 2026-01-02 at 03.04.05 2.jpg",
            "boomrust 2026-01-02 at 03.04.05.jpg"
        ]
    );
    assert_eq!(app.status(), Some(("Saved".into(), false)));
}

#[gpui::test]
fn failures_give_a_reason(cx: &mut TestAppContext) {
    let mut app = open(cx);
    *app.outside.fails.borrow_mut() = true;
    app.keys("cmd-c");
    let (text, is_error) = app.status().unwrap();
    assert!(is_error && text.contains("it is only a test"));
    *app.outside.save_as.borrow_mut() = Some("/nowhere/at/all.png".into());
    app.keys("cmd-s");
    let (text, is_error) = app.status().unwrap();
    assert!(is_error && text.contains("could not be saved"));
}

#[gpui::test]
fn text_in_the_picture_is_copied(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("cmd-shift-c");
    assert_eq!(app.outside.copied_text.borrow()[..], ["400 wide"]);
    assert_eq!(app.status(), Some(("Text copied".into(), false)));
}

#[gpui::test]
fn closing_asks_only_about_unsaved_changes(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r");
    app.drag((50.0, 50.0), (150.0, 120.0));
    assert!(!app.cx.simulate_close());
    app.cx.run_until_parked();
    assert!(app.cx.has_pending_prompt());
    app.cx.simulate_prompt_answer("Cancel");
    app.cx.run_until_parked();
    assert_eq!(app.shapes().len(), 1);
    // After copying there is nothing to lose.
    app.keys("cmd-c");
    assert!(app.cx.simulate_close());

    app.keys("cmd-z");
    let path = app.outside.folder.path().join("last.png");
    *app.outside.save_as.borrow_mut() = Some(path.clone());
    app.keys("cmd-w");
    app.cx.simulate_prompt_answer("Save");
    app.cx.run_until_parked();
    assert!(path.exists());
    assert!(app.cx.windows().is_empty());
}

/// As on Linux, where boomrust draws the question itself, and on most desktops also the buttons of
/// the window.
fn draw_everything(app: &mut Driver) {
    app.cx
        .update(|_, cx| cx.set_prompt_builder(crate::ui::question::ask));
    let window = app.cx.window_handle();
    let decorations = gpui::Decorations::Client {
        tiling: gpui::Tiling::default(),
    };
    app.cx
        .simulate_window_decorations_change(window, decorations);
    app.cx.run_until_parked();
}

/// Something to do, with a name for messages.
type Step = (&'static str, fn(&mut Driver));

fn is_asking(app: &mut Driver) -> bool {
    app.cx.update(|window, _| window.has_active_prompt())
}

#[gpui::test]
fn no_key_gets_past_the_question(cx: &mut TestAppContext) {
    let mut app = open(cx);
    draw_everything(&mut app);
    app.keys("r");
    app.drag((50.0, 50.0), (150.0, 120.0));
    let ways: [Step; 3] = [
        ("key", |app| app.keys("cmd-w")),
        ("system", |app| assert!(!app.cx.simulate_close())),
        ("button", |app| {
            let at = app.control("Close window");
            app.cx.simulate_click(at, NONE);
        }),
    ];
    let states: [Step; 5] = [
        ("drawn", |_| {}),
        ("selected", |app| {
            app.keys("v");
            app.click(50.0, 80.0);
        }),
        ("typing", |app| {
            app.keys("t");
            app.click(200.0, 200.0);
            app.type_in("a");
        }),
        ("all keys", |app| app.keys("?")),
        ("menu", |app| {
            let at = app.control("Format");
            app.cx.simulate_click(at, NONE);
        }),
    ];
    for (state, prepare) in states {
        for (way, close) in ways {
            // On Windows, the system does this for the button.
            if cfg!(windows) && way == "button" {
                continue;
            }
            let context = format!("{state}, {way}");
            prepare(&mut app);
            app.cx.run_until_parked();
            close(&mut app);
            app.cx.run_until_parked();
            assert!(is_asking(&mut app), "{context}");
            let look = |app: &mut Driver| {
                let copied = app.outside.copied.borrow().len();
                let looks = app.read(|editor| {
                    let state = editor.document.state().clone();
                    (state, editor.tool, editor.selected, editor.shows_keys)
                });
                (looks, app.read(|editor| editor.settings.clone()), copied)
            };
            let before = look(&mut app);
            // `press` also lets the key go, which is what a button waits for.
            for key in [
                "v",
                "p",
                "r",
                "f",
                "x",
                "1",
                "delete",
                "left",
                "cmd-z",
                "cmd-shift-z",
                "cmd-c",
                "cmd-v",
                "cmd-s",
                "cmd-d",
                "cmd-a",
                "cmd-r",
                "cmd-=",
                "?",
                "tab",
                "r",
                "shift-tab",
            ] {
                press(app.cx, keys::native(key));
                app.cx.run_until_parked();
                assert!(is_asking(&mut app), "{context}: {key} answered");
                assert!(look(&mut app) == before, "{context}: {key} got through");
            }
            press(app.cx, "escape");
            app.cx.run_until_parked();
            assert!(!is_asking(&mut app), "{context}: Esc");
            assert!(look(&mut app) == before, "{context}: Esc got through");
            // Now keys work again.
            app.keys("escape escape escape p");
            assert!(
                app.read(|editor| editor.tool == Tool::PEN),
                "{context}: after"
            );
        }
    }
}

#[gpui::test]
fn the_question_is_answered_with_the_keyboard(cx: &mut TestAppContext) {
    for (keys, saves) in [
        (&["enter"][..], true),
        (&["tab", "enter"], true),
        (&["tab", "tab", "enter"], false),
        (&["shift-tab", "shift-tab", "space"], false),
    ] {
        let mut app = open(cx);
        draw_everything(&mut app);
        let path = app.outside.folder.path().join("last.png");
        *app.outside.save_as.borrow_mut() = Some(path.clone());
        app.keys("r");
        app.drag((50.0, 50.0), (150.0, 120.0));
        app.keys("cmd-w");
        for key in keys {
            app.cx.simulate_keystrokes(key);
            // Enter without a chosen button has closed the window by now.
            if !app.cx.windows().is_empty() {
                app.cx.simulate_event(gpui::KeyUpEvent {
                    keystroke: gpui::Keystroke::parse(key).unwrap(),
                });
            }
            app.cx.run_until_parked();
        }
        assert_eq!(path.exists(), saves, "{keys:?}");
        assert!(app.cx.windows().is_empty(), "{keys:?}");
    }
}

#[gpui::test]
fn closing_without_saving(cx: &mut TestAppContext) {
    let app = open(cx);
    crate::ui::stand_in::keys(app.cx, "cmd-r cmd-w");
    app.cx.simulate_prompt_answer("Don't Save");
    app.cx.run_until_parked();
    assert!(app.cx.windows().is_empty());
}

#[gpui::test]
fn every_control_is_reachable_with_tab_and_has_a_name(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    app.drag((50.0, 50.0), (100.0, 100.0));
    app.keys("v");
    app.click(75.0, 75.0);
    check_controls(app.cx, 35);

    // Going back from the picture, the title bar comes first: Copy, format, Save, pin, text, keys, zoom.
    for _ in 0..9 {
        app.keys("shift-tab");
    }
    press(app.cx, "enter");
    assert_eq!(app.read(|editor| editor.view.scale()), 0.75);
    app.keys("tab tab");
    press(app.cx, "space");
    assert_eq!(app.read(|editor| editor.view.scale()), 1.0);
    app.keys("escape . left");
    assert!(matches!(
        app.shapes()[0],
        Shape::Hide { area, .. } if area.left == 49
    ));
}

#[gpui::test]
fn the_key_panel_lists_everything_and_closes(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("?");
    app.cx.simulate_accessibility_activation();
    app.cx.update(|window, _| window.refresh());
    app.cx.run_until_parked();
    let tree = app
        .cx
        .update(|window, _| window.debug_a11y_tree_json())
        .unwrap();
    for (_, commands) in keys::COMMANDS {
        for command in *commands {
            assert!(tree.contains(command.name), "{} is missing", command.name);
        }
    }
    app.keys("escape");
    assert!(!app.read(|editor| editor.shows_keys));
}

#[gpui::test]
fn numbers_count_up_and_can_be_placed_with_a_click(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("n");
    app.click(50.0, 50.0);
    app.click(150.0, 50.0);
    app.drag((250.0, 50.0), (250.0, 150.0));
    let numbers: Vec<_> = app
        .shapes()
        .iter()
        .map(|shape| match shape {
            Shape::Marker { at, number } => (at.x.round(), at.y.round(), *number),
            _ => panic!("only numbers were added"),
        })
        .collect();
    assert_eq!(
        numbers,
        [(50.0, 50.0, 1), (150.0, 50.0, 2), (250.0, 150.0, 3)]
    );
    app.keys("cmd-d");
    assert!(matches!(app.shapes()[3], Shape::Marker { number: 4, .. }));
    // Its edge has its color.
    assert_eq!(app.copied_pixel(36, 50), [255, 59, 48, 255]);
}

#[gpui::test]
fn a_spotlight_darkens_only_the_rest(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("s");
    app.drag((50.0, 50.0), (150.0, 150.0));
    app.keys("escape s");
    app.drag((200.0, 50.0), (250.0, 150.0));
    assert_eq!(app.copied_pixel(100, 100), GRAY);
    assert_eq!(app.copied_pixel(225, 100), GRAY);
    // Two of them do not make it darker still.
    assert_eq!(app.copied_pixel(175, 100), [41, 41, 41, 255]);
    app.keys("cmd-z cmd-z");
    assert_eq!(app.copied_pixel(175, 100), GRAY);
}

#[gpui::test]
fn a_frame_goes_around_the_picture(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("f");
    let at = app.control("Paper");
    app.cx.simulate_click(at, NONE);
    app.cx.run_until_parked();
    assert_eq!(app.copied_pixel(0, 0), [255, 255, 255, 255]);
    let size = app.outside.copied.borrow().last().unwrap().size();
    assert_eq!(size, (464, 364));
    assert_eq!(app.copied_pixel(232, 182), GRAY);
    let at = app.control("Large padding");
    app.cx.simulate_click(at, NONE);
    app.cx.run_until_parked();
    app.keys("cmd-c");
    let size = app.outside.copied.borrow().last().unwrap().size();
    assert_eq!(size, (512, 412));
    // Cropping shows the picture alone, and the frame fits the new size.
    app.keys("c");
    assert_eq!(app.read(Editor::shown_area), Area::new(0, 0, 400, 300));
    app.drag((400.0, 300.0), (200.0, 200.0));
    app.keys("enter cmd-c");
    let size = app.outside.copied.borrow().last().unwrap().size();
    assert_eq!(size, (256, 256));
    app.keys("cmd-z cmd-z cmd-z cmd-c");
    let size = app.outside.copied.borrow().last().unwrap().size();
    assert_eq!(size, (400, 300));
}

#[gpui::test]
fn another_image_can_be_pasted_and_dropped(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("cmd-v");
    assert!(app.status().unwrap().1, "there is nothing to paste");
    let red = Picture::new(1000, 100, [255, 0, 0, 255].repeat(100_000)).unwrap();
    app.outside.copied.borrow_mut().push(red.clone());
    app.keys("cmd-v");
    // Small enough to see all of it, with the same proportions.
    assert_eq!(app.copied_pixel(200, 150), [255, 0, 0, 255]);
    assert_eq!(app.copied_pixel(200, 130), GRAY);
    assert_eq!(app.copied_pixel(30, 150), GRAY);
    app.keys("cmd-r");
    assert_eq!(app.copied_pixel(150, 50), [255, 0, 0, 255]);
    app.keys("cmd-z delete");
    assert!(app.shapes().is_empty());

    let path = app.outside.folder.path().join("red.png");
    let png = files::encode(&red, files::Format::Png, 0).unwrap();
    std::fs::write(&path, png).unwrap();
    let place = app.at(100.0, 50.0);
    let paths = gpui::ExternalPaths([path.clone()].into_iter().collect());
    for event in [
        gpui::FileDropEvent::Entered {
            position: place,
            paths,
        },
        gpui::FileDropEvent::Submit { position: place },
    ] {
        app.cx.simulate_event(event);
        app.cx.run_until_parked();
    }
    assert!(matches!(
        app.shapes()[..],
        [Shape::Image { from, .. }] if from.x < 0.0
    ));
    // A file that is no picture gives a reason.
    std::fs::write(&path, "no picture").unwrap();
    app.editor.update_in(app.cx, |editor, window, cx| {
        editor.insert_files(vec![path], None, window, cx);
    });
    app.cx.run_until_parked();
    assert!(app.status().unwrap().1);
}

#[gpui::test]
fn a_color_can_be_taken_from_the_picture(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r i");
    app.click(50.0, 50.0);
    assert!(app.shapes().is_empty());
    assert_eq!(
        app.read(|editor| editor.style().unwrap().color),
        [100, 100, 100]
    );
    // With nothing to color, it is copied.
    app.keys("v i");
    app.click(50.0, 50.0);
    assert_eq!(*app.outside.copied_text.borrow(), ["#646464"]);
    app.keys("i escape");
    assert!(!app.read(|editor| editor.is_picking_color));
}

fn click_on(app: &mut Driver, name: &'static str) {
    let at = app.control(name);
    app.cx.simulate_click(at, NONE);
    app.cx.run_until_parked();
}

#[gpui::test]
fn a_color_can_be_copied_even_where_it_could_be_used(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r i");
    let at = app.at(50.0, 50.0);
    let alt = Modifiers { alt: true, ..NONE };
    app.cx.simulate_click(at, alt);
    app.cx.run_until_parked();
    assert_eq!(*app.outside.copied_text.borrow(), ["#646464"]);
    assert_eq!(
        app.read(|editor| editor.style().unwrap().color),
        [255, 59, 48]
    );
}

#[gpui::test]
fn any_color_can_be_typed(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r");
    app.drag((50.0, 50.0), (150.0, 120.0));
    let color = |app: &mut Driver| app.read(|editor| editor.style().unwrap().color);
    click_on(&mut app, "Color as text");
    // Letters that are keys of tools elsewhere, and one that is no digit.
    app.keys("a b c x d e f enter");
    assert_eq!(color(&mut app), [0xab, 0xcd, 0xef]);
    assert_eq!(app.read(|editor| editor.tool), Tool::RECTANGLE);
    assert_eq!(
        app.read(|editor| editor.document.state().items[0].color),
        [0xab, 0xcd, 0xef]
    );
    // The tool keys work again.
    app.keys("e");
    assert_eq!(app.read(|editor| editor.tool), Tool::ELLIPSE);
    // Half a color and Escape change nothing.
    let before = color(&mut app);
    click_on(&mut app, "Color as text");
    app.keys("1 2 enter");
    assert_eq!(color(&mut app), before);
    click_on(&mut app, "Color as text");
    app.keys("1 2 3 4 5 6 escape");
    assert_eq!(color(&mut app), before);
    // Three digits, and a click elsewhere instead of Return.
    click_on(&mut app, "Color as text");
    app.keys("f 8 0");
    app.click(300.0, 200.0);
    assert_eq!(color(&mut app), [255, 136, 0]);
    click_on(&mut app, "Color as text");
    app.cx
        .write_to_clipboard(gpui::ClipboardItem::new_string(" #010203\n".into()));
    app.keys("cmd-v enter");
    assert_eq!(color(&mut app), [1, 2, 3]);
    assert!(app.outside.copied.borrow().is_empty());
}

#[gpui::test]
fn a_frame_can_have_any_background(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("f");
    let background = |app: &mut Driver| app.read(|e| e.document.state().frame.unwrap().background);
    click_on(&mut app, "No background");
    assert_eq!(app.copied_pixel(0, 0), [0; 4]);
    click_on(&mut app, "Your own background");
    click_on(&mut app, "One color");
    click_on(&mut app, "First color");
    app.keys("1 0 2 0 3 0 enter");
    assert_eq!(app.copied_pixel(0, 0), [16, 32, 48, 255]);
    click_on(&mut app, "Two colors");
    click_on(&mut app, "Second color");
    app.keys("f f f f f f enter");
    click_on(&mut app, "Turn right");
    let own = Background::Gradient {
        from: [16, 32, 48],
        to: [255; 3],
        angle: 150,
    };
    assert_eq!(background(&mut app), own);
    for _ in 0..11 {
        click_on(&mut app, "Turn left");
    }
    assert!(matches!(
        background(&mut app),
        Background::Gradient { angle: 345, .. }
    ));
    // Another tool puts the second row away.
    app.keys("v");
    assert!(app.cx.debug_bounds("Turn right").is_none());
}

#[gpui::test]
fn everything_around_an_area_can_be_hidden(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("x");
    click_on(&mut app, "Hide everything around it");
    app.drag((100.0, 100.0), (200.0, 200.0));
    assert_eq!(app.copied_pixel(150, 150), GRAY);
    assert_eq!(app.copied_pixel(50, 50), [0, 0, 0, 255]);
    // The switch also changes the area that is selected.
    click_on(&mut app, "Hide everything around it");
    assert_eq!(app.copied_pixel(150, 150), [0, 0, 0, 255]);
    assert_eq!(app.copied_pixel(50, 50), GRAY);
}

#[gpui::test]
fn a_crop_can_keep_a_shape_and_be_reset(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("c");
    click_on(&mut app, "16 to 9");
    assert_eq!(
        app.read(|editor| editor.crop),
        Some(Area::new(0, 37, 400, 262))
    );
    app.keys("alt-left");
    let size = app.read(|editor| editor.crop.unwrap().size());
    assert_eq!(size, (384, 216));
    app.drag((10.0, 10.0), (170.0, 60.0));
    assert_eq!(app.read(|editor| editor.crop.unwrap().size()), (160, 90));
    app.keys("enter cmd-r cmd-shift-h");
    assert_eq!(
        app.read(|editor| editor.document.state().crop.size()),
        (90, 160)
    );
    app.keys("cmd-alt-r");
    assert_eq!(
        app.read(|editor| editor.document.state().crop),
        Area::new(0, 0, 400, 300)
    );
    app.keys("cmd-z");
    assert_eq!(
        app.read(|editor| editor.document.state().crop.size()),
        (90, 160)
    );
}

#[gpui::test]
fn save_as_asks_even_with_a_folder(cx: &mut TestAppContext) {
    let outside = StandIn::new();
    let folder = outside.folder.path().join("shots");
    std::fs::create_dir(&folder).unwrap();
    let file = outside.settings_file();
    file.save(&Change::Folder(Some(folder.clone()))).unwrap();
    file.save(&Change::Switch(settings::Switch::Confirmations, false))
        .unwrap();
    let mut app = open_with(cx, outside.clone());
    let path = outside.folder.path().join("own.jpg");
    *outside.save_as.borrow_mut() = Some(path.clone());
    app.keys("cmd-s");
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    assert!(!path.exists());
    assert_eq!(app.status(), None, "confirmations are off");
    click_on(&mut app, "Save As…");
    assert!(path.exists());
    let saved = file.load().settings;
    assert_eq!(saved.last_folder.as_deref(), Some(outside.folder.path()));
    assert_eq!(saved.format, files::Format::Png, "it belongs to the folder");
    // Without a folder, the dialog starts where it was, with the same format.
    file.save(&Change::Folder(None)).unwrap();
    app.keys("cmd-s");
    assert_eq!(
        outside.asked_in.borrow().as_deref(),
        Some(outside.folder.path())
    );
    assert_eq!(file.load().settings.format, files::Format::Jpeg);
    // Errors show anyway.
    *outside.save_as.borrow_mut() = Some("/nowhere/at/all.png".into());
    app.keys("cmd-shift-s");
    assert!(app.status().unwrap().1);
}

#[test]
fn shift_makes_shapes_straight() {
    let start = point(10.0, 10.0);
    assert_eq!(straight(start, point(30.0, 15.0), false), point(30.0, 30.0));
    assert_eq!(straight(start, point(0.0, 15.0), false), point(0.0, 20.0));
    let flat = straight(start, point(50.0, 13.0), true);
    assert!((flat.x - 50.0).abs() < 0.01 && (flat.y - 10.0).abs() < 0.01);
}

#[gpui::test]
fn any_size_can_be_typed(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r");
    app.drag((50.0, 50.0), (150.0, 120.0));
    let size = |app: &mut Driver| app.read(|editor| editor.style().unwrap().size);
    click_on(&mut app, "Size");
    app.keys("3 r 7 enter");
    assert_eq!(size(&mut app), 37.0);
    assert_eq!(app.read(|e| e.document.state().items[0].size), 37.0);
    assert_eq!(
        app.outside
            .settings_file()
            .load()
            .settings
            .tool(settings::Tool::Rectangle)
            .size,
        37.0
    );
    click_on(&mut app, "Larger by one");
    assert_eq!(size(&mut app), 38.0);
    click_on(&mut app, "Smaller by one");
    click_on(&mut app, "Smaller by one");
    assert_eq!(size(&mut app), 36.0);
    // Arrow keys change it too, and the field stays open.
    click_on(&mut app, "Size");
    app.keys("up shift-up down backspace");
    app.keys("5 enter");
    assert_eq!(size(&mut app), 5.0);
    // Too large, too small, nothing, and Escape.
    for (keys, after) in [
        ("9 9 9 9 9 enter", 400.0),
        ("0 enter", 1.0),
        ("backspace enter", 1.0),
        ("8 escape", 1.0),
    ] {
        click_on(&mut app, "Size");
        app.keys(keys);
        assert_eq!(size(&mut app), after, "{keys}");
    }
    // Changing over to another field uses what was typed in the first.
    click_on(&mut app, "Size");
    app.keys("1 2");
    click_on(&mut app, "Color as text");
    app.keys("escape");
    assert_eq!(size(&mut app), 12.0);
    app.keys("cmd-z");
    assert_eq!(size(&mut app), 1.0);
}

#[gpui::test]
fn a_number_can_be_any_number(cx: &mut TestAppContext) {
    let mut app = open(cx);
    let numbers = |app: &mut Driver| -> Vec<u32> {
        let number = |shape: &Shape| match shape {
            Shape::Marker { number, .. } => *number,
            _ => panic!("only numbers were added"),
        };
        app.shapes().iter().map(number).collect()
    };
    app.keys("n");
    // Before the first one.
    click_on(&mut app, "Number in the circle");
    app.keys("7 enter");
    app.click(50.0, 50.0);
    app.click(150.0, 50.0);
    assert_eq!(numbers(&mut app), [7, 8]);
    // The one just added.
    click_on(&mut app, "Number in the circle");
    app.keys("2 0 enter");
    app.click(250.0, 50.0);
    assert_eq!(numbers(&mut app), [7, 20, 21]);
    // An older one, which does not change how the next ones count.
    app.keys("v");
    app.click(50.0, 50.0);
    click_on(&mut app, "One less");
    assert_eq!(numbers(&mut app), [6, 20, 21]);
    app.keys("escape n");
    app.click(50.0, 200.0);
    assert_eq!(numbers(&mut app), [6, 20, 21, 22]);
    app.keys("cmd-z cmd-z");
    assert_eq!(numbers(&mut app), [7, 20, 21]);
    click_on(&mut app, "Number in the circle");
    app.keys("9 9 9 9 9 enter");
    app.click(350.0, 250.0);
    assert_eq!(numbers(&mut app).last(), Some(&9999));
    app.keys("cmd-c");
}

#[gpui::test]
fn the_font_can_be_chosen(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("t");
    app.click(50.0, 50.0);
    app.type_in("iiii");
    // A font that comes with the system, and its name as it is typed.
    let (name, typed) = if cfg!(windows) {
        ("Consolas", "c o n s o l a s enter")
    } else if cfg!(target_os = "linux") {
        (
            "DejaVu Sans Mono",
            "d e j a v u space s a n s space m o n o enter",
        )
    } else {
        ("Menlo", "m e n l o enter")
    };
    let font = |app: &mut Driver| app.read(|editor| editor.font());
    let width = |app: &mut Driver| app.read(|e| e.document.state().items[0].bounds().1.x);
    let before = width(&mut app);
    click_on(&mut app, "Font");
    app.keys(typed);
    assert_eq!(font(&mut app).family.as_deref(), Some(name));
    assert!(width(&mut app) > before, "these letters are wider");
    // Typing goes on in the same text.
    app.type_in("!");
    assert_eq!(app.text().as_deref(), Some("iiii!"));
    click_on(&mut app, "Bold");
    click_on(&mut app, "Italic");
    let saved = app.outside.settings_file().load().settings.font;
    assert_eq!(saved, font(&mut app));
    assert_eq!((saved.is_bold, saved.is_italic), (false, true));
    // A search without a match, and leaving the list, keep the font.
    click_on(&mut app, "Font");
    app.keys("z z q q enter");
    click_on(&mut app, "Font");
    app.keys("a escape");
    click_on(&mut app, "Font");
    app.keys("a");
    app.click(380.0, 5.0);
    assert_eq!(font(&mut app).family.as_deref(), Some(name));
    // Back to the system's font with a click in the list.
    click_on(&mut app, "Font");
    app.keys("s y s t e m");
    click_on(&mut app, "System");
    assert_eq!(font(&mut app).family, None);
    // The arrow keys go through the list, and Undo takes back only the last step.
    click_on(&mut app, "Font");
    app.keys("down enter");
    assert!(font(&mut app).family.is_some());
}

#[gpui::test]
fn a_crop_size_can_be_typed(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("c");
    let size = |app: &mut Driver| app.read(|editor| editor.crop.unwrap().size());
    click_on(&mut app, "Crop width");
    app.keys("1 2 0 enter");
    click_on(&mut app, "Crop height");
    app.keys("8 0 enter");
    assert_eq!(size(&mut app), (120, 80));
    click_on(&mut app, "Crop width");
    app.keys("9 9 9 9 enter");
    assert_eq!(size(&mut app), (400, 80));
    // A chosen shape stays.
    click_on(&mut app, "16 to 9");
    click_on(&mut app, "Crop width");
    app.keys("1 6 0 enter");
    assert_eq!(size(&mut app), (160, 90));
    app.keys("enter");
    assert_eq!(app.read(|editor| editor.shown_area().size()), (160, 90));
}

#[gpui::test]
fn the_new_rows_work_by_keyboard(cx: &mut TestAppContext) {
    for key in ["a", "r", "t", "n", "c"] {
        let mut app = open(cx);
        app.keys(key);
        check_controls(app.cx, 25);
    }
}

#[gpui::test]
fn lines_and_arrows_have_a_style_that_is_remembered(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("l");
    click_on(&mut app, "Dashed line");
    app.drag((50.0, 50.0), (250.0, 50.0));
    let item = |app: &mut Driver| {
        app.read(|editor| Item::clone(editor.document.state().items.last().unwrap()))
    };
    let line = item(&mut app);
    assert!(line.is_plain_line());
    assert_eq!(line.style.dash, Dash::Dashed);
    // The handle in the middle bends it.
    app.drag((150.0, 50.0), (150.0, 100.0));
    assert!(matches!(
        item(&mut app).shape,
        Shape::Arrow { bend: Some(at), .. } if at.y > 95.0
    ));
    // Elsewhere, a drag moves it.
    app.keys("cmd-z");
    app.drag((100.0, 50.0), (100.0, 80.0));
    assert!(matches!(
        item(&mut app).shape,
        Shape::Arrow { from, bend: None, .. } if from.y == 80.0
    ));

    app.keys("a");
    click_on(&mut app, "A tip at both ends");
    click_on(&mut app, "Tip of two lines");
    click_on(&mut app, "Opacity");
    app.keys("5 0 enter");
    app.drag((50.0, 200.0), (250.0, 200.0));
    let style = item(&mut app).style;
    assert_eq!((style.heads, style.is_open), (Heads::Both, true));
    assert_eq!((style.opacity, style.dash), (50, Dash::Solid));
    let saved = app.outside.settings_file().load().settings;
    assert_eq!(saved.tool(settings::Tool::Arrow).style, style);
    assert_eq!(saved.tool(settings::Tool::Line).style.dash, Dash::Dashed);
    // Too little would make it disappear.
    click_on(&mut app, "Opacity");
    app.keys("0 enter");
    assert_eq!(item(&mut app).style.opacity, 5);
}

#[gpui::test]
fn shapes_can_be_filled(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r");
    app.drag((50.0, 50.0), (250.0, 150.0));
    assert_eq!(app.copied_pixel(150, 100), GRAY);
    click_on(&mut app, "Color inside");
    assert_eq!(app.copied_pixel(150, 100), [255, 59, 48, 255]);
    click_on(&mut app, "Corner radius");
    app.keys("4 0 enter");
    assert_eq!(app.copied_pixel(52, 52), GRAY);
    // A filled one can be taken in its middle.
    app.keys("escape v");
    app.click(120.0, 100.0);
    assert!(app.read(|editor| editor.selected.is_some()));
}

#[gpui::test]
fn a_crop_has_sides_and_can_add_space(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("c");
    app.drag((400.0, 150.0), (300.0, 20.0));
    let crop = |app: &mut Driver| app.read(|editor| editor.crop.unwrap());
    assert_eq!(crop(&mut app), Area::new(0, 0, 300, 300));
    app.drag((0.0, 150.0), (-40.0, 150.0));
    assert_eq!(crop(&mut app), Area::new(-40, 0, 300, 300));
    // Almost at the edge of the picture is at the edge.
    app.drag((300.0, 100.0), (397.0, 100.0));
    assert_eq!(crop(&mut app), Area::new(-40, 0, 400, 300));
    app.keys("enter");
    assert_eq!(app.read(|editor| editor.shown_area().size()), (440, 300));
    assert_eq!(app.copied_pixel(10, 10), [0; 4]);
    assert_eq!(app.copied_pixel(41, 10), GRAY);
    app.keys("cmd-z");
    assert_eq!(app.read(|editor| editor.shown_area().size()), (400, 300));
    // A new area drawn inside stays inside.
    app.keys("c");
    app.drag((100.0, 100.0), (460.0, 340.0));
    assert_eq!(crop(&mut app), Area::new(100, 100, 400, 300));
}

#[gpui::test]
fn picking_a_color_shows_the_pixels_around(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("r i");
    let at = app.at(100.0, 100.0);
    app.cx.simulate_mouse_move(at, None, NONE);
    app.cx.run_until_parked();
    let color = app.read(|editor| editor.loupe.as_ref().map(Loupe::color));
    assert_eq!(color, Some([100; 3]));
    // Next to the picture there is nothing to pick.
    let at = app.at(-20.0, 100.0);
    app.cx.simulate_mouse_move(at, None, NONE);
    app.cx.run_until_parked();
    assert!(app.read(|editor| editor.loupe.is_none()));
    // At its corner, the pixels past the edge are clear.
    let at = app.at(0.5, 0.5);
    app.cx.simulate_mouse_move(at, None, NONE);
    app.cx.run_until_parked();
    assert!(app.read(|editor| editor.loupe.is_some()));
    app.click(100.0, 100.0);
    assert_eq!(app.read(|editor| editor.style().unwrap().color), [100; 3]);
}

#[gpui::test]
fn the_format_is_chosen_next_to_save(cx: &mut TestAppContext) {
    let mut app = open(cx);
    let format = |app: &mut Driver| app.outside.settings_file().load().settings.format;
    click_on(&mut app, "Format");
    click_on(&mut app, "WebP");
    assert_eq!(format(&mut app), Format::WebP);
    assert!(!app.read(|editor| editor.shows_formats));
    // Escape and a click elsewhere only close the list.
    for close in [true, false] {
        click_on(&mut app, "Format");
        assert!(app.read(|editor| editor.shows_formats));
        if close {
            app.keys("escape");
        } else {
            app.click(200.0, 250.0);
        }
        assert!(!app.read(|editor| editor.shows_formats));
    }
    assert_eq!(format(&mut app), Format::WebP);
}

#[gpui::test]
fn a_picture_can_be_pinned(cx: &mut TestAppContext) {
    let mut app = open(cx);
    app.keys("cmd-p");
    assert_eq!(app.outside.pinned.borrow()[0].size(), (400, 300));
    assert_eq!(app.status(), Some(("Pinned".into(), false)));
    *app.outside.fails.borrow_mut() = true;
    app.keys("cmd-p");
    assert!(app.status().unwrap().1);
}

/// A button can go away when it is pressed, and the focus with it. The keyboard has to work after that.
#[gpui::test]
fn no_button_takes_the_keyboard_with_it(cx: &mut TestAppContext) {
    for steps in 1..60 {
        let mut app = open(cx);
        app.keys("r");
        app.drag((50.0, 50.0), (150.0, 120.0));
        for _ in 0..steps {
            app.keys("tab");
        }
        press(app.cx, "enter");
        // One of them closes the window.
        if !app.cx.windows().is_empty() {
            app.keys("escape ?");
            assert!(app.read(|editor| editor.shows_keys), "after {steps}");
        }
    }
}
