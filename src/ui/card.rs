//! The card that stays for a moment after a size, a text or a color was copied from the screen. It does not
//! take the keyboard, because the next thing that people type is often where they paste it.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, FontWeight, Pixels, Role, Size,
    Task, Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, div, point,
    prelude::*, px,
};

use super::{
    News,
    controls::{
        CARD_CORNER, CORNER, Colors, Look, SMALL, STATUS_ICON, TITLE, Urgency, button, floating,
        ground, icon_button, keep_focus, main_button, message, words,
    },
    editor::panels::solid,
    frame::SHADOW,
    icons,
    keys::{CloseWindow, NextControl, PreviousControl},
    next_news,
    outside::Shared,
    panel::{self, Panel},
    record_bar::{self, RecordBar},
};
use crate::{
    core::{
        card::{Card, What},
        message::{FromWindow, ToWindow},
        reading::{Found, plain},
        request::Request,
        shortcut::Then,
    },
    platform,
};

/// How long it stays. The pointer on it stops that.
const STAYS: Duration = Duration::from_secs(8);
/// Of a long text, only the beginning is shown.
const LINES: usize = 5;
const LINE: f32 = 20.0;

/// How large the card is.
fn size_of(what: &What) -> (f32, f32) {
    match what {
        What::Size(..) => (280.0, 128.0),
        What::Color(..) => (300.0, 124.0),
        What::Text(found) => {
            let lines = shown(found).len() as f32;
            (360.0, 128.0 + lines * LINE)
        }
        What::Ask(_) => record_bar::ASKS,
        What::Runs => record_bar::RUNS,
        // It depends on the settings, see `panel::size_of`.
        What::Panel(..) => (0.0, 0.0),
    }
}

fn shown(found: &Found) -> Vec<String> {
    let text = found.text().unwrap_or_default();
    let lines: Vec<_> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    let rest = lines.len().saturating_sub(LINES);
    let count = if rest > 0 { LINES - 1 } else { LINES };
    let mut all: Vec<_> = lines.iter().take(count).map(|line| plain(line)).collect();
    if rest > 0 {
        all.push(format!("and {} more lines", rest + 1));
    }
    all
}

/// All of it in one line, for a field that takes only one.
fn in_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub struct CardWindow {
    outside: Shared,
    /// For when somebody clicks it and goes on with the keys.
    focus: FocusHandle,
    what: What,
    /// What happened last.
    said: String,
    problem: Option<String>,
    leaves: Option<Task<()>>,
}

