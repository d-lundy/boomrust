//! The quick search: programs, the tools of boomrust, and a calculator, all in one field.

use gpui::{AnyElement, Context, Div, Entity, Role, ScrollHandle, Window, div, prelude::*, px};

use super::{
    controls::{
        BAR, CORNER, Colors, SMALL, STATUS_ICON, Urgency, alert, dimmed, keep_focus, main_button,
        marked_row, message, root, says_marked, title_bar, window_buttons, window_buttons_width,
        words,
    },
    frame, icons,
    keys::{CloseWindow, CopyMarked, MarkNext, MarkPrevious, QUICK, symbols},
    outside::Shared,
    search_field::{Changed, SearchField},
};
use crate::core::{
    awake,
    calculator::calculate,
    dates,
    message::{FromWindow, ToWindow},
    request::Request,
    search::{self, Program},
    settings::{Settings, Switch},
    shortcut::Then,
    timer::{self, Span},
    units,
};

pub const WIDTH: f32 = 560.0;
pub const HEIGHT: f32 = 420.0;
const ROW: f32 = 40.0;
/// Nobody reads more. Typing another letter is faster.
const MOST: usize = 50;

const NOTHING: &str = "Nothing has this name.";
const OWN: &str = "boomrust";

/// Something that was found.
#[derive(Clone, Debug, PartialEq)]
enum Found {
    Result(String),
    Date(dates::Answer),
    Tool(&'static str, Request, &'static str),
    Program(Program),
    Timer(Span, String),
}

impl Found {
    fn timer(span: Span) -> Self {
        Self::Timer(span, format!("Timer for {span}"))
    }

    fn name(&self) -> &str {
        match self {
            Self::Result(text) => text,
            Self::Date(answer) => &answer.text,
            Self::Tool(name, ..) => name,
            Self::Program(program) => &program.name,
            Self::Timer(_, name) => name,
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            Self::Result(_) | Self::Date(_) => icons::EQUALS,
            Self::Tool(.., icon) => icon,
            Self::Program(_) => icons::PROGRAM,
            Self::Timer(..) => icons::TIMER,
        }
    }

    /// What the button does with it.
    fn action(&self) -> &'static str {
        match self {
            Self::Result(_) | Self::Date(_) => "Copy",
            Self::Timer(..) => "Start",
            _ => "Open",
        }
    }

    /// For screen readers.
    fn description(&self) -> String {
        match self {
            Self::Result(text) => format!("The result is {text}"),
            Self::Date(answer) => match &answer.note {
                Some(note) => format!("The result is {}, {note}", answer.text),
                None => format!("The result is {}", answer.text),
            },
            Self::Tool(name, ..) => format!("{name}, {OWN}"),
            Self::Program(program) => program.name.clone(),
            Self::Timer(_, name) => format!("{name}, {OWN}"),
        }
    }
}

/// What the menu has for each tool that is on, in the same words.
fn tools(settings: &Settings) -> Vec<Found> {
    let capture = Request::Capture;
    let all = [
        (
            Switch::ChangeText,
            "Change Copied Text",
            Request::Change,
            icons::LETTERS,
        ),
        (
            Switch::ClipboardHistory,
            "Clipboard History",
            Request::History,
            icons::CLIPBOARD,
        ),
        (
            Switch::ColorPicker,
            "Pick a Color",
            capture(Then::Color),
            icons::PIPETTE,
        ),
        (
            Switch::ConvertPictures,
            "Convert Pictures",
            Request::Convert,
            icons::CONVERT,
        ),
        (
            Switch::CopyText,
            "Copy Text from Screen",
            capture(Then::Text),
            icons::SCAN_TEXT,
        ),
        (
            Switch::FileCheck,
            "Check a File",
            Request::Check,
            icons::FILE_CHECK,
        ),
        (
            Switch::RenameFiles,
            "Rename Files",
            Request::Rename,
            icons::RENAME,
        ),
        (
            Switch::PasswordMaker,
            "Make a Password",
            Request::Password,
            icons::KEY,
        ),
        (
            Switch::KeepAwake,
            "Keep Awake",
            Request::Awake(awake::Wish::Toggle),
            icons::COFFEE,
        ),
        (
            Switch::PortFinder,
            "Open Ports",
            Request::Ports,
            icons::PORT,
        ),
        (
            Switch::Recording,
            "Record",
            capture(Then::Record),
            icons::RECORD,
        ),
        (
            Switch::ScreenRuler,
            "Measure the Screen",
            capture(Then::Measure),
            icons::RULER,
        ),
        (
            Switch::Screenshots,
            "Capture",
            capture(Then::Choose),
            icons::CAPTURE,
        ),
        (
            Switch::TextSnippets,
            "Text Snippets",
            Request::Snippets,
            icons::SNIPPET,
        ),
        (
            Switch::SystemMonitor,
            "System Monitor",
            Request::Monitor,
            icons::ACTIVITY,
        ),
        (
            Switch::DrawOnScreen,
            "Draw on Screen",
            Request::Draw,
            icons::DRAW,
        ),
    ];
    all.into_iter()
        .filter(|(tool, ..)| settings.is_on(*tool))
        .map(|(_, name, request, icon)| Found::Tool(name, request, icon))
        .chain([Found::Tool("Settings", Request::Settings, icons::TOOLS)])
        .collect()
}

