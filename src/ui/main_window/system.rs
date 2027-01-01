//! The area System: how busy the computer is, the programs and the open ports, a way to end a program, and what
//! runs for a time.

use std::{thread::available_parallelism, time::Duration};

use gpui::{
    AnyElement, Context, Div, Entity, PromptButton, PromptLevel, Role, ScrollHandle, Stateful,
    Window, div, prelude::*, px,
};

use super::{MainWindow, gauges::gauges, running::GAP};
use crate::{
    core::{
        monitor::{By, Program, percent, size as size_text},
        ports::Open,
        settings::{Settings, Switch},
    },
    ui::{
        controls::{
            CARD_CORNER, CORNER, Choice, Colors, Look, SMALL, Urgency, button, choices, dimmed,
            marked_row, message, pressable, says_marked, words,
        },
        keys::{CopyMarked, MarkNext, MarkPrevious, RemoveMarked},
        search_field::{Changed, SearchField},
    },
};

const ROW: f32 = 32.0;
/// A number of a program.
const NUMBER: f32 = 88.0;
const PORT: f32 = 64.0;
/// Nobody reads further down. Who looks for one program types its name.
const PROGRAMS: usize = 40;
/// In a lower window the list needs the room of the charts.
const HIGH_ENOUGH: f32 = 600.0;
/// A program that was asked to end may save something first. The window looks this often, and then says that
/// it still runs.
pub(super) const LOOKS: u32 = 12;
pub(super) const BETWEEN: Duration = Duration::from_millis(250);

const NO_PORTS: &str = if cfg!(target_os = "macos") {
    "No open port found. macOS shows only those of programs that you started."
} else {
    "No open port found."
};
const PUBLIC: &str = "open to other computers";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    #[default]
    Programs,
    Ports,
}

/// A program that should end: all that runs under a name, or the one that has a port.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Ending {
    Program(String),
    Port(Open),
}

impl Ending {
    fn name(&self) -> &str {
        match self {
            Self::Program(name) => name,
            Self::Port(open) => open.program(),
        }
    }
}

/// What happened after the last click.
struct Said {
    text: String,
    is_bad: bool,
    /// It did not end when it was asked. The user can end it anyway.
    still_runs: Option<Ending>,
}

pub struct System {
    pub(super) view: View,
    by: By,
    pub(super) search: Entity<SearchField>,
    /// By its name, because the list has another order after each look.
    pub(super) program: Option<String>,
    pub(super) ports: Vec<Open>,
    pub(super) port: Option<Open>,
    problem: Option<String>,
    said: Option<Said>,
    scroll: ScrollHandle,
}

impl System {
    pub fn new(cx: &mut Context<MainWindow>) -> Self {
        let search = cx.new(|cx| SearchField::resting("Find a program", cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.system.said = None;
            // So that Return and the buttons are about what was typed.
            let has_text = !this.system.search.read(cx).text().is_empty();
            match this.view(cx) {
                View::Programs => {
                    let first = this.programs(cx).first().map(|one| one.name.clone());
                    this.system.program = first.filter(|_| has_text);
                }
                View::Ports => {
                    let first = this.ports(cx).first().map(|one| (*one).clone());
                    this.system.port = first.filter(|_| has_text);
                }
            }
            this.system.scroll.scroll_to_item(0);
            this.describe(cx);
        })
        .detach();
        Self {
            view: View::default(),
            by: By::Processor,
            search,
            program: None,
            ports: Vec::new(),
            port: None,
            problem: None,
            said: None,
            scroll: ScrollHandle::new(),
        }
    }
}

/// `None` if neither is on.
fn view_of(wanted: View, settings: &Settings) -> Option<View> {
    let is_on = |view: &View| {
        settings.is_on(match view {
            View::Programs => Switch::SystemMonitor,
            View::Ports => Switch::PortFinder,
        })
    };
    [wanted, View::Programs, View::Ports]
        .into_iter()
        .find(is_on)
}

fn is_found(program: &Program, words: &str) -> bool {
    let name = program.name.to_lowercase();
    let words = words.to_lowercase();
    words.split_whitespace().all(|word| name.contains(word))
}

/// boomrust is ended in its menu, so that it can put everything in order.
fn is_this(name: &str) -> bool {
    name.eq_ignore_ascii_case(env!("CARGO_PKG_NAME"))
}

/// For screen readers.
pub(super) fn port_name(open: &Open) -> String {
    let public = if open.is_public { PUBLIC } else { "" };
    let name = format!("{}, {}, {public}", open.port, open.program());
    name.trim_end_matches(", ").into()
}

