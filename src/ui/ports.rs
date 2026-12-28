//! The window with the open ports: which program has which, and a way to end it.

use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, Entity, PromptButton, PromptLevel, Role, ScrollHandle, Window, div,
    prelude::*, px,
};

use super::{
    controls::{
        BAR, CORNER, Colors, SMALL, Urgency, alert, button, dimmed, keep_focus, main_button,
        marked_row, message, root, says_marked, title_bar, window_buttons, window_buttons_width,
        words,
    },
    frame,
    keys::{CloseWindow, CopyMarked, MarkNext, MarkPrevious, PORTS, RemoveMarked, symbols},
    outside::Shared,
    search_field::{Changed, SearchField},
};
use crate::core::{message::ToWindow, ports::Open};

pub const WIDTH: f32 = 600.0;
pub const HEIGHT: f32 = 480.0;
const ROW: f32 = 32.0;
const NUMBER: f32 = 64.0;
/// A program that was asked to end may save something first. The window looks this often, and then says that
/// it still runs.
const LOOKS: u32 = 12;
const BETWEEN: Duration = Duration::from_millis(250);

const NOTHING: &str = if cfg!(target_os = "macos") {
    "No open port found. macOS shows only those of programs that you started."
} else {
    "No open port found."
};
const PUBLIC: &str = "open to other computers";

pub struct PortsWindow {
    outside: Shared,
    pub(super) search: Entity<SearchField>,
    all: Vec<Open>,
    shown: Vec<Open>,
    /// In `shown`.
    marked: usize,
    problem: Option<String>,
    scroll: ScrollHandle,
}