pub struct QuickSearch {
    outside: Shared,
    search: Entity<SearchField>,
    /// `None` until they are read.
    programs: Option<Vec<Program>>,
    shown: Vec<Found>,
    /// In `shown`.
    marked: usize,
    problem: Option<String>,
    scroll: ScrollHandle,
}

impl QuickSearch {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| SearchField::new("Search a program, or calculate", window, cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.marked = 0;
            this.problem = None;
            this.scroll.scroll_to_item(0);
            this.find(cx);
        })
        .detach();
        let home = search.read(cx).focus.clone();
        keep_focus(&home, window, cx);
        let mut this = Self {
            outside,
            search,
            programs: None,
            shown: Vec::new(),
            marked: 0,
            problem: None,
            scroll: ScrollHandle::new(),
        };
        this.find(cx);
        this.look(cx);
        this
    }

    pub fn hear(&mut self, message: &ToWindow, cx: &mut Context<Self>) {
        match message {
            ToWindow::Close => cx.quit(),
            // Meanwhile, something may have been installed.
            ToWindow::ComeForward => self.look(cx),
            _ => {}
        }
    }

    /// Reads which programs there are.
    fn look(&mut self, cx: &mut Context<Self>) {
        let list = self.outside.programs();
        let reading = cx.background_executor().spawn(async move { list() });
        cx.spawn(async move |this, cx| {
            let programs = reading.await;
            let _ = this.update(cx, |this, cx| {
                let marked = this.shown.get(this.marked).cloned();
                this.programs = Some(programs);
                this.find(cx);
                let same =
                    marked.and_then(|marked| this.shown.iter().position(|found| *found == marked));
                // Before the user has moved the mark, the best one has it.
                if this.marked > 0
                    && let Some(place) = same
                {
                    this.mark(place, cx);
                }
            });
        })
        .detach();
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let typed = self.search.read(cx).text().to_owned();
        let settings = self.outside.settings_file().load().settings;
        let programs = self.programs.iter().flatten().cloned().map(Found::Program);
        // With this word, only the time counts. Without it, a timer is one tool among others.
        let mut timers = Vec::new();
        let mut usual = None;
        if settings.timer {
            timers = timer::typed(&typed);
            usual = timers.is_empty().then(|| Found::timer(Span::DEFAULT));
        }
        let mut found: Vec<_> = tools(&settings)
            .into_iter()
            .chain(usual)
            .chain(programs)
            .filter_map(|found| Some((search::rank(found.name(), &typed)?, found)))
            .collect();
        // It keeps the order of equally good ones, so tools come first and programs are by name.
        found.sort_by_key(|(rank, _)| *rank);
        let result = calculate(&typed).or_else(|| units::convert(&typed));
        let date = || dates::answer(&typed, self.outside.local_time()).map(Found::Date);
        let result = result.map(Found::Result).or_else(date);
        let found = found.into_iter().map(|(_, found)| found);
        let timers = timers.into_iter().map(Found::timer);
        let shown = result.into_iter().chain(timers).chain(found);
        self.shown = shown.take(MOST).collect();
        self.marked = self.marked.min(self.shown.len().saturating_sub(1));
        self.describe(cx);
    }

    fn mark(&mut self, position: usize, cx: &mut Context<Self>) {
        self.marked = position.min(self.shown.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.marked);
        self.describe(cx);
    }

    fn describe(&mut self, cx: &mut Context<Self>) {
        let description = match self.shown.get(self.marked) {
            Some(found) => found.description(),
            None => NOTHING.into(),
        };
        self.search
            .update(cx, |search, _| search.description = description.into());
        cx.notify();
    }

    /// Opens what is marked, or copies the result, and closes the window.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.shown.get(self.marked) else {
            return;
        };
        let result = match found {
            Found::Result(text) => self.outside.copy_text(text),
            Found::Date(answer) => self.outside.copy_text(&answer.text),
            Found::Program(program) => self.outside.start_program(program),
            Found::Timer(span, _) => {
                let start = Request::Timer(timer::Wish::Start(*span));
                self.outside.send(FromWindow::Do(start));
                Ok(())
            }
            Found::Tool(_, request, _) => {
                self.outside.send(FromWindow::Do(request.clone()));
                Ok(())
            }
        };
        match result {
            Ok(()) => window.remove_window(),
            Err(reason) => {
                let what = match found {
                    Found::Result(_) | Found::Date(_) => "The result could not be copied.".into(),
                    _ => format!("{} could not be opened.", found.name()),
                };
                self.problem = Some(format!("{what} {reason}"));
                cx.notify();
            }
        }
    }

    fn row(
        &self,
        position: usize,
        found: &Found,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_marked = position == self.marked;
        let (around, colors) = (colors, colors.on_marked(is_marked));
        let color = if is_marked {
            colors.focus
        } else {
            colors.quiet
        };
        let note = match found {
            Found::Tool(..) | Found::Timer(..) => Some(OWN.to_owned()),
            // Which day was meant.
            Found::Date(answer) => answer.note.clone(),
            _ => None,
        };
        let note = note.map(|note| {
            div()
                .flex_none()
                .text_size(px(SMALL))
                .text_color(colors.quiet)
                .child(note)
        });
        div()
            .id(("found", position))
            .debug_selector(move || format!("found {position}"))
            .role(Role::ListBoxOption)
            .aria_label(found.description())
            .aria_selected(is_marked)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.shown.len())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .h(px(ROW))
            .px(px(12.0))
            .rounded(px(CORNER))
            .map(|row| marked_row(row, is_marked, around))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.mark(position, cx);
                this.open(window, cx);
            }))
            .child(icons::icon(found.icon(), color).size(px(STATUS_ICON)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(found.name().to_owned())),
            )
            .children(note)
            .into_any_element()
    }

    fn list(&self, colors: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown.iter().enumerate();
        let rows: Vec<_> = shown
            .map(|(position, found)| self.row(position, found, colors, cx))
            .collect();
        div()
            .id("found")
            .role(Role::ListBox)
            .aria_label("Found")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .map(|list| says_marked(list, self.shown.get(self.marked).map(Found::description)))
            .flex()
            .flex_col()
            .size_full()
            .px(px(8.0))
            .pb(px(8.0))
            .children(rows)
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let action = self.shown.get(self.marked).map_or("Open", Found::action);
        let does = match action {
            "Copy" => "copies the result",
            "Start" => "starts it",
            _ => "opens it",
        };
        let hint = format!("{} {does}, {} closes", symbols("enter"), symbols("escape"));
        let open = dimmed(self.shown.is_empty(), colors, |colors| {
            main_button("open", action, colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, window, cx| this.open(window, cx)))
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
                    .child(open),
            )
    }
}