impl MainWindow {
    fn view(&self, cx: &Context<Self>) -> View {
        view_of(self.system.view, &self.hub.read(cx).settings).unwrap_or_default()
    }

    /// The ones that use most, or those that were typed.
    fn programs<'a>(&'a self, cx: &'a Context<Self>) -> Vec<&'a Program> {
        let words = self.system.search.read(cx).text();
        let Some(load) = &self.load else {
            return Vec::new();
        };
        let all = load.top(self.system.by, usize::MAX).into_iter();
        let found = all.filter(|one| is_found(one, words));
        found.take(PROGRAMS).collect()
    }

    fn ports<'a>(&'a self, cx: &'a Context<Self>) -> Vec<&'a Open> {
        let words = self.system.search.read(cx).text();
        let all = self.system.ports.iter();
        all.filter(|open| open.is_found(words)).collect()
    }

    /// Shows one of the two lists, and the keyboard goes there.
    pub(super) fn show_list(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        self.system.view = view;
        self.system.said = None;
        self.look_at_ports(cx);
        window.focus(&self.system.search.read(cx).focus.clone(), cx);
    }

    /// Reads the ports again. Nothing tells when one opens, so this happens when somebody comes to look.
    pub(super) fn look_at_ports(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        if hub.settings.is_on(Switch::PortFinder) {
            match hub.outside.open_ports() {
                Ok(all) => {
                    self.system.ports = all;
                    self.system.problem = None;
                }
                Err(reason) => self.system.problem = Some(reason),
            }
        }
        self.describe(cx);
    }

    /// Where the chosen one is, and how many there are.
    fn place(&self, cx: &Context<Self>) -> (Option<usize>, usize) {
        match self.view(cx) {
            View::Programs => {
                let all = self.programs(cx);
                let chosen = self.system.program.as_ref();
                let at = all.iter().position(|one| Some(&one.name) == chosen);
                (at, all.len())
            }
            View::Ports => {
                let all = self.ports(cx);
                let chosen = self.system.port.as_ref();
                let at = all.iter().position(|one| Some(*one) == chosen);
                (at, all.len())
            }
        }
    }

    fn choose_row(&mut self, at: usize, cx: &mut Context<Self>) {
        match self.view(cx) {
            View::Programs => {
                let name = self.programs(cx).get(at).map(|one| one.name.clone());
                self.system.program = name;
            }
            View::Ports => {
                let open = self.ports(cx).get(at).map(|one| (*one).clone());
                self.system.port = open;
            }
        }
        self.system.said = None;
        self.system.scroll.scroll_to_item(at);
        self.describe(cx);
    }

    fn step_row(&mut self, is_back: bool, cx: &mut Context<Self>) {
        let (at, count) = self.place(cx);
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        let to = match at {
            None => 0,
            Some(at) if is_back => at.saturating_sub(1),
            Some(at) => (at + 1).min(last),
        };
        self.choose_row(to, cx);
    }

    /// The keyboard is in the field, so that says what is chosen.
    fn describe(&mut self, cx: &mut Context<Self>) {
        let (chosen, name) = match self.view(cx) {
            View::Programs => (self.system.program.clone(), "Find a program"),
            View::Ports => {
                let open = self.system.port.as_ref();
                (open.map(port_name), "Find a port or a program")
            }
        };
        self.system.search.update(cx, |search, _| {
            search.description = chosen.unwrap_or_default().into();
            search.name = name;
        });
        cx.notify();
    }

    /// What **End Program…** would end.
    fn ending(&self, cx: &Context<Self>) -> Option<Ending> {
        self.place(cx).0?;
        let ending = match self.view(cx) {
            View::Programs => Ending::Program(self.system.program.clone()?),
            View::Ports => {
                let open = self.system.port.clone()?;
                open.process.as_ref()?;
                Ending::Port(open)
            }
        };
        (!is_this(ending.name())).then_some(ending)
    }

    fn tell(&mut self, text: String, is_bad: bool, cx: &mut Context<Self>) {
        self.system.said = Some(Said {
            text,
            is_bad,
            still_runs: None,
        });
        cx.notify();
    }

