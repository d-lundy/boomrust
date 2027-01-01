//! The main window: its areas on the left, and the search at the top. It is one process that ends when the
//! window closes.
//!
//! While something looks at the screen, this window would be in the way. Then it closes, its process stays, and
//! the menu bar process says when it may come back. What has to survive that is in the `Hub`.

mod captures;
mod clipboard;
mod colors;
mod compare;
mod copies;
mod files;
mod first;
mod gauges;
mod home;
mod passwords;
mod places;
mod running;
mod searching;
mod settings;
mod shelf;
mod starts;
mod system;

use std::{thread::available_parallelism, time::Duration};

use gpui::{
    Bounds, Context, Div, Entity, FontWeight, Pixels, QuitMode, Role, Task, Window, WindowBounds,
    WindowOptions, div, point, prelude::*, px, size,
};

pub use self::{
    captures::nothing,
    files::Complete,
    starts::{Start, of_home, switches_of},
};
use self::{
    captures::{Grid, Kind},
    clipboard::Part,
    colors::Chosen,
    copies::Copies,
    files::{Files, Work},
    gauges::{Past, remember},
    passwords::Passwords,
    places::{Moving, moving},
    running::Other,
    searching::Searching,
    shelf::{Item, Shelf},
    starts::tools_of,
    system::{System, View},
};
use super::{
    News, Shared,
    controls::{BAR, CORNER, Colors, Look, SMALL, Urgency, callout, message, pressable, title_bar},
    icons,
    keys::{
        AREA_KEYS, AddImage, CloseWindow, FindAnything, GoTo, MAIN, OpenSettings, Save, symbols,
    },
    next_news,
    page::{Page, Title},
    permission_field::{self, PermissionField},
    settings::SettingsPage,
    snippets::SnippetsWindow,
};
use crate::core::{
    color::ColorFormat,
    document::Color,
    history::{Entry, Source},
    message::{FromWindow, Running, ToWindow},
    monitor::{Counters, Load},
    request::Request,
    settings::{Change, Settings, Switch},
    snap::Place,
    update::Stage,
    vault::Key,
};

const WIDTH: f32 = 1000.0;
const HEIGHT: f32 = 640.0;
/// The smallest one in which everything has its place.
const LEAST: (f32, f32) = (760.0, 560.0);
const SIDE: f32 = 176.0;
const SEARCH: f32 = 232.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Area {
    #[default]
    Home,
    Captures,
    Colors,
    Clipboard,
    Files,
    Windows,
    System,
    /// At the bottom of the list, and not one of those that can be turned off.
    Settings,
}

impl Area {
    pub const ALL: [Self; AREA_KEYS.len()] = [
        Self::Home,
        Self::Captures,
        Self::Colors,
        Self::Clipboard,
        Self::Files,
        Self::Windows,
        Self::System,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Home => "Home",
            Self::Captures => "Captures",
            Self::Colors => "Colors",
            Self::Clipboard => "Clipboard",
            Self::Files => "Files",
            Self::Windows => "Windows",
            Self::System => "System",
            Self::Settings => "Settings",
        }
    }

    fn sign(self) -> &'static str {
        match self {
            Self::Home => icons::HOUSE,
            Self::Captures => icons::IMAGES,
            Self::Colors => icons::PALETTE,
            Self::Clipboard => icons::CLIPBOARD,
            Self::Files => icons::FILES,
            Self::Windows => icons::SNAP,
            Self::System => icons::ACTIVITY,
            Self::Settings => icons::SLIDERS,
        }
    }

    fn is_shown(self, settings: &Settings) -> bool {
        let tools = tools_of(self);
        tools.is_empty() || tools.iter().any(|tool| settings.is_on(*tool))
    }
}

/// What the menu bar process has told about a list. `None` until it has.
type List = Option<(Key, Vec<Entry>)>;