impl CardWindow {
    pub fn new(outside: Shared, what: What, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let said = match &what {
            What::Size(..) => {
                let in_points = outside.settings_file().load().settings.ruler_points;
                let unit = if in_points { "points" } else { "pixels" };
                format!("Copied, in {unit}")
            }
            What::Text(Found::Code(_)) => "Copied from the QR code".into(),
            What::Text(found) => match found.lines() {
                1 => "Copied, 1 line".into(),
                lines => format!("Copied, {lines} lines"),
            },
            What::Color(..) => "Copied".into(),
            // They have a bar.
            What::Ask(_) | What::Runs | What::Panel(..) => String::new(),
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        keep_focus(&focus, window, cx);
        let mut this = Self {
            outside,
            focus,
            what,
            said,
            problem: None,
            leaves: None,
        };
        this.leave_later(window, cx);
        this
    }

    fn leave_later(&mut self, window: &Window, cx: &Context<Self>) {
        self.leaves = Some(cx.spawn_in(window, async move |_, cx| {
            cx.background_executor().timer(STAYS).await;
            let _ = cx.update(|window, _| window.remove_window());
        }));
    }

    fn copy(&mut self, text: &str, said: String, cx: &mut Context<Self>) {
        match self.outside.copy_text(text) {
            Ok(()) => {
                self.said = said;
                self.problem = None;
            }
            Err(reason) => self.problem = Some(format!("It could not be copied. {reason}")),
        }
        cx.notify();
    }

    /// Does something else, and is out of its way.
    fn go_on(&self, message: FromWindow, window: &mut Window) {
        self.outside.send(message);
        window.remove_window();
    }

    fn again(
        &self,
        name: &'static str,
        then: Then,
        colors: Colors,
        cx: &Context<Self>,
    ) -> AnyElement {
        main_button("again", name, colors)
            .on_click(cx.listener(move |this, _, window, _| {
                this.go_on(FromWindow::Do(Request::Capture(then)), window);
            }))
            .into_any_element()
    }

    fn copies(
        &self,
        name: &'static str,
        text: String,
        said: String,
        colors: Colors,
        cx: &Context<Self>,
    ) -> AnyElement {
        button(name, name, colors)
            .on_click(cx.listener(move |this, _, _, cx| this.copy(&text, said.clone(), cx)))
            .into_any_element()
    }

    fn leads(
        &self,
        name: &'static str,
        message: FromWindow,
        colors: Colors,
        cx: &Context<Self>,
    ) -> AnyElement {
        button(name, name, colors)
            .on_click(cx.listener(move |this, _, window, _| {
                this.go_on(message.clone(), window);
            }))
            .into_any_element()
    }

    /// What was copied, and what can be done with it. The last button stands at the end.
    fn parts(&self, colors: Colors, cx: &Context<Self>) -> (Div, Vec<AnyElement>) {
        let said = match &self.problem {
            Some(problem) => message("said", problem.clone(), Urgency::AtOnce),
            None => message("said", self.said.clone(), Urgency::WhenQuiet),
        };
        let color = if self.problem.is_some() {
            colors.error
        } else {
            colors.quiet
        };
        let quiet = |said: gpui::Stateful<Div>| said.text_size(px(SMALL)).text_color(color);
        match &self.what {
            What::Size(width, height) => {
                let size = words("size", format!("{width} × {height}"))
                    .text_size(px(TITLE))
                    .font_weight(FontWeight::SEMIBOLD);
                let top = div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(size)
                    .child(quiet(said));
                let one = |name, number: &String| {
                    self.copies(name, number.clone(), format!("Copied {number}"), colors, cx)
                };
                let buttons = vec![
                    one("Width", width),
                    one("Height", height),
                    self.again("Again", Then::Measure, colors, cx),
                ];
                (top, buttons)
            }
            What::Color(name, color) => {
                let shown = div()
                    .flex_none()
                    .size(px(40.0))
                    .rounded(px(CORNER))
                    .border_1()
                    .border_color(colors.edge)
                    .bg(solid(*color));
                let text = div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        words("color", name.clone())
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(quiet(said));
                let top = div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(shown)
                    .child(text);
                let buttons = vec![
                    self.leads("Open Colors", FromWindow::Now(Request::Colors), colors, cx),
                    self.again("Pick Again", Then::Color, colors, cx),
                ];
                (top, buttons)
            }
            What::Text(found) => {
                let mark = icons::icon(icons::DONE, colors.good).size(px(STATUS_ICON));
                let title = div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(mark)
                    .child(said.font_weight(FontWeight::SEMIBOLD));
                let lines = shown(found).into_iter();
                let lines = lines.map(|line| div().h(px(LINE)).truncate().child(line));
                let text = div()
                    .flex()
                    .flex_col()
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(CORNER))
                    .bg(colors.list)
                    .border_1()
                    .border_color(colors.line)
                    .children(lines);
                let top = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(title)
                    .child(text);
                let all = found.text().unwrap_or_default();
                let mut buttons = Vec::new();
                if all.trim().contains('\n') {
                    let said = "Copied as one line".into();
                    buttons.push(self.copies("One Line", in_one_line(all), said, colors, cx));
                }
                if self.outside.settings_file().load().settings.change_text {
                    buttons.push(self.leads("Edit…", FromWindow::Now(Request::Change), colors, cx));
                }
                // The text is there, so most are done here.
                let again = FromWindow::Do(Request::Capture(Then::Text));
                buttons.push(self.leads("Select Again", again, colors, cx));
                (top, buttons)
            }
            What::Ask(_) | What::Runs | What::Panel(..) => (div(), Vec::new()),
        }
    }
}

impl Render for CardWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let (top, mut buttons) = self.parts(colors, cx);
        let last = buttons.pop();
        let close = icon_button("close", icons::CLOSE, "Close", Look::Bare, colors)
            .absolute()
            .top(px(8.0))
            .right(px(8.0))
            .on_click(|_, window, _| window.remove_window());
        let card = floating(colors)
            .id("card")
            .role(Role::Dialog)
            .aria_label("Copied from the screen")
            .relative()
            .size_full()
            .flex_col()
            .items_stretch()
            .justify_between()
            .p(px(16.0))
            .rounded(px(CARD_CORNER))
            .on_hover(
                cx.listener(|this, is_over: &bool, window, cx| match is_over {
                    true => this.leaves = None,
                    false => this.leave_later(window, cx),
                }),
            )
            .child(top)
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .children(buttons)
                    .child(div().ml_auto().children(last)),
            )
            .child(close);
        ground(colors)
            .track_focus(&self.focus)
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .p(px(SHADOW))
            .child(card)
    }
}