impl PortsWindow {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| SearchField::new("Search a port or a program", window, cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.marked = 0;
            this.find(cx);
        })
        .detach();
        let home = search.read(cx).focus.clone();
        keep_focus(&home, window, cx);
        // Meanwhile, programs may have started or ended.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.look(cx);
            }
        })
        .detach();
        let mut this = Self {
            outside,
            search,
            all: Vec::new(),
            shown: Vec::new(),
            marked: 0,
            problem: None,
            scroll: ScrollHandle::new(),
        };
        this.look(cx);
        this
    }

    pub fn hear(&mut self, message: &ToWindow, cx: &mut Context<Self>) {
        match message {
            ToWindow::Close => cx.quit(),
            // It was already in front, so nothing else tells about it.
            ToWindow::ComeForward => self.look(cx),
            _ => {}
        }
    }

    /// Reads the list again. The marked port stays marked if it is still there.
    fn look(&mut self, cx: &mut Context<Self>) {
        let marked = self.shown.get(self.marked).cloned();
        match self.outside.open_ports() {
            Ok(all) => {
                self.all = all;
                // It was about what was there before.
                self.problem = None;
            }
            Err(reason) => self.problem = Some(reason),
        }
        self.find(cx);
        let place = marked.and_then(|marked| self.shown.iter().position(|open| *open == marked));
        if let Some(place) = place {
            self.marked = place;
            self.describe(cx);
        }
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let wanted = self.search.read(cx).text().to_owned();
        let found = self.all.iter().filter(|open| open.is_found(&wanted));
        self.shown = found.cloned().collect();
        self.marked = self.marked.min(self.shown.len().saturating_sub(1));
        self.describe(cx);
    }

    fn mark(&mut self, position: usize, cx: &mut Context<Self>) {
        self.marked = position.min(self.shown.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.marked);
        self.problem = None;
        self.describe(cx);
    }

    fn describe(&mut self, cx: &mut Context<Self>) {
        let description = self.shown.get(self.marked).map_or(NOTHING.into(), name);
        self.search
            .update(cx, |search, _| search.description = description.into());
        cx.notify();
    }

    /// Puts the address on the clipboard, and closes the window.
    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.shown.get(self.marked) else {
            return;
        };
        match self.outside.copy_text(&open.address()) {
            Ok(()) => window.remove_window(),
            Err(reason) => {
                self.problem = Some(format!("This could not be copied. {reason}"));
                cx.notify();
            }
        }
    }

    fn can_end(&self) -> bool {
        let marked = self.shown.get(self.marked);
        marked.is_some_and(|open| open.process.is_some())
    }

    /// Asks first, because the program may have something that is not saved.
    fn ask_to_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_end() {
            return;
        }
        let open = self.shown[self.marked].clone();
        let same = self.all.iter().filter(|one| one.process == open.process);
        let mut ports: Vec<_> = same.map(|one| one.port.to_string()).collect();
        let last = ports.pop().unwrap_or_default();
        let ports = if ports.is_empty() {
            format!("port {last}")
        } else {
            format!("the ports {} and {last}", ports.join(", "))
        };
        let how = if cfg!(windows) {
            "It ends at once, and what it has not saved is lost."
        } else {
            "It is asked to end. What it does not save then is lost."
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("End {}?", open.program()),
            Some(&format!("It has {ports} open. {how}")),
            &[PromptButton::ok("End"), PromptButton::cancel("Cancel")],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let is_asked = this.update(cx, |this, cx| this.end(&open, cx));
            if !is_asked.unwrap_or(false) {
                return;
            }
            for look in 1..=LOOKS {
                cx.background_executor().timer(BETWEEN).await;
                let is_done = this.update(cx, |this, cx| {
                    this.look(cx);
                    let runs = this.all.contains(&open);
                    if runs && look == LOOKS {
                        let name = open.program();
                        this.problem = Some(format!("{name} was asked to end, but it still runs."));
                        cx.notify();
                    }
                    !runs
                });
                // Also if the window is closed.
                if is_done.unwrap_or(true) {
                    return;
                }
            }
        })
        .detach();
    }

    /// Whether the program was asked.
    fn end(&mut self, open: &Open, cx: &mut Context<Self>) -> bool {
        let result = self.outside.end_program(open);
        self.problem = None;
        self.look(cx);
        if let Err(reason) = &result {
            let name = open.program();
            self.problem = Some(format!("{name} could not be ended. {reason}"));
            cx.notify();
        }
        result.is_ok()
    }

    fn row(
        &self,
        position: usize,
        open: &Open,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_marked = position == self.marked;
        let (around, colors) = (colors, colors.on_marked(is_marked));
        let quiet = |text: String| {
            div()
                .flex_none()
                .text_size(px(SMALL))
                .text_color(colors.quiet)
                .child(text)
        };
        let number = open.process.as_ref().map(|(number, _)| number.to_string());
        div()
            .id(("port", position))
            .debug_selector(move || format!("port {position}"))
            .role(Role::ListBoxOption)
            .aria_label(name(open))
            .aria_selected(is_marked)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.shown.len())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(ROW))
            .px(px(8.0))
            .rounded(px(CORNER))
            .map(|row| marked_row(row, is_marked, around))
            .on_click(cx.listener(move |this, _, _, cx| this.mark(position, cx)))
            .child(div().flex_none().w(px(NUMBER)).child(open.port.to_string()))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.0))
                    .child(div().truncate().child(open.program().to_owned()))
                    .children(number.map(quiet)),
            )
            .children(open.is_public.then(|| quiet(PUBLIC.into())))
            .into_any_element()
    }

    fn list(&self, colors: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown.iter().enumerate();
        let rows: Vec<_> = shown
            .map(|(position, open)| self.row(position, open, colors, cx))
            .collect();
        div()
            .id("ports")
            .role(Role::ListBox)
            .aria_label("Open ports")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .map(|list| says_marked(list, self.shown.get(self.marked).map(name)))
            .flex()
            .flex_col()
            .size_full()
            .px(px(8.0))
            .pb(px(8.0))
            .children(rows)
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let hint = format!(
            "{} copies the address, {} ends the program",
            symbols("enter"),
            symbols("cmd-backspace")
        );
        let end = dimmed(!self.can_end(), colors, |colors| {
            button("end", "End Program…", colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, window, cx| this.ask_to_end(window, cx)))
        });
        let copy = dimmed(self.shown.is_empty(), colors, |colors| {
            main_button("copy", "Copy Address", colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx)))
        });
        div()
            .flex_none()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(colors.line)
            .children(self.problem.clone().map(|problem| alert(problem, colors)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        words("hint", hint)
                            .flex_1()
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    )
                    .child(end)
                    .child(copy),
            )
    }
}