/// What all areas share. It stays while the window is away.
pub struct Hub {
    outside: Shared,
    settings: Settings,
    area: Area,
    copied: List,
    recent: List,
    /// Keep Awake and the timer.
    running: Running,
    shelf: Shelf,
    /// Which captures are shown, and the one that is chosen.
    kind: Kind,
    chosen: Option<Item>,
    /// The colors that were picked last, and the one that the page is about.
    colors: Vec<Color>,
    color: Option<Chosen>,
    /// Where another window was sent last.
    place: Place,
    /// Whether Home asks somebody new what to do first.
    is_new: bool,
    /// Where the window was when it went away for a moment.
    resting: Option<WindowBounds>,
    /// Made when they are seen first.
    snippets: Option<Entity<SnippetsWindow>>,
    files: Files,
    /// What the window should show next.
    wish: Option<Request>,
    /// What is known about a newer version.
    update: Stage,
    /// What the desktop calls its keys, as it has said it.
    kept: Vec<ToWindow>,
    /// What the page Settings has not heard yet.
    about_shortcuts: Vec<ToWindow>,
    problem: Option<String>,
    /// Why the history did not do what was asked last.
    refused: Option<String>,
}

impl Hub {
    fn new(outside: Shared, is_new: bool) -> Self {
        let loaded = outside.settings_file().load();
        Self {
            outside,
            settings: loaded.settings,
            area: Area::default(),
            copied: None,
            recent: None,
            running: Running::default(),
            shelf: Shelf::default(),
            kind: Kind::default(),
            chosen: None,
            colors: Vec::new(),
            color: None,
            place: Place::Left,
            is_new,
            resting: None,
            snippets: None,
            files: Files::default(),
            wish: None,
            update: Stage::Quiet,
            kept: Vec::new(),
            about_shortcuts: Vec::new(),
            problem: loaded.problem,
            refused: None,
        }
    }

    fn hear(&mut self, news: News, cx: &mut Context<Self>) {
        match news {
            News::History(Source::Copied, key, entries) => self.copied = Some((key, entries)),
            News::History(Source::Recent, key, entries) => self.recent = Some((key, entries)),
            News::Message(ToWindow::SettingsChanged) => {
                self.read_settings();
                self.read_files(cx);
            }
            News::Message(ToWindow::Colors(colors)) => {
                if self.colors.first() != colors.first() {
                    self.color = colors.first().map(|&newest| Chosen::new(newest));
                }
                self.colors = colors;
            }
            News::Message(ToWindow::Captures) => self.read_files(cx),
            News::Message(ToWindow::Running(running)) => self.running = running,
            News::Message(ToWindow::Show(request)) => self.wish = Some(request),
            News::Message(ToWindow::HistoryRefused(reason)) => self.refused = Some(reason),
            News::Message(ToWindow::Update(stage)) => {
                if let Stage::Failed(reason) = &stage
                    && self.area != Area::Settings
                {
                    self.refused = Some(reason.clone());
                }
                self.update = stage;
            }
            News::Message(news @ ToWindow::ShortcutIs(..)) => {
                self.kept.push(news.clone());
                self.about_shortcuts.push(news);
            }
            // One has to see it, wherever one is.
            News::Message(news @ ToWindow::ShortcutFailed(..)) => {
                self.about_shortcuts.push(news);
                self.wish = Some(Request::Settings);
            }
            News::Message(
                news @ (ToWindow::ShortcutReady
                | ToWindow::ShortcutRefused(_)
                | ToWindow::ShortcutArrived),
            ) => self.about_shortcuts.push(news),
            News::Message(_) => return,
        }
        cx.notify();
    }

    fn read_settings(&mut self) {
        let loaded = self.outside.settings_file().load();
        self.settings = loaded.settings;
        self.problem = loaded.problem;
        // What is off has forgotten everything.
        if !self.settings.clipboard_history {
            self.copied = None;
        }
        if !self.settings.tools().recent_captures {
            self.recent = None;
        }
        if !self.settings.color_picker {
            self.colors.clear();
            self.color = None;
        }
        if !self.area.is_shown(&self.settings) {
            self.area = Area::Home;
        }
    }

    /// Starts a tool. If this window would be in its way, it goes away until that is over.
    fn start(&mut self, request: &Request, window: &mut Window) {
        self.is_new = false;
        if !Start::needs_screen(request) {
            return self.outside.send(FromWindow::Now(request.clone()));
        }
        self.resting = Some(window.window_bounds());
        self.outside.send(FromWindow::Do(request.clone()));
        window.remove_window();
    }
}

