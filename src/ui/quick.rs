//! The search: everything boomrust does, programs, and a calculator, all in one field. It is a small window of
//! its own for its shortcut, and in the main window it lies over the page.

use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, Entity, EventEmitter, MouseButton, Role, ScrollHandle, Window, div,
    prelude::*, px,
};

use super::{
    controls::{
        BAR, CORNER, Colors, SMALL, STATUS_ICON, Urgency, alert, button, floating, ground,
        keep_focus, marked_row, message, root, says_marked, shade, title_bar, window_buttons,
        window_buttons_width, words,
    },
    frame, icons,
    keys::{
        CloseWindow, CopyMarked, MarkNext, MarkPrevious, NextControl, PreviousControl, QUICK,
        symbols,
    },
    outside::Shared,
    search_field::{Changed, SearchField},
};
use crate::core::{
    awake,
    calculator::calculate,
    dates,
    message::{FromWindow, Running, ToWindow},
    request::Request,
    search::{self, Program},
    settings::{Settings, Switch},
    shortcut::{Purpose, Then},
    timer::{self, Span},
    units,
};

pub const WIDTH: f32 = 560.0;
pub const HEIGHT: f32 = 420.0;
const ROW: f32 = 40.0;
/// Nobody reads more. Typing another letter is faster.
const MOST: usize = 50;

const NOTHING: &str = "Nothing has this name.";

/// Something that was found.
#[derive(Clone, Debug, PartialEq)]
enum Found {
    Result(String),
    Date(dates::Answer),
    Tool(Tool),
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
            Self::Tool(tool) => tool.name,
            Self::Program(program) => &program.name,
            Self::Timer(_, name) => name,
        }
    }

    fn icon(&self) -> &'static str {
        match self {
            Self::Result(_) | Self::Date(_) => icons::EQUALS,
            Self::Tool(tool) => tool.icon,
            Self::Program(_) => icons::PROGRAM,
            Self::Timer(..) => icons::TIMER,
        }
    }

    /// What Return does with it.
    fn action(&self) -> &'static str {
        match self {
            Self::Result(_) | Self::Date(_) => "copies the result",
            Self::Timer(..) => "starts it",
            Self::Tool(tool) => match &tool.request {
                Request::Snap(_) => "moves the window that you used last",
                Request::Awake(_) => "turns it on or off",
                Request::Timer(_) => "stops it",
                Request::Capture(_) | Request::Draw => "starts it",
                _ => "opens it",
            },
            Self::Program(_) => "opens it",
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
            Self::Tool(tool) => match &tool.keys {
                Some(keys) => format!("{}, {keys}", tool.name),
                None => tool.name.into(),
            },
            Self::Program(program) => program.name.clone(),
            Self::Timer(_, name) => name.clone(),
        }
    }
}

/// Something that boomrust does.
#[derive(Clone, Debug, PartialEq)]
struct Tool {
    name: &'static str,
    /// What people also call it.
    words: &'static str,
    request: Request,
    icon: &'static str,
    keys: Option<String>,
}