/// For screen readers.
fn name(open: &Open) -> String {
    let public = if open.is_public { PUBLIC } else { "" };
    let name = format!("{}, {}, {public}", open.port, open.program());
    name.trim_end_matches(", ").into()
}

impl Render for PortsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        crate::platform::graphics::tidy_soon();
        let colors = Colors::of(window);
        // On a Mac, its three buttons are on the left.
        let left = if cfg!(target_os = "macos") {
            88.0
        } else {
            16.0
        };
        let bar = title_bar()
            .h(px(BAR))
            .pl(px(left))
            .pr(px(16.0 + window_buttons_width(window, cx)))
            .child(div().flex().flex_1().occlude().child(self.search.clone()));
        let body = div().flex().flex_1().min_h_0();
        let body = if self.shown.is_empty() {
            body.items_center()
                .justify_center()
                .px(px(64.0))
                .child(message("nothing", NOTHING, Urgency::WhenQuiet).text_color(colors.quiet))
        } else {
            body.child(self.list(colors, cx))
        };
        let page = root(colors)
            .key_context(PORTS)
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| this.mark(this.marked + 1, cx)))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| {
                this.mark(this.marked.saturating_sub(1), cx);
            }))
            .on_action(cx.listener(|this, _: &CopyMarked, window, cx| this.copy(window, cx)))
            .on_action(
                cx.listener(|this, _: &RemoveMarked, window, cx| this.ask_to_end(window, cx)),
            )
            .child(
                frame::round(div(), window, true, true)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(bar)
                    .child(body)
                    .child(self.bottom(colors, cx)),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{TestAppContext, VisualTestContext, size};

    use super::*;
    use crate::ui::{
        keys::bind,
        stand_in::{StandIn, check_controls, keys, press},
    };

    type Opened<'a> = (Entity<PortsWindow>, Rc<StandIn>, &'a mut VisualTestContext);

    fn one(port: u16, number: u32, name: &str) -> Open {
        Open {
            port,
            process: Some((number, name.into())),
            is_public: port < 5000,
        }
    }

    fn open(cx: &mut TestAppContext, ports: Vec<Open>) -> Opened<'_> {
        cx.update(bind);
        let outside = StandIn::new();
        *outside.ports.borrow_mut() = ports;
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| PortsWindow::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        cx.run_until_parked();
        (view, outside, cx)
    }

    fn some() -> Vec<Open> {
        let other = Open {
            process: None,
            ..one(22, 0, "")
        };
        vec![
            other,
            one(3000, 7, "node"),
            one(3001, 7, "node"),
            one(5432, 9, "postgres"),
        ]
    }

    fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
        let name: &'static str = crate::ui::controls::text_name(text).leak();
        cx.debug_bounds(name).is_some()
    }

    const KEYS: &str = if cfg!(target_os = "macos") {
        "cmd-backspace"
    } else {
        "ctrl-backspace"
    };

    #[gpui::test]
    fn an_address_is_found_and_copied(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, some());
        cx.simulate_input("node");
        view.update(cx, |view, _| assert_eq!(view.shown.len(), 2));
        keys(cx, "down down down up down enter");
        assert_eq!(*outside.copied_text.borrow(), ["localhost:3001"]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn a_program_is_ended_after_a_question(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, some());
        // Nobody knows whose the first one is.
        keys(cx, KEYS);
        assert!(!cx.has_pending_prompt());
        cx.simulate_input("3000");
        keys(cx, KEYS);
        let (title, text) = cx.pending_prompt().unwrap();
        assert_eq!(title, "End node?");
        assert!(text.contains("the ports 3000 and 3001"), "{text}");
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert!(outside.ended.borrow().is_empty());
        keys(cx, KEYS);
        cx.simulate_prompt_answer("End");
        cx.run_until_parked();
        assert_eq!(*outside.ended.borrow(), [one(3000, 7, "node")]);
        assert!(sees(cx, NOTHING));
        keys(cx, "enter");
        assert!(outside.copied_text.borrow().is_empty());
        cx.executor().advance_clock(BETWEEN * (LOOKS + 1));
        cx.run_until_parked();
        view.update(cx, |view, _| assert_eq!(view.problem, None));
    }

    #[gpui::test]
    fn what_does_not_end_is_said(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, some());
        *outside.stays.borrow_mut() = true;
        cx.simulate_input("postgres");
        let end = |cx: &mut VisualTestContext| {
            keys(cx, KEYS);
            let (_, text) = cx.pending_prompt().unwrap();
            assert!(text.contains("It has port 5432 open."), "{text}");
            cx.simulate_prompt_answer("End");
            cx.run_until_parked();
        };
        end(cx);
        view.update(cx, |view, _| assert_eq!(view.problem, None));
        for _ in 0..LOOKS {
            cx.executor().advance_clock(BETWEEN);
            cx.run_until_parked();
        }
        assert!(sees(cx, "postgres was asked to end, but it still runs."));
        // Later it has ended.
        let left = outside.ports.take();
        view.update(cx, |view, cx| view.hear(&ToWindow::ComeForward, cx));
        view.update(cx, |view, _| assert_eq!(view.problem, None));
        *outside.ports.borrow_mut() = left;
        view.update(cx, |view, cx| view.hear(&ToWindow::ComeForward, cx));
        *outside.fails.borrow_mut() = true;
        end(cx);
        assert!(sees(cx, "postgres could not be ended. it is only a test"));
        keys(cx, "enter");
        assert!(sees(cx, "This could not be copied. it is only a test"));
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn the_mark_stays_on_its_port(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, some());
        keys(cx, "down down");
        outside.ports.borrow_mut().remove(0);
        view.update(cx, |view, cx| view.hear(&ToWindow::ComeForward, cx));
        view.update(cx, |view, _| {
            assert_eq!(view.shown[view.marked].port, 3001);
        });
        outside.ports.borrow_mut().truncate(1);
        view.update(cx, |view, cx| view.look(cx));
        view.update(cx, |view, _| assert_eq!(view.marked, 0));
    }

    #[gpui::test]
    fn a_long_list_can_be_reached(cx: &mut TestAppContext) {
        let long = "a very long name ".repeat(20);
        let (view, _, cx) = open(cx, (1..60).map(|port| one(port, 1, &long)).collect());
        for _ in 0..70 {
            keys(cx, "down");
        }
        view.update(cx, |view, _| assert_eq!(view.marked, 58));
        let row = cx.debug_bounds("port 58").unwrap();
        assert!(row.bottom() < px(HEIGHT) && row.right() < px(WIDTH));
        let row = cx.debug_bounds("port 57").unwrap();
        cx.simulate_click(row.center(), gpui::Modifiers::default());
        view.update(cx, |view, _| assert_eq!(view.marked, 57));
        press(cx, "tab");
        check_controls(cx, 2);
    }

    #[test]
    fn a_screen_reader_hears_everything() {
        assert_eq!(name(&one(80, 1, "web")), "80, web, open to other computers");
        assert_eq!(name(&one(8080, 1, "web")), "8080, web");
    }
}