pub struct MainWindow {
    hub: Entity<Hub>,
    page: Page,
    grid: Grid,
    /// Ticks as long as something is shown that changes by itself.
    clock: Option<Task<()>>,
    counters: Option<Counters>,
    /// `None` before the second look.
    load: Option<Load>,
    past: Past,
    /// Why the last look said nothing.
    problem: Option<String>,
    system: System,
    /// Of the area Clipboard.
    part: Part,
    copies: Copies,
    passwords: Passwords,
    /// A time that is being typed.
    other: Option<Other>,
    /// The search, while it lies over the page.
    search: Option<Searching>,
    /// Made when it is opened first.
    settings: Option<Entity<SettingsPage>>,
    /// The place under the mouse pointer.
    seen_place: Option<Place>,
    moving: Moving,
    /// Whether boomrust may see the screen.
    seeing: Entity<PermissionField>,
    /// Somebody wanted to capture, and it may not.
    asks_to_see: bool,
    /// What was copied last in the area Colors, or why not.
    copied_color: Option<Result<(ColorFormat, String), String>>,
    /// What happened to an entry of the clipboard.
    copied: Option<(u64, Result<(), String>)>,
}

impl MainWindow {
    fn new(hub: Entity<Hub>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&hub, window, |this, _, window, cx| {
            this.follow_wish(window, cx);
            this.follow_captures(window, cx);
            this.find_copies(cx);
            this.tell_search(cx);
            this.tell_settings(cx);
        })
        .detach();
        // Files can have moved while another program was in front.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.hub.update(cx, Hub::read_files);
                match this.hub.read(cx).area {
                    Area::System => this.look_at_ports(cx),
                    Area::Clipboard => this.look_at_clipboard(cx),
                    _ => {}
                }
            }
        })
        .detach();
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            let asks = view.update(cx, |this, cx| this.asks_to_close(window, cx));
            !asks.unwrap_or(false)
        });
        hub.update(cx, Hub::read_files);
        let outside = hub.read(cx).outside.clone();
        let moving = moving(&outside, window, cx);
        if let Some(moving) = &moving {
            cx.observe(moving, |_, _, cx| cx.notify()).detach();
        }
        let seeing = cx.new(|cx| {
            PermissionField::new(
                outside.clone(),
                permission_field::Kind::SeeScreen,
                window,
                cx,
            )
        });
        cx.observe(&seeing, |_, _, cx| cx.notify()).detach();
        let mut this = Self {
            hub,
            page: Page::new(window, cx),
            grid: Grid::new(cx),
            clock: None,
            counters: None,
            load: None,
            past: Past::new(),
            problem: None,
            system: System::new(cx),
            part: Part::default(),
            copies: Copies::new(cx),
            passwords: Passwords::new(cx),
            other: None,
            search: None,
            settings: None,
            seen_place: None,
            moving,
            seeing,
            asks_to_see: false,
            copied_color: None,
            copied: None,
        };
        this.find_copies(cx);
        this.follow_wish(window, cx);
        if this.hub.read(cx).area == Area::System {
            this.look_at_ports(cx);
        }
        this
    }

    /// Shows where something is done that the menu or a shortcut asked for.
    fn follow_wish(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(wish) = self.hub.update(cx, |hub, _| hub.wish.take()) {
            self.show_place(&wish, window, cx);
        }
    }

    /// Whether this window has a place for it.
    fn show_place(
        &mut self,
        request: &Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let view = match request {
            Request::Monitor => View::Programs,
            Request::Ports => View::Ports,
            Request::Password => {
                self.show_part(Part::Passwords, window, cx);
                return true;
            }
            Request::Colors => {
                self.go_to(Area::Colors, cx);
                return true;
            }
            Request::Settings => {
                self.show_settings(None, window, cx);
                return true;
            }
            Request::Recent => {
                self.go_to(Area::Captures, cx);
                self.focus_captures(window, cx);
                if !self.hub.read(cx).settings.recent_captures {
                    let reason = "To find captures here that you did not save, turn on Keep recent captures in \
                                  Settings, under Captures.";
                    self.hub
                        .update(cx, |hub, _| hub.refused = Some(reason.into()));
                }
                return true;
            }
            Request::Places => {
                self.go_to(Area::Windows, cx);
                return true;
            }
            Request::History | Request::Change => {
                self.show_part(Part::History, window, cx);
                self.show_newest_copy(cx);
                return true;
            }
            Request::Snippets => {
                self.show_part(Part::Snippets, window, cx);
                return true;
            }
            Request::Convert => {
                self.show_work(Work::Convert, window, cx);
                return true;
            }
            Request::Rename => {
                self.show_work(Work::Rename, window, cx);
                return true;
            }
            _ => return false,
        };
        self.go_to(Area::System, cx);
        self.show_list(view, window, cx);
        true
    }

    fn go_to(&mut self, area: Area, cx: &mut Context<Self>) {
        let is_new = self.hub.update(cx, |hub, cx| {
            cx.notify();
            // Whoever has looked around knows what to do. Home is then as it always is.
            hub.is_new = false;
            area.is_shown(&hub.settings) && std::mem::replace(&mut hub.area, area) != area
        });
        if is_new {
            self.leave_settings(cx);
            self.page.to_top();
            self.asks_to_see = false;
            self.copied = None;
            self.copied_color = None;
            self.seen_place = None;
            self.other = None;
            self.passwords.forget();
            self.hub.update(cx, |hub, _| hub.refused = None);
            match area {
                Area::System => self.look_at_ports(cx),
                Area::Clipboard => self.look_at_clipboard(cx),
                _ => {}
            }
        }
    }

    /// Saves a setting. The menu bar process does what it says.
    fn save(&self, change: &Change, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, cx| {
            let saved = hub.outside.settings_file().save(change);
            hub.read_settings();
            match saved {
                Ok(()) => hub.outside.send(FromWindow::SettingsChanged),
                Err(reason) => hub.problem = Some(reason),
            }
            hub.read_files(cx);
            cx.notify();
        });
    }

    /// Begins or ends the clock, which also looks at what the computer does if `looks`.
    fn follow_clock(&mut self, is_needed: bool, looks: bool, cx: &mut Context<Self>) {
        if !looks {
            self.counters = None;
            self.load = None;
            self.past.clear();
            self.problem = None;
        }
        if !is_needed {
            self.clock = None;
        } else if self.clock.is_none() {
            self.clock = Some(cx.spawn(async move |this, cx| {
                for tick in 0_u32.. {
                    let counters = this.update(cx, |this, cx| {
                        // Drawing less often lets the system take back the memory for it.
                        if this.hub.read(cx).running.timer.is_some() {
                            cx.notify();
                        }
                        let hub = this.hub.read(cx);
                        let looks = hub.settings.is_on(Switch::SystemMonitor);
                        // The second look comes soon, because only two together say something.
                        let is_time = tick == 0 || tick % 2 == 1;
                        (looks && is_time).then(|| hub.outside.counters())
                    });
                    let Ok(counters) = counters else {
                        return;
                    };
                    if let Some(look) = counters {
                        let look = cx.background_executor().spawn(async move { look() });
                        let look = look.await;
                        let _ = this.update(cx, |this, cx| {
                            this.problem = look.as_ref().err().cloned();
                            let look = look.ok();
                            let cores = available_parallelism().map_or(1, usize::from);
                            if let (Some(old), Some(new)) = (&this.counters, &look) {
                                let load = Load::between(old, new, cores);
                                remember(&mut this.past, &load);
                                this.load = Some(load);
                            }
                            this.counters = look;
                            cx.notify();
                        });
                    }
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
            }));
        }
    }

    fn open(&mut self, request: &Request, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_place(request, window, cx) {
            self.start(request, window, cx);
        }
    }

    /// Without the permission, this window stays and asks for it. GNOME shows its question only above a window of
    /// boomrust, so a capture could not do that.
    fn start(&mut self, request: &Request, window: &mut Window, cx: &mut Context<Self>) {
        let captures = matches!(request, Request::Capture(_));
        self.asks_to_see = captures && self.seeing.read(cx).needs_help();
        if self.asks_to_see {
            self.page.to_top();
            return cx.notify();
        }
        self.hub.update(cx, |hub, _| hub.start(request, window));
    }

    /// The areas, and Settings at the bottom. The three buttons of the window are above it.
    fn side(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let hub = self.hub.read(cx);
        let (open, settings) = (hub.area, hub.settings.clone());
        let item = |name: &'static str, shape, is_open: bool| {
            let look = if is_open { Look::Here } else { Look::Bare };
            let colors = colors.on_marked(is_open);
            let color = if is_open { colors.focus } else { colors.quiet };
            pressable(name, name, look, colors)
                .px(px(6.0))
                .gap(px(8.0))
                .justify_start()
                .font_weight(FontWeight::MEDIUM)
                .child(icons::icon(shape, color))
                .child(div().flex_1().child(name))
        };
        let needs_help = self.settings_need_help(cx);
        let has_update = matches!(hub.update, Stage::Found(..));
        let areas = Area::ALL.into_iter().filter(|one| one.is_shown(&settings));
        let areas = areas.map(|area| {
            let is_open = area == open;
            item(area.name(), area.sign(), is_open)
                .role(Role::Tab)
                .aria_selected(is_open)
                .on_click(cx.listener(move |this, _, _, cx| this.go_to(area, cx)))
        });
        let areas: Vec<_> = areas.collect();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SIDE))
            .border_r_1()
            .border_color(colors.line)
            .child(title_bar().h(px(BAR)))
            .child(
                div()
                    .id("areas")
                    .role(Role::TabList)
                    .aria_label("Areas")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .gap(px(2.0))
                    .px(px(8.0))
                    .children(areas),
            )
            .child(
                div().p(px(8.0)).child(
                    item("Settings", icons::SLIDERS, open == Area::Settings)
                        .role(Role::Button)
                        .when(has_update, |item| {
                            item.aria_description("There is a newer version")
                        })
                        .when(needs_help, |item| item.aria_description("Needs your help"))
                        .when(needs_help || has_update, |item| {
                            let color = if needs_help {
                                colors.error
                            } else {
                                colors.focus
                            };
                            item.child(div().size(px(8.0)).rounded_full().bg(color))
                        })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open(&Request::Settings, window, cx);
                        })),
                ),
            )
    }

    /// Looks like a field, and opens the search where one types.
    fn search(colors: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        const NAME: &str = "Search or calculate";
        pressable("search", NAME, Look::Field, colors)
            .role(Role::Button)
            .occlude()
            .w(px(SEARCH))
            .px(px(8.0))
            .gap(px(8.0))
            .rounded(px(CORNER))
            .child(icons::icon(icons::SEARCH, colors.quiet))
            .child(div().flex_1().text_color(colors.hint).child(NAME))
            .child(
                div()
                    .text_size(px(SMALL))
                    .text_color(colors.quiet)
                    .child(symbols("cmd-k")),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.show_search(window, cx);
            }))
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let hub = self.hub.read(cx);
        let area = hub.area;
        // The history says it next to what was clicked.
        let refused = hub.refused.as_ref().filter(|_| area != Area::Clipboard);
        // Settings say it themselves.
        let problem = hub.problem.as_ref().filter(|_| area != Area::Settings);
        let problem = problem.or(refused).cloned();
        let problem = problem.map(|problem| {
            let problem = message("problem", problem, Urgency::AtOnce).text_color(colors.error);
            div().pb(px(12.0)).child(problem)
        });
        let permission = self.asks_to_see.then(|| {
            let field = div().w_full().child(self.seeing.clone());
            div().pb(px(12.0)).child(callout(colors).child(field))
        });
        let above = [problem, permission].into_iter().flatten();
        let search = Some(Self::search(colors, cx).into_any_element());
        let side = Some(self.side(colors, cx));
        if !matches!(area, Area::Home | Area::System) {
            self.follow_clock(false, false, cx);
        }
        let title = Title(area.name(), search);
        let asks = self.is_first(cx);
        let page = if area != Area::Home || asks {
            let content = match area {
                Area::Home => self.first(colors, cx).into_any_element(),
                Area::System => self.system(colors, window, cx).into_any_element(),
                Area::Colors => self.colors(colors, cx).into_any_element(),
                Area::Files => self.files(colors, cx).into_any_element(),
                Area::Windows => self.places(colors, cx).into_any_element(),
                Area::Clipboard => self.clipboard(colors, window, cx).into_any_element(),
                Area::Settings => self.settings(window, cx).into_any_element(),
                _ => self.captures(colors, window, cx).into_any_element(),
            };
            let above = above.map(|one| one.flex_none().px(px(24.0)));
            let content = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .children(above)
                .child(content);
            self.page
                .fill(title, colors, side, content, None, window, cx)
        } else {
            let mut sections = self.home(colors, window, cx);
            sections.splice(0..0, above);
            self.page
                .show(title, colors, side, sections, None, window, cx)
        };
        let over = self.search.as_ref().map(Searching::shown);
        let page = page.children(over);
        page.key_context(MAIN)
            .capture_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                // With the search open, it is the one that closes.
                if this.close_search(window, cx) || this.asks_to_close(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, go: &GoTo, window, cx| {
                this.close_search(window, cx);
                if let Some(area) = Area::ALL.get(go.0) {
                    this.go_to(*area, cx);
                    match this.hub.read(cx).area {
                        Area::Captures => this.focus_captures(window, cx),
                        Area::Clipboard => this.focus_part(window, cx),
                        Area::Files => this.focus_work(window, cx),
                        _ => {}
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &AddImage, _, cx| {
                if this.search.is_none() {
                    this.add_files(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Save, _, cx| {
                if this.search.is_none() {
                    this.start_work(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open(&Request::Settings, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FindAnything, window, cx| {
                this.show_search(window, cx);
            }))
    }
}

fn options(bounds: WindowBounds) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(bounds),
        window_min_size: Some(super::least(size(px(LEAST.0), px(LEAST.1)))),
        titlebar: Some(gpui::TitlebarOptions {
            title: Some("boomrust".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(19.0), px(19.0))),
        }),
        ..super::usual_options()
    }
}

/// Opens the window, and again each time it was away.
pub fn open(outside: Shared, is_new: bool, cx: &mut gpui::App) {
    let hub = cx.new(|_| Hub::new(outside, is_new));
    // The window may be gone for a while.
    cx.set_quit_mode(QuitMode::Explicit);
    let rests = hub.clone();
    cx.on_window_closed(move |cx, _| {
        if rests.read(cx).resting.is_none() && cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    let place: Bounds<Pixels> = super::place(size(px(WIDTH), px(HEIGHT)), cx);
    show(&hub, WindowBounds::Windowed(place), cx);
    cx.spawn(async move |cx| {
        loop {
            let news = cx.background_executor().spawn(async { next_news() });
            let news = news.await;
            let was_last = news.is_none();
            cx.update(|cx| match news {
                // Without the menu bar process this window can do nothing but save a snippet.
                None if asks_to_close(&hub, cx) => {}
                None => cx.quit(),
                Some(News::Message(news @ (ToWindow::ComeForward | ToWindow::Resume))) => {
                    match hub.update(cx, |hub, _| hub.resting.take()) {
                        Some(place) => show(&hub, place, cx),
                        None if news == ToWindow::ComeForward => come_forward(cx),
                        None => {}
                    }
                }
                Some(news) => hub.update(cx, |hub, cx| hub.hear(news, cx)),
            });
            if was_last {
                return;
            }
        }
    })
    .detach();
}

fn show(hub: &Entity<Hub>, place: WindowBounds, cx: &mut gpui::App) {
    super::come_to_front(cx);
    let hub = hub.clone();
    let build = move |window: &mut Window, cx: &mut gpui::App| {
        cx.new(|cx| MainWindow::new(hub, window, cx)).into()
    };
    let opening = super::open_window(options(place), Box::new(build), cx);
    super::finish_opening(opening, cx);
}

/// Whether a window asks something first. Then the process ends when that one is closed.
fn asks_to_close(hub: &Entity<Hub>, cx: &mut gpui::App) -> bool {
    // The window may be away right now.
    if cx.windows().is_empty() {
        return hub.update(cx, Hub::at_work).is_some();
    }
    cx.windows().into_iter().any(|window| {
        let asked = window.update(cx, |root, window, cx| {
            let main = root.downcast::<MainWindow>().ok()?;
            Some(main.update(cx, |main, cx| main.asks_to_close(window, cx)))
        });
        asked.ok().flatten().unwrap_or(false)
    })
}

fn come_forward(cx: &mut gpui::App) {
    for window in cx.windows() {
        let _ = window.update(cx, |_, window, _| window.activate_window());
    }
    super::come_to_front(cx);
    #[cfg(windows)]
    super::dialog::bring_window_forward();
}

#[cfg(test)]
mod tests;