/// What is there for each tool that is on. What is needed most comes first.
fn tools(settings: &Settings) -> Vec<Tool> {
    let capture = Request::Capture;
    let all = [
        (
            Switch::Screenshots,
            "Capture",
            "screenshot picture snapshot",
            capture(Then::Choose),
            icons::CAPTURE,
            Some(Purpose::Choose),
        ),
        (
            Switch::Recording,
            "Record",
            "video movie gif film",
            capture(Then::Record),
            icons::RECORD,
            Some(Purpose::Record),
        ),
        (
            Switch::CopyText,
            "Copy Text from Screen",
            "ocr read qr code scan",
            capture(Then::Text),
            icons::SCAN_TEXT,
            Some(Purpose::Text),
        ),
        (
            Switch::ColorPicker,
            "Pick a Color",
            "colour pipette hex rgb",
            capture(Then::Color),
            icons::PIPETTE,
            Some(Purpose::Color),
        ),
        (
            Switch::DrawOnScreen,
            "Draw on Screen",
            "annotate pen arrow mark present",
            Request::Draw,
            icons::DRAW,
            Some(Purpose::Draw),
        ),
        (
            Switch::ScreenRuler,
            "Measure the Screen",
            "ruler pixels size distance",
            capture(Then::Measure),
            icons::RULER,
            Some(Purpose::Ruler),
        ),
        (
            Switch::KeepAwake,
            "Keep Awake",
            "sleep display caffeine coffee",
            Request::Awake(awake::Wish::Toggle),
            icons::COFFEE,
            None,
        ),
        (
            Switch::ClipboardHistory,
            "Clipboard History",
            "copied paste copies",
            Request::History,
            icons::CLIPBOARD,
            Some(Purpose::History),
        ),
        (
            Switch::ChangeText,
            "Change Copied Text",
            "compare difference json base64 uppercase sort lines link",
            Request::Change,
            icons::LETTERS,
            Some(Purpose::Change),
        ),
        (
            Switch::TextSnippets,
            "Text Snippets",
            "templates phrases saved texts",
            Request::Snippets,
            icons::SNIPPET,
            Some(Purpose::Snippets),
        ),
        (
            Switch::PasswordMaker,
            "Make a Password",
            "generate random secret",
            Request::Password,
            icons::KEY,
            None,
        ),
        (
            Switch::ConvertPictures,
            "Convert Pictures",
            "jpeg jpg png webp resize smaller photos images files",
            Request::Convert,
            icons::CONVERT,
            Some(Purpose::Convert),
        ),
        (
            Switch::RenameFiles,
            "Rename Files",
            "names number batch",
            Request::Rename,
            icons::RENAME,
            None,
        ),
        (
            Switch::SystemMonitor,
            "System Monitor",
            "processor cpu memory ram disk network programs busy slow",
            Request::Monitor,
            icons::ACTIVITY,
            Some(Purpose::Monitor),
        ),
        (
            Switch::PortFinder,
            "Open Ports",
            "localhost server network port",
            Request::Ports,
            icons::PORT,
            Some(Purpose::Ports),
        ),
    ];
    let keys = |purpose| {
        let keys = settings.active_shortcut(purpose)?;
        Some(keys.symbols())
    };
    let end = Tool {
        name: "Settings",
        words: "preferences options shortcuts keys",
        request: Request::Settings,
        icon: icons::TOOLS,
        keys: None,
    };
    all.into_iter()
        .filter(|(tool, ..)| settings.is_on(*tool))
        .map(|(_, name, words, request, icon, purpose)| Tool {
            name,
            words,
            request,
            icon,
            keys: purpose.and_then(keys),
        })
        .chain([end])
        .collect()
}

/// Where a window can go. Without a word for it, they would only hide the others.
fn places(settings: &Settings) -> Vec<Tool> {
    if !settings.snap_windows {
        return Vec::new();
    }
    let moves = Purpose::ALL.into_iter().filter_map(|purpose| {
        Some(Tool {
            name: purpose.name(),
            words: "window move arrange",
            request: Request::Snap(purpose.place()?),
            icon: icons::SNAP,
            keys: settings.active_shortcut(purpose).map(|keys| keys.symbols()),
        })
    });
    moves.collect()
}

/// How well it fits. Its name counts more than another word for it.
fn rank(found: &Found, typed: &str) -> Option<u32> {
    /// More than any rank of a name.
    const WORD: u32 = 10;
    let by_name = search::rank(found.name(), typed);
    by_name.or_else(|| match found {
        // One letter is in nearly all of them.
        Found::Tool(tool) if typed.trim().chars().count() > 1 => {
            let mut words = tool.words.split(' ');
            let typed = typed.trim().to_lowercase();
            words.any(|word| word.starts_with(&typed)).then_some(WORD)
        }
        _ => None,
    })
}

/// What the page of the main window should do after the search.
#[derive(Clone, Debug, PartialEq)]
pub enum Left {
    Closed,
    Asked(Request),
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
    /// What was copied last.
    said: Option<String>,
    /// It lies over a page of the main window.
    is_over: bool,
    /// What runs, if the main window has said so.
    running: Running,
    scroll: ScrollHandle,
}

impl EventEmitter<Left> for QuickSearch {}