    fn copy_address(&mut self, cx: &mut Context<Self>) {
        if self.view(cx) != View::Ports || self.place(cx).0.is_none() {
            return;
        }
        let Some(address) = self.system.port.as_ref().map(Open::address) else {
            return;
        };
        match self.hub.read(cx).outside.copy_text(&address) {
            Ok(()) => self.tell(format!("Copied {address}"), false, cx),
            Err(reason) => self.tell(format!("This could not be copied. {reason}"), true, cx),
        }
    }

    /// Asks first, because the program may have something that is not saved.
    fn ask_to_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ending) = self.ending(cx) else {
            return;
        };
        let what = match &ending {
            Ending::Program(_) => "It closes, with all its windows.".to_owned(),
            Ending::Port(open) => {
                let all = self.system.ports.iter();
                let same = all.filter(|one| one.process == open.process);
                let mut ports: Vec<_> = same.map(|one| one.port.to_string()).collect();
                let last = ports.pop().unwrap_or_default();
                match ports.is_empty() {
                    true => format!("It has port {last} open."),
                    false => format!("It has the ports {} and {last} open.", ports.join(", ")),
                }
            }
        };
        let how = if cfg!(windows) {
            "It ends at once, and what it has not saved is lost."
        } else {
            "It is asked to end. What it does not save then is lost."
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("End {}?", ending.name()),
            Some(&format!("{what} {how}")),
            &[PromptButton::ok("End"), PromptButton::cancel("Cancel")],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                let _ = this.update(cx, |this, cx| this.end(ending, false, cx));
            }
        })
        .detach();
    }

    fn end(&mut self, ending: Ending, at_once: bool, cx: &mut Context<Self>) {
        let outside = &self.hub.read(cx).outside;
        let result = match &ending {
            Ending::Program(name) => outside.end_all(name, at_once),
            Ending::Port(open) => outside.end_program(open, at_once),
        };
        let name = ending.name();
        if let Err(reason) = result {
            self.look_at_ports(cx);
            return self.tell(format!("{name} could not be ended. {reason}"), true, cx);
        }
        self.tell(format!("Ending {name}…"), false, cx);
        cx.spawn(async move |this, cx| {
            for look in 1..=LOOKS {
                let Some(runs) = Self::still_runs(&this, &ending, cx).await else {
                    return;
                };
                let is_over = !runs || look == LOOKS;
                if is_over {
                    let _ = this.update(cx, |this, cx| this.has_ended(ending, runs, at_once, cx));
                    return;
                }
                cx.background_executor().timer(BETWEEN).await;
            }
        })
        .detach();
    }

    /// `None` if the window is closed.
    async fn still_runs(
        this: &gpui::WeakEntity<Self>,
        ending: &Ending,
        cx: &mut gpui::AsyncApp,
    ) -> Option<bool> {
        match ending {
            Ending::Port(open) => this
                .update(cx, |this, cx| {
                    this.look_at_ports(cx);
                    this.system.ports.contains(open)
                })
                .ok(),
            Ending::Program(name) => {
                let look = this.update(cx, |this, cx| this.hub.read(cx).outside.counters());
                let look = look.ok()?;
                let counters = cx.background_executor().spawn(async move { look() }).await;
                let all = counters.map(|counters| counters.processes);
                Some(all.is_ok_and(|all| all.iter().any(|one| one.name == *name)))
            }
        }
    }

    fn has_ended(&mut self, ending: Ending, runs: bool, at_once: bool, cx: &mut Context<Self>) {
        let name = ending.name();
        if !runs {
            return self.tell(format!("{name} has ended"), false, cx);
        }
        let text = match at_once || cfg!(windows) {
            true => format!("{name} still runs. The system may start it again by itself."),
            false => format!("{name} was asked to end, but it still runs."),
        };
        self.system.said = Some(Said {
            text,
            is_bad: true,
            still_runs: (!at_once && !cfg!(windows)).then_some(ending),
        });
        cx.notify();
    }

    /// Everything on the page. The list in the middle takes the room that is left.
    pub(super) fn system(
        &mut self,
        colors: Colors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let hub = self.hub.read(cx);
        let looks = hub.settings.is_on(Switch::SystemMonitor);
        let runs = hub.running.timer.is_some();
        let view = view_of(self.system.view, &hub.settings);
        self.follow_clock(looks || runs, looks, cx);
        let charts = window.viewport_size().height >= px(HIGH_ENOUGH);
        let gauges = looks.then(|| {
            let cores = available_parallelism().map_or(1, usize::from);
            gauges(self.load.as_ref(), &self.past, cores, charts, colors)
        });
        let problem = match view {
            Some(View::Ports) => self.system.problem.clone(),
            _ => self.problem.clone(),
        };
        let problem = problem.map(|problem| {
            message("system-problem", problem, Urgency::AtOnce).text_color(colors.error)
        });
        let list = view.map(|view| self.table(view, colors, cx));
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(GAP))
            .px(px(24.0))
            .pt(px(4.0))
            .pb(px(24.0))
            .children(gauges)
            .children(problem)
            .children(list)
            .children(self.runs_rows(colors, cx))
    }

    fn table(&self, view: View, colors: Colors, cx: &mut Context<Self>) -> Div {
        let settings = &self.hub.read(cx).settings;
        let has_both = [Switch::SystemMonitor, Switch::PortFinder]
            .into_iter()
            .all(|tool| settings.is_on(tool));
        let lists = has_both.then(|| {
            let choice = |label: &'static str, one: View| {
                let set = cx.listener(move |this: &mut Self, _: &(), window, cx| {
                    this.show_list(one, window, cx);
                });
                Choice::new(label, label, view == one, set)
            };
            let all = vec![
                choice("Programs", View::Programs),
                choice("Open ports", View::Ports),
            ];
            choices("List", all, colors)
        });
        let rows = match view {
            View::Programs => self.program_rows(colors, cx),
            View::Ports => self.port_rows(colors, cx),
        };
        let typed = !self.system.search.read(cx).text().is_empty();
        let body = div().flex().flex_1().min_h_0();
        let body = if rows.is_empty() {
            let text = match view {
                _ if typed => "Nothing here has this name.",
                View::Programs => "Looking…",
                View::Ports => NO_PORTS,
            };
            body.items_center()
                .justify_center()
                .px(px(24.0))
                .text_center()
                .child(message("nothing", text, Urgency::WhenQuiet).text_color(colors.quiet))
        } else {
            let (name, chosen) = match view {
                View::Programs => ("Programs", self.system.program.clone()),
                View::Ports => ("Open ports", self.system.port.as_ref().map(port_name)),
            };
            body.child(
                div()
                    .id("rows")
                    .debug_selector(|| "rows".into())
                    .role(Role::ListBox)
                    .aria_label(name)
                    .track_scroll(&self.system.scroll)
                    .overflow_y_scroll()
                    .map(|list| says_marked(list, chosen))
                    .flex()
                    .flex_col()
                    .size_full()
                    .px(px(4.0))
                    .children(rows),
            )
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(8.0))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| this.step_row(false, cx)))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| this.step_row(true, cx)))
            .on_action(cx.listener(|this, _: &CopyMarked, _, cx| this.copy_address(cx)))
            .on_action(
                cx.listener(|this, _: &RemoveMarked, window, cx| this.ask_to_end(window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(12.0))
                    .children(lists)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .max_w(px(320.0))
                            .child(self.system.search.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .rounded(px(CARD_CORNER))
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.raised)
                    .child(self.names(view, colors, cx))
                    .child(body)
                    .child(self.actions(view, colors, cx)),
            )
    }

    /// The names of the columns. A click on a number brings the largest to the top.
    fn names(&self, view: View, colors: Colors, cx: &mut Context<Self>) -> Div {
        let row = div()
            .flex()
            .flex_none()
            .items_center()
            .h(px(ROW))
            .px(px(12.0))
            .text_size(px(SMALL))
            .text_color(colors.quiet)
            .border_b_1()
            .border_color(colors.line);
        if view == View::Ports {
            return row
                .child(div().w(px(PORT)).child("Port"))
                .child(div().flex_1().child("Program"));
        }
        let number = |label: &'static str, name: &'static str, by: By| {
            let is_on = self.system.by == by;
            pressable(name, name, Look::Bare, colors)
                .role(Role::Button)
                .aria_toggled(crate::ui::controls::toggled(is_on))
                .h(px(24.0))
                .w(px(NUMBER))
                .px(px(0.0))
                .justify_end()
                .text_color(if is_on { colors.text } else { colors.quiet })
                .child(if is_on {
                    format!("{label} ↓")
                } else {
                    label.to_owned()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.system.by = by;
                    this.system.scroll.scroll_to_item(0);
                    cx.notify();
                }))
        };
        row.child(div().flex_1().child("Program"))
            .child(number("Memory", "Most memory first", By::Memory))
            .child(number("Processor", "Most processor first", By::Processor))
    }

    fn list_row(
        &self,
        at: usize,
        name: String,
        is_chosen: bool,
        count: usize,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = div()
            .id(("row", at))
            .debug_selector(move || format!("row {at}"))
            .role(Role::ListBoxOption)
            .aria_label(name)
            .aria_selected(is_chosen)
            .aria_position_in_set(at + 1)
            .aria_size_of_set(count)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .h(px(ROW))
            .px(px(8.0))
            .rounded(px(CORNER));
        marked_row(row, is_chosen, colors).on_click(cx.listener(move |this, _, window, cx| {
            this.choose_row(at, cx);
            // The arrow keys go on from here.
            window.focus(&this.system.search.read(cx).focus.clone(), cx);
        }))
    }

    fn program_rows(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let all: Vec<Program> = self.programs(cx).into_iter().cloned().collect();
        let count = all.len();
        let rows = all.into_iter().enumerate().map(|(at, program)| {
            let is_chosen = self.system.program.as_ref() == Some(&program.name);
            let processor = percent(program.processor);
            let memory = size_text(program.memory, 1024);
            let name = format!("{}: processor {processor}, memory {memory}", program.name);
            let row = self.list_row(at, name, is_chosen, count, colors, cx);
            let colors = colors.on_marked(is_chosen);
            let number = |text: String, by: By| {
                let is_quiet = self.system.by != by;
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .w(px(NUMBER - 8.0))
                    .when(is_quiet, |number| number.text_color(colors.quiet))
                    .child(text)
            };
            row.child(div().flex_1().min_w_0().truncate().child(program.name))
                .child(number(memory, By::Memory))
                .child(number(processor, By::Processor))
                .into_any_element()
        });
        rows.collect()
    }

    fn port_rows(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let all: Vec<Open> = self.ports(cx).into_iter().cloned().collect();
        let count = all.len();
        let rows = all.into_iter().enumerate().map(|(at, open)| {
            let is_chosen = self.system.port.as_ref() == Some(&open);
            let row = self.list_row(at, port_name(&open), is_chosen, count, colors, cx);
            let colors = colors.on_marked(is_chosen);
            let quiet = |text: String| {
                div()
                    .flex_none()
                    .text_size(px(SMALL))
                    .text_color(colors.quiet)
                    .child(text)
            };
            let number = open.process.as_ref().map(|(number, _)| number.to_string());
            row.child(
                div()
                    .flex_none()
                    .w(px(PORT - 8.0))
                    .child(open.port.to_string()),
            )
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
        });
        rows.collect()
    }

    /// What happened, and what can be done with the chosen one.
    fn actions(&self, view: View, colors: Colors, cx: &mut Context<Self>) -> Div {
        let (is_chosen, ending) = (self.place(cx).0.is_some(), self.ending(cx));
        let said = self.system.said.as_ref();
        let text = match said {
            Some(said) => {
                let (urgency, color) = match said.is_bad {
                    true => (Urgency::AtOnce, colors.error),
                    false => (Urgency::WhenQuiet, colors.focus),
                };
                message("said", said.text.clone(), urgency).text_color(color)
            }
            None => {
                let text = match view {
                    _ if is_chosen && ending.is_none() => match view {
                        View::Ports => "This one can only be ended by who started it.",
                        View::Programs => "To end boomrust, choose Quit in its menu.",
                    },
                    View::Programs if is_chosen => "End it if it hangs or uses too much.",
                    View::Programs => "Click a program to end it.",
                    View::Ports if is_chosen => "The address works in a browser on this computer.",
                    View::Ports => "Click one to copy its address, or to end its program.",
                };
                words("hint", text).text_color(colors.quiet)
            }
        };
        let force = said.and_then(|said| said.still_runs.clone());
        let force = force.map(|ending| {
            button("end-at-once", "End at Once", colors)
                .px(px(12.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.end(ending.clone(), true, cx);
                }))
        });
        let copy = (view == View::Ports).then(|| {
            dimmed(!is_chosen, colors, |colors| {
                button("copy-address", "Copy Address", colors)
                    .px(px(12.0))
                    .on_click(cx.listener(|this, _, _, cx| this.copy_address(cx)))
            })
        });
        let end = dimmed(ending.is_none(), colors, |colors| {
            button("end", "End Program…", colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, window, cx| this.ask_to_end(window, cx)))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .p(px(8.0))
            .pl(px(12.0))
            .border_t_1()
            .border_color(colors.line)
            .child(text.flex_1().min_w_0().text_size(px(SMALL)))
            .children(force)
            .children(copy)
            .child(end)
    }
}