impl Render for QuickSearch {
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
        let body = if !self.shown.is_empty() {
            body.child(self.list(colors, cx))
        } else if self.programs.is_none() {
            // This takes only a moment, and a message would flicker.
            body
        } else {
            body.items_center()
                .justify_center()
                .px(px(64.0))
                .child(message("nothing", NOTHING, Urgency::WhenQuiet).text_color(colors.quiet))
        };
        let page = root(colors)
            .key_context(QUICK)
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| this.mark(this.marked + 1, cx)))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| {
                this.mark(this.marked.saturating_sub(1), cx);
            }))
            .on_action(cx.listener(|this, _: &CopyMarked, window, cx| this.open(window, cx)))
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
    use crate::{
        core::settings::Change,
        ui::{
            controls::ANNOUNCED,
            keys::bind,
            outside::Outside,
            stand_in::{StandIn, check_controls, keys, press},
        },
    };

    type Opened<'a> = (Entity<QuickSearch>, Rc<StandIn>, &'a mut VisualTestContext);

    fn open(cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(bind);
        let outside = StandIn::new();
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| QuickSearch::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        cx.run_until_parked();
        (view, outside, cx)
    }

    fn names(view: &Entity<QuickSearch>, cx: &mut VisualTestContext) -> Vec<String> {
        let name = |found: &Found| found.name().to_owned();
        view.update(cx, |view, _| view.shown.iter().map(name).collect())
    }

    fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
        let name: &'static str = crate::ui::controls::text_name(text).leak();
        cx.debug_bounds(name).is_some()
    }

    #[gpui::test]
    fn a_date_is_calculated_and_copied(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        // It is 2 January 2026 here.
        cx.simulate_input("days until 24 dec");
        view.update(cx, |view, _| {
            assert_eq!(view.shown.len(), 1);
            assert_eq!(
                view.shown[0].description(),
                "The result is 356 days, Thursday, 24 December 2026"
            );
        });
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["356 days"]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn a_program_is_found_and_started(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        cx.simulate_input("vsc");
        assert_eq!(names(&view, cx), ["Visual Studio Code"]);
        keys(cx, "enter");
        assert_eq!(*outside.started.borrow(), ["Visual Studio Code"]);
        assert!(cx.windows().is_empty());
    }

    /// The keyboard stays in the field, so a screen reader would say nothing by itself.
    #[gpui::test]
    fn the_marked_row_is_told(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        cx.simulate_accessibility_activation();
        let told = |cx: &mut VisualTestContext| {
            ANNOUNCED.take();
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            let all: std::collections::HashSet<_> = ANNOUNCED.take().into_iter().collect();
            let all: Vec<_> = all.into_iter().map(|(text, _)| text).collect();
            assert_eq!(all.len(), 1, "{all:?}");
            all[0].clone()
        };
        let name = |at: usize, cx: &mut VisualTestContext| {
            view.read_with(cx, |view, _| view.shown[at].description())
        };
        assert_eq!(told(cx), name(0, cx));
        keys(cx, "down");
        assert_eq!(told(cx), name(1, cx));
        cx.simulate_input("6*7");
        assert_eq!(told(cx), "The result is 42");
        let tree = cx.update(|window, _| window.debug_a11y_tree_json());
        assert!(tree.unwrap().contains("\"value\": \"6*7\""));
        cx.simulate_input("xq");
        assert_eq!(told(cx), NOTHING);
    }

    #[gpui::test]
    fn only_tools_that_are_on_are_found(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let first = ["Record", "Capture", "Settings", "Calendar", "Notes"];
        assert_eq!(names(&view, cx)[..5], first);
        let on = Change::Switch(Switch::ColorPicker, true);
        outside.settings_file().save(&on).unwrap();
        cx.simulate_input("ca");
        // Both start with it, and boomrust's own comes first.
        assert_eq!(names(&view, cx)[..2], ["Capture", "Calendar"]);
        keys(cx, "backspace backspace");
        cx.simulate_input("color");
        assert_eq!(names(&view, cx), ["Pick a Color"]);
        keys(cx, "enter");
        let request = Request::Capture(Then::Color);
        assert_eq!(*outside.sent.borrow(), [FromWindow::Do(request)]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn every_other_tool_is_there(cx: &mut TestAppContext) {
        let (_, outside, _) = open(cx);
        for tool in Switch::TOOLS {
            outside
                .settings_file()
                .save(&Change::Switch(tool, true))
                .unwrap();
        }
        let found = tools(&outside.settings_file().load().settings);
        // Without this one, the timer and the one for the window in front, and with the settings.
        assert_eq!(found.len(), Switch::TOOLS.len() - 2);
    }

    #[gpui::test]
    fn a_result_is_copied(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        cx.simulate_input("(12+8)*3");
        assert_eq!(names(&view, cx), ["60"]);
        view.update(cx, |view, _| assert_eq!(view.shown[0].action(), "Copy"));
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["60"]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn a_timer_is_started(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        cx.simulate_input("timer 25");
        assert!(sees(cx, NOTHING), "the tool is off");
        let on = Change::Switch(Switch::Timer, true);
        outside.settings_file().save(&on).unwrap();
        keys(cx, "backspace backspace backspace");
        let all = names(&view, cx);
        assert_eq!((all.len(), all[0].as_str()), (5, "Timer for 5 minutes"));
        keys(cx, "backspace");
        assert_eq!(names(&view, cx), ["Timer for 10 minutes"]);
        cx.simulate_input("r 1h30m");
        assert_eq!(names(&view, cx), ["Timer for 1 hour 30 minutes"]);
        view.update(cx, |view, _| assert_eq!(view.shown[0].action(), "Start"));
        keys(cx, "enter");
        let request = Request::from_line("timer 1h30m").unwrap();
        assert_eq!(*outside.sent.borrow(), [FromWindow::Do(request)]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn units_are_converted(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        cx.simulate_input("5 km in miles");
        assert_eq!(names(&view, cx), ["3.106856 mi"]);
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["3.106856 mi"]);
    }

    #[gpui::test]
    fn what_fails_is_said(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(cx);
        *outside.fails.borrow_mut() = true;
        cx.simulate_input("notes");
        keys(cx, "enter");
        assert!(sees(cx, "Notes could not be opened. it is only a test"));
        cx.simulate_input("x");
        assert!(sees(cx, NOTHING));
        // Nothing is there to open.
        keys(cx, "enter");
        assert_eq!(cx.windows().len(), 1);
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn the_mark_moves_and_stays(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        keys(cx, "down down down down up");
        view.update(cx, |view, cx| {
            assert_eq!(view.marked, 3);
            view.hear(&ToWindow::ComeForward, cx);
        });
        cx.run_until_parked();
        view.update(cx, |view, _| assert_eq!(view.marked, 3));
        press(cx, "tab");
        check_controls(cx, 1);
        let row = cx.debug_bounds("found 4").unwrap();
        cx.simulate_click(row.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(*outside.started.borrow(), ["Notes"]);
    }
}