impl QuickSearch {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| SearchField::new("What do you want to do?", window, cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.marked = 0;
            this.problem = None;
            this.said = None;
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
            said: None,
            is_over: false,
            running: Running::default(),
            scroll: ScrollHandle::new(),
        };
        this.find(cx);
        this.look(cx);
        this
    }

    /// The same for the main window.
    pub fn over(
        outside: Shared,
        running: Running,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self::new(outside, window, cx);
        this.is_over = true;
        this.running = running;
        this.find(cx);
        this
    }

    pub fn set_running(&mut self, running: Running, cx: &mut Context<Self>) {
        self.running = running;
        self.find(cx);
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.is_over {
            true => cx.emit(Left::Closed),
            false => window.remove_window(),
        }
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
        let moves = match typed.trim() {
            "" => Vec::new(),
            _ => places(&settings),
        };
        let stop = self.running.timer.map(|_| Tool {
            name: "Stop the Timer",
            words: "timer end",
            request: Request::Timer(timer::Wish::Stop),
            icon: icons::TIMER,
            keys: None,
        });
        let own = tools(&settings).into_iter().chain(stop).chain(moves);
        let mut found: Vec<_> = own
            .map(Found::Tool)
            .chain(usual)
            .chain(programs)
            .filter_map(|found| Some((rank(&found, &typed)?, found)))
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

    /// Opens what is marked, or copies the result. After that it is no longer needed.
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(found) = self.shown.get(self.marked).cloned() else {
            return;
        };
        let request = match &found {
            Found::Result(text) | Found::Date(dates::Answer { text, .. }) => {
                match self.outside.copy_text(text) {
                    // The result may be needed for the next one.
                    Ok(()) if self.is_over => {
                        self.said = Some(format!("Copied {text}"));
                        return cx.notify();
                    }
                    Ok(()) => return window.remove_window(),
                    Err(reason) => {
                        let what = "The result could not be copied.";
                        self.problem = Some(format!("{what} {reason}"));
                        return cx.notify();
                    }
                }
            }
            Found::Program(program) => {
                if let Err(reason) = self.outside.start_program(program) {
                    let name = found.name();
                    self.problem = Some(format!("{name} could not be opened. {reason}"));
                    return cx.notify();
                }
                return self.close(window, cx);
            }
            Found::Timer(span, _) => Request::Timer(timer::Wish::Start(*span)),
            Found::Tool(tool) => tool.request.clone(),
        };
        if self.is_over {
            return cx.emit(Left::Asked(request));
        }
        self.outside.send(FromWindow::Do(request));
        window.remove_window();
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
            Found::Tool(Tool {
                request: Request::Awake(_),
                ..
            }) => self.running.awake.map(|awake| {
                let now = std::time::UNIX_EPOCH + Duration::from_secs(self.outside.now());
                awake.state(now, self.outside.local_time())
            }),
            Found::Tool(tool) => tool.keys.clone(),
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
            .p(px(8.0))
            .children(rows)
    }

    /// What one can type, or what Return does now.
    fn hint(&self, cx: &Context<Self>) -> String {
        if let Some(said) = &self.said {
            return said.clone();
        }
        if self.search.read(cx).text().is_empty() {
            let settings = self.outside.settings_file().load().settings;
            let more = [
                (settings.timer, ", timer 10 min"),
                (settings.password_maker, ", password"),
            ];
            let more = more.into_iter().filter(|(is_on, _)| *is_on);
            let more: String = more.map(|(_, what)| what).collect();
            return format!("Also try: 24 * 7, 5 km in miles, days until 24 dec{more}");
        }
        match self.shown.get(self.marked) {
            Some(found) => format!("{} {}", symbols("enter"), found.action()),
            None => "Try another word for it.".into(),
        }
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        // Only what has happened is read out by itself. The rest would be in the way of the list.
        let hint = match self.said {
            Some(_) => message("hint", self.hint(cx), Urgency::WhenQuiet).text_color(colors.focus),
            None => words("hint", self.hint(cx)).text_color(colors.quiet),
        };
        div()
            .flex_none()
            .px(px(16.0))
            .py(px(8.0))
            .border_t_1()
            .border_color(colors.line)
            .children(self.problem.clone().map(|problem| alert(problem, colors)))
            .child(hint.text_size(px(SMALL)))
    }

    fn body(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let body = div().flex().flex_1().min_h_0();
        if !self.shown.is_empty() {
            return body.child(self.list(colors, cx));
        }
        if self.programs.is_none() {
            // This takes only a moment, and a message would flicker.
            return body;
        }
        body.items_center()
            .justify_center()
            .px(px(64.0))
            .child(message("nothing", NOTHING, Urgency::WhenQuiet).text_color(colors.quiet))
    }

    fn with_keys(&self, page: Div, cx: &mut Context<Self>) -> Div {
        page.key_context(QUICK)
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| this.mark(this.marked + 1, cx)))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| {
                this.mark(this.marked.saturating_sub(1), cx);
            }))
            .on_action(cx.listener(|this, _: &CopyMarked, window, cx| this.open(window, cx)))
    }

    /// A card over the page, which is darker meanwhile.
    fn card(&self, colors: Colors, window: &Window, cx: &mut Context<Self>) -> Div {
        let close = button("close-search", "Esc", colors)
            .aria_label("Close the search")
            .px(px(8.0))
            .text_size(px(SMALL))
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)));
        let top = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .p(px(12.0))
            .border_b_1()
            .border_color(colors.line)
            .child(self.search.clone())
            .child(close);
        let card = floating(colors)
            .id("search-card")
            .debug_selector(|| "search-card".into())
            .role(Role::Dialog)
            .aria_label("Search")
            .flex_col()
            .items_stretch()
            .gap(px(0.0))
            .p(px(0.0))
            .w(px(WIDTH))
            .max_w_full()
            .h(px(HEIGHT))
            .max_h_full()
            // A click on it is not one next to it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(top)
            .child(self.body(colors, cx))
            .child(self.bottom(colors, cx));
        let behind = frame::round(div(), window, true, true)
            .size_full()
            .occlude()
            .bg(shade())
            .flex()
            .justify_center()
            .px(px(24.0))
            .pt(px(BAR))
            .pb(px(24.0))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close(window, cx)),
            )
            .child(card);
        // The keyboard stays in the field, and everything else has its own key.
        frame::inside(self.with_keys(ground(colors), cx), window)
            .absolute()
            .inset_0()
            .on_action(|_: &NextControl, _, _| {})
            .on_action(|_: &PreviousControl, _, _| {})
            .child(behind)
    }
}