/// Where the window goes, with the room for its shadow. `None` if there is no room for it.
fn options(card: &Card, (width, height): (f32, f32), cx: &App) -> Option<WindowOptions> {
    let displays = cx.displays();
    let near = card.near;
    let is_it = |bounds: Bounds<Pixels>| {
        let (x, y) = (f64::from(bounds.origin.x), f64::from(bounds.origin.y));
        (x - near.screen.x).abs() < 1.0 && (y - near.screen.y).abs() < 1.0
    };
    let by_number = displays
        .iter()
        .find(|one| u64::from(one.id()) == near.display);
    let display = by_number
        .or_else(|| displays.iter().find(|one| is_it(one.bounds())))
        .or(displays.first());
    let bounds = display.map_or_else(Bounds::default, |display| display.bounds());
    let (wide, high) = (f64::from(bounds.size.width), f64::from(bounds.size.height));
    // For GPUI, all displays of X11 are one.
    let (wide, high) = match platform::drawing::is_one_display() {
        true => (near.screen.width, near.screen.height),
        false => (wide, high),
    };
    let place = card.place((wide, high), (width as i32, height as i32))?;
    let has_keyboard = card.has_keyboard();
    let origin = point(px(place.0 as f32 - SHADOW), px(place.1 as f32 - SHADOW));
    let size: Size<Pixels> = gpui::size(px(width + 2.0 * SHADOW), px(height + 2.0 * SHADOW));
    Some(WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: bounds.origin + origin,
            size,
        })),
        titlebar: None,
        focus: has_keyboard,
        kind: kind(origin, has_keyboard),
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: display.map(|display| display.id()),
        window_background: WindowBackgroundAppearance::Transparent,
        ..super::usual_options()
    })
}

#[cfg(not(target_os = "linux"))]
fn kind(_: gpui::Point<Pixels>, _: bool) -> WindowKind {
    WindowKind::PopUp
}

#[cfg(target_os = "linux")]
fn kind(origin: gpui::Point<Pixels>, has_keyboard: bool) -> WindowKind {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
    if !platform::system::has_wayland() {
        return WindowKind::PopUp;
    }
    WindowKind::LayerShell(LayerShellOptions {
        namespace: "boomrust-card".into(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP | Anchor::LEFT,
        // From the edge of the display, also where there is a panel.
        exclusive_zone: Some(px(-1.0)),
        margin: Some((origin.y, px(0.0), px(0.0), origin.x)),
        keyboard_interactivity: match has_keyboard {
            true => KeyboardInteractivity::Exclusive,
            false => KeyboardInteractivity::None,
        },
        ..Default::default()
    })
}

/// What is told more after it has opened.
#[derive(Clone)]
enum Listener {
    Bar(Entity<RecordBar>),
    Panel(Entity<Panel>),
}

/// Waits for what there is to show, and stays until its time is over or boomrust takes it away.
pub fn open(outside: Shared, cx: &mut App) {
    cx.spawn(async move |cx| {
        let news = cx.background_executor().spawn(async { next_news() });
        let Some(News::Message(ToWindow::Card(card))) = news.await else {
            return cx.update(|cx| cx.quit());
        };
        let size = match card.what {
            What::Panel(copies, has_update) => {
                let settings = outside.settings_file().load().settings;
                panel::size_of(&settings, copies, has_update)
            }
            _ => size_of(&card.what),
        };
        let Some(options) = cx.update(|cx| options(&card, size, cx)) else {
            return cx.update(|cx| cx.quit());
        };
        let has_keyboard = card.has_keyboard();
        if has_keyboard {
            cx.update(super::come_to_front);
        }
        #[cfg(windows)]
        let next = platform::first_frame::NextWindow::hide();
        let what = card.what.clone();
        let listens: Rc<RefCell<Option<Listener>>> = Rc::default();
        let (shown, there) = (listens.clone(), outside.clone());
        let build = move |window: &mut Window, cx: &mut App| match what {
            What::Ask(_) | What::Runs => {
                let is_running = what == What::Runs;
                let view = cx.new(|cx| RecordBar::new(there, is_running, window, cx));
                *shown.borrow_mut() = Some(Listener::Bar(view.clone()));
                view.into()
            }
            What::Panel(copies, _) => {
                let view = cx.new(|cx| Panel::new(there, copies, window, cx));
                *shown.borrow_mut() = Some(Listener::Panel(view.clone()));
                view.into()
            }
            _ => cx.new(|cx| CardWindow::new(there, what, window, cx)).into(),
        };
        let opening = cx.update(|cx| super::open_window(options, Box::new(build), cx));
        if let Err(error) = opening.await {
            eprintln!("The window could not be opened: {error}");
            // What was wanted happens without it. Anything else was copied already.
            if matches!(card.what, What::Ask(_)) {
                outside.send(FromWindow::Record);
            }
            return cx.update(|cx| cx.quit());
        }
        #[cfg(windows)]
        next.show();
        platform::drawing::settle_card(platform::main_thread(), &card);
        loop {
            let news = cx.background_executor().spawn(async { next_news() });
            match news.await {
                None | Some(News::Message(ToWindow::Close)) => break,
                Some(news) => {
                    let listener = listens.borrow().clone();
                    cx.update(|cx| match (listener, news) {
                        (Some(Listener::Bar(bar)), News::Message(ToWindow::Recorded(seconds))) => {
                            bar.update(cx, |bar, cx| bar.show_time(seconds, cx))
                        }
                        (Some(Listener::Panel(panel)), news) => {
                            panel.update(cx, |panel, cx| panel.hear(news, cx));
                        }
                        _ => {}
                    });
                }
            }
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    use super::*;
    use crate::{
        core::settings::{Change, Switch},
        ui::{
            outside::Outside as _,
            stand_in::{StandIn, check_controls},
        },
    };

    fn open(what: What, cx: &mut TestAppContext) -> (Rc<StandIn>, &mut VisualTestContext) {
        cx.update(crate::ui::keys::bind);
        let outside = StandIn::new();
        let on = Change::Switch(Switch::ChangeText, true);
        outside.settings_file().save(&on).unwrap();
        let (width, height) = size_of(&what);
        let shared: Shared = outside.clone();
        let (_, cx) =
            cx.add_window_view(move |window, cx| CardWindow::new(shared, what, window, cx));
        cx.simulate_resize(gpui::size(
            px(width + 2.0 * SHADOW),
            px(height + 2.0 * SHADOW),
        ));
        cx.run_until_parked();
        (outside, cx)
    }

    fn click(cx: &mut VisualTestContext, name: &'static str) {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
        cx.simulate_click(at.center(), Modifiers::none());
        cx.run_until_parked();
    }

    fn text(text: &str) -> What {
        What::Text(Found::Text(text.into()))
    }

    #[gpui::test]
    fn one_side_of_a_size_is_copied(cx: &mut TestAppContext) {
        let (outside, cx) = open(What::Size("116".into(), "56".into()), cx);
        check_controls(cx, 4);
        click(cx, "Width");
        click(cx, "Height");
        assert_eq!(*outside.copied_text.borrow(), ["116", "56"]);
        click(cx, "Again");
        let again = FromWindow::Do(Request::Capture(Then::Measure));
        assert_eq!(*outside.sent.borrow(), [again]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn a_text_is_copied_as_one_line(cx: &mut TestAppContext) {
        let (outside, cx) = open(text("Meet at 8:30.\n\n Bring  water.\n"), cx);
        check_controls(cx, 4);
        click(cx, "One Line");
        assert_eq!(
            *outside.copied_text.borrow(),
            ["Meet at 8:30. Bring water."]
        );
        click(cx, "Edit…");
        assert_eq!(*outside.sent.borrow(), [FromWindow::Now(Request::Change)]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn a_single_line_stays_one(cx: &mut TestAppContext) {
        let (_, cx) = open(text("Meet at 8:30."), cx);
        assert!(cx.debug_bounds("One Line").is_none());
        check_controls(cx, 3);
    }

    #[gpui::test]
    fn a_color_leads_to_the_others(cx: &mut TestAppContext) {
        let (outside, cx) = open(What::Color("#3B82F6".into(), [59, 130, 246]), cx);
        check_controls(cx, 3);
        click(cx, "Open Colors");
        assert_eq!(*outside.sent.borrow(), [FromWindow::Now(Request::Colors)]);
    }

    #[gpui::test]
    fn it_goes_by_itself_but_not_from_under_the_pointer(cx: &mut TestAppContext) {
        let (_, cx) = open(text("a"), cx);
        let on_it = point(px(60.0), px(60.0));
        cx.simulate_mouse_move(on_it, None, Modifiers::none());
        cx.executor().advance_clock(STAYS * 2);
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        cx.simulate_mouse_move(point(px(1.0), px(1.0)), None, Modifiers::none());
        cx.executor().advance_clock(STAYS * 2);
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
    }

    #[test]
    fn a_long_text_shows_its_beginning() {
        let long = Found::Text((1..=9).map(|n| format!("line {n}\n")).collect());
        let lines = shown(&long);
        assert_eq!(lines.len(), LINES);
        assert_eq!(lines[3], "line 4");
        assert_eq!(lines[4], "and 5 more lines");
        assert_eq!(shown(&Found::Text("a\n\nb".into())), ["a", "b"]);
    }
}