impl Render for QuickSearch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        crate::platform::graphics::tidy_soon();
        let colors = Colors::of(window);
        if self.is_over {
            return self.card(colors, window, cx).into_any_element();
        }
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
        let page = self
            .with_keys(root(colors), cx)
            .child(
                frame::round(div(), window, true, true)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(bar)
                    .child(self.body(colors, cx))
                    .child(self.bottom(colors, cx)),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window).into_any_element()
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
            stand_in::{StandIn, keys},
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
        let first = ["Capture", "Record", "Settings", "Calendar", "Notes"];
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
        for tool in &found {
            let found = Found::Tool(tool.clone());
            for word in tool.words.split(' ') {
                assert!(rank(&found, word).is_some(), "{word}");
            }
        }
    }

    #[gpui::test]
    fn other_words_and_places_are_found(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        cx.simulate_input("screenshot");
        assert_eq!(names(&view, cx), ["Capture"]);
        let on = Change::Switch(Switch::SnapWindows, true);
        outside.settings_file().save(&on).unwrap();
        for _ in 0..10 {
            keys(cx, "backspace");
        }
        let is_place = |name: &String| name.starts_with("Snap");
        assert!(!names(&view, cx).iter().any(is_place), "only with a word");
        cx.simulate_input("left half");
        assert_eq!(names(&view, cx), ["Snap to the left half"]);
        keys(cx, "enter");
        let request = Request::Snap(crate::core::snap::Place::Left);
        assert_eq!(*outside.sent.borrow(), [FromWindow::Do(request)]);
    }

    #[gpui::test]
    fn a_result_is_copied(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        cx.simulate_input("(12+8)*3");
        assert_eq!(names(&view, cx), ["60"]);
        view.update(cx, |view, _| {
            assert_eq!(view.shown[0].action(), "copies the result")
        });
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
        view.update(cx, |view, _| {
            assert_eq!(view.shown[0].action(), "starts it")
        });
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
        let row = cx.debug_bounds("found 4").unwrap();
        cx.simulate_click(row.center(), gpui::Modifiers::default());
        cx.run_until_parked();
        assert_eq!(*outside.started.borrow(), ["Notes"]);
    }
}
