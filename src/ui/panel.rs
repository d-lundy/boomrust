//! The panel at the icon in the menu bar or the taskbar: what one starts most often, what runs right now, and
//! the last copies. It is a process of its own, which ends as soon as the user goes on somewhere else.

use std::{
    thread::available_parallelism,
    time::{Duration, SystemTime},
};

use gpui::{
    AnyElement, Context, Div, FocusHandle, FontWeight, Role, SharedString, Stateful, Task, Window,
    div, prelude::*, px,
};

use super::{
    News,
    controls::{
        CARD_CORNER, CONTROL, Colors, Look, SMALL, STATUS_ICON, Urgency, button, floating, ground,
        icon_button, keep_focus, main_button, message, pressable, words,
    },
    frame::SHADOW,
    history, icons,
    keys::{CloseWindow, NextControl, PreviousControl},
    main_window::{Start, of_home},
    outside::Shared,
};
use crate::core::{
    awake::{self, Length},
    history::{Entry, Source},
    message::{FromWindow, Running, ToWindow},
    monitor::{Counters, Load, percent},
    recording::time_text,
    request::Request,
    settings::{Settings, Switch},
    timer::{self, Span},
    update::{self, Stage},
    vault::Key,
};

const WIDTH: f32 = 340.0;
/// Around everything, and between its parts.
const PAD: f32 = 12.0;
const GAP: f32 = 8.0;
const CARD: f32 = 64.0;
/// How many cards are next to each other.
const ACROSS: usize = 3;
const ROW: f32 = 52.0;
const COPY: f32 = 32.0;
/// How many copies there are at most.
const COPIES: usize = 3;
/// The border above and below.
const LINES: f32 = 2.0;

/// The tools that have a row, in this order.
const ROWS: [Switch; 4] = [
    Switch::KeepAwake,
    Switch::Timer,
    Switch::SnapWindows,
    Switch::SystemMonitor,
];

fn starts(settings: &Settings) -> Vec<Start> {
    let all = of_home().into_iter();
    all.filter(|one| one.is_on(settings)).collect()
}

fn rows(settings: &Settings) -> Vec<Switch> {
    let all = ROWS.into_iter();
    all.filter(|one| settings.is_on(*one)).collect()
}

/// How large it is, which has to be known before it opens.
pub fn size_of(settings: &Settings, copies: usize, has_update: bool) -> (f32, f32) {
    let (starts, rows) = (starts(settings).len(), rows(settings).len());
    let list = |count: usize, height: f32| match count {
        0 => None,
        count => Some(count as f32 * height + LINES),
    };
    let starts = match starts.div_ceil(ACROSS) as f32 {
        0.0 => None,
        down => Some(down * (CARD + GAP) - GAP),
    };
    let has_nothing = starts.is_none() && rows == 0 && copies == 0;
    let parts = [
        has_update.then_some(CONTROL),
        starts,
        list(rows, ROW),
        list(copies.min(COPIES), COPY),
        has_nothing.then_some(CONTROL),
        Some(CONTROL),
    ];
    let parts: Vec<f32> = parts.into_iter().flatten().collect();
    let gaps = (parts.len() - 1) as f32 * PAD;
    let height = parts.iter().sum::<f32>() + gaps + 2.0 * PAD + LINES;
    (WIDTH, height)
}

pub struct Panel {
    outside: Shared,
    focus: FocusHandle,
    settings: Settings,
    running: Running,
    copied: Option<(Key, Vec<Entry>)>,
    /// How many copies there is room for.
    room: usize,
    stage: Option<Stage>,
    /// What happened to an entry of the clipboard.
    done: Option<(u64, Result<(), String>)>,
    counters: Option<Counters>,
    /// `None` before the second look.
    load: Option<Load>,
    was_active: bool,
    _clock: Option<Task<()>>,
}

impl Panel {
    pub fn new(
        outside: Shared,
        copies: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        keep_focus(&focus, window, cx);
        // Like a menu, it is gone once the user goes on somewhere else.
        cx.observe_window_activation(window, |this, window, _| match window.is_window_active() {
            true => this.was_active = true,
            false if this.was_active => window.remove_window(),
            false => {}
        })
        .detach();
        let settings = outside.settings_file().load().settings;
        let needs_clock = [Switch::Timer, Switch::SystemMonitor]
            .into_iter()
            .any(|tool| settings.is_on(tool));
        Self {
            outside,
            focus,
            settings,
            running: Running::default(),
            copied: None,
            room: copies.min(COPIES),
            stage: None,
            done: None,
            counters: None,
            load: None,
            was_active: window.is_window_active(),
            _clock: needs_clock.then(|| Self::clock(cx)),
        }
    }

    pub fn hear(&mut self, news: News, cx: &mut Context<Self>) {
        match news {
            News::History(Source::Copied, key, entries) => self.copied = Some((key, entries)),
            News::Message(ToWindow::Running(running)) => self.running = running,
            News::Message(ToWindow::Update(stage)) => self.stage = Some(stage),
            _ => return,
        }
        cx.notify();
    }

    /// Counts the timer down, and looks at what the computer does.
    fn clock(cx: &Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            for tick in 0_u32.. {
                let look = this.update(cx, |this, cx| {
                    if this.running.timer.is_some() {
                        cx.notify();
                    }
                    // The second look comes soon, because only two together say something.
                    let is_time = tick == 0 || tick % 2 == 1;
                    let looks = this.settings.is_on(Switch::SystemMonitor) && is_time;
                    looks.then(|| this.outside.counters())
                });
                let Ok(look) = look else {
                    return;
                };
                if let Some(look) = look {
                    let look = cx.background_executor().spawn(async move { look() }).await;
                    let _ = this.update(cx, |this, cx| {
                        let look = look.ok();
                        let cores = available_parallelism().map_or(1, usize::from);
                        if let (Some(old), Some(new)) = (&this.counters, &look) {
                            this.load = Some(Load::between(old, new, cores));
                        }
                        this.counters = look;
                        cx.notify();
                    });
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
        })
    }

    fn now(&self) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(self.outside.now())
    }

    /// Sends it and is out of the way.
    fn go_on(&self, message: FromWindow, window: &mut Window) {
        self.outside.send(message);
        window.remove_window();
    }

    fn leads(
        &self,
        button: Stateful<Div>,
        message: FromWindow,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        button.on_click(cx.listener(move |this, _, window, _| {
            this.go_on(message.clone(), window);
        }))
    }

    fn start(&self, what: Start, colors: Colors, cx: &Context<Self>) -> AnyElement {
        let more = match what.keys(&self.settings) {
            Some(keys) => format!("{}. {keys}", what.note),
            None => what.note.into(),
        };
        let card = pressable(what.name, what.name, Look::Card, colors)
            .role(Role::Button)
            .aria_description(more)
            .flex_1()
            .min_w_0()
            .h(px(CARD))
            .flex_col()
            .gap(px(8.0))
            .child(icons::icon(what.shape, colors.focus).size(px(STATUS_ICON)))
            .child(div().font_weight(FontWeight::MEDIUM).child(what.name));
        let message = match Start::needs_screen(&what.request) {
            true => FromWindow::Do(what.request),
            false => FromWindow::Now(what.request),
        };
        self.leads(card, message, cx).into_any_element()
    }

    fn cards(&self, colors: Colors, cx: &Context<Self>) -> Option<Div> {
        let starts = starts(&self.settings);
        if starts.is_empty() {
            return None;
        }
        let missing = starts.len().next_multiple_of(ACROSS) - starts.len();
        let mut cards: Vec<_> = starts
            .into_iter()
            .map(|one| self.start(one, colors, cx))
            .collect();
        cards.extend((0..missing).map(|_| div().flex_1().into_any_element()));
        let mut all = div().flex().flex_col().gap(px(GAP));
        while !cards.is_empty() {
            let row = cards.drain(..ACROSS);
            all = all.child(div().flex().gap(px(GAP)).children(row));
        }
        Some(all)
    }

    /// Something that can be done without leaving.
    fn asks(
        &self,
        name: &'static str,
        label: &'static str,
        request: Request,
        colors: Colors,
        cx: &Context<Self>,
    ) -> AnyElement {
        pressable(name, name, Look::Plain, colors)
            .role(Role::Button)
            .child(label)
            .px(px(8.0))
            .on_click(cx.listener(move |this, _, _, _| {
                this.outside.send(FromWindow::Now(request.clone()));
            }))
            .into_any_element()
    }

    fn row(&self, tool: Switch, colors: Colors, cx: &Context<Self>) -> Div {
        let mut is_on = false;
        let (shape, name, note, buttons) = match tool {
            Switch::KeepAwake => {
                let awake = self.running.awake;
                is_on = awake.is_some();
                let start = |length| Request::Awake(awake::Wish::Start(length));
                let note = awake.map(|awake| awake.state(self.now(), self.outside.local_time()));
                let stop = Request::Awake(awake::Wish::Stop);
                let buttons = match is_on {
                    true => vec![self.asks("Stop keeping awake", "Stop", stop, colors, cx)],
                    false => vec![
                        self.asks(
                            "Keep awake for 1 hour",
                            "1 hour",
                            start(Length::Hour),
                            colors,
                            cx,
                        ),
                        self.asks(
                            "Keep awake until I stop it",
                            "Always",
                            start(Length::UntilStopped),
                            colors,
                            cx,
                        ),
                    ],
                };
                (icons::COFFEE, "Keep awake", note, buttons)
            }
            Switch::Timer => {
                let timer = self.running.timer;
                is_on = timer.is_some();
                let note = timer.map(|timer| format!("{} left", time_text(timer.left(self.now()))));
                let stop = Request::Timer(timer::Wish::Stop);
                let buttons = match is_on {
                    true => vec![self.asks("Stop the timer", "Stop", stop, colors, cx)],
                    false => Span::FEW
                        .iter()
                        .map(|span| {
                            let wish = Request::Timer(timer::Wish::Start(*span));
                            button(span.short(), span.short(), colors)
                                .aria_label(format!("Timer: {span}"))
                                .px(px(8.0))
                                .on_click(cx.listener(move |this, _, _, _| {
                                    this.outside.send(FromWindow::Now(wish.clone()));
                                }))
                                .into_any_element()
                        })
                        .collect(),
                };
                (icons::TIMER, "Timer", note, buttons)
            }
            Switch::SnapWindows => {
                let places = button("Places", "Places", colors).px(px(12.0));
                let places = self.leads(places, FromWindow::Now(Request::Places), cx);
                let note = Some("To a half or a corner".into());
                let buttons = vec![places.into_any_element()];
                (icons::SNAP, "Move a window", note, buttons)
            }
            _ => {
                let details = button("Details", "Details", colors).px(px(12.0));
                let details = self.leads(details, FromWindow::Now(Request::Monitor), cx);
                let note = match &self.load {
                    Some(load) => format!(
                        "Processor {}, memory {}",
                        percent(load.processor),
                        percent(load.memory.share())
                    ),
                    None => "Looking…".into(),
                };
                let buttons = vec![details.into_any_element()];
                (icons::ACTIVITY, "System", Some(note), buttons)
            }
        };
        let color = if is_on { colors.focus } else { colors.quiet };
        let note = note.unwrap_or_else(|| "Off".into());
        let note = words(SharedString::from(format!("{name} now")), note)
            .truncate()
            .text_size(px(SMALL))
            .text_color(color);
        div()
            .flex()
            .items_center()
            .h(px(ROW))
            .px(px(12.0))
            .gap(px(8.0))
            .child(icons::icon(shape, color).size(px(STATUS_ICON)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(words(name, name).font_weight(FontWeight::MEDIUM))
                    .child(note),
            )
            .child(div().flex().flex_none().gap(px(4.0)).children(buttons))
    }

    /// Rows with lines between them, in a frame.
    fn framed(rows: Vec<impl IntoElement + Styled>, colors: Colors) -> Option<Div> {
        let rows: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(at, row)| match at {
                0 => row.into_any_element(),
                _ => row
                    .border_t_1()
                    .border_color(colors.line)
                    .into_any_element(),
            })
            .collect();
        let frame = div()
            .flex()
            .flex_col()
            .flex_none()
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(colors.line);
        (!rows.is_empty()).then(|| frame.children(rows))
    }

    /// One thing that was copied. A click copies it again.
    fn copy(
        &self,
        at: usize,
        entry: &Entry,
        key: &Key,
        colors: Colors,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let title = history::title(entry);
        let done = self.done.as_ref().filter(|(id, _)| *id == entry.id);
        let done = done.map(|(_, done)| match done {
            Ok(()) => message("copied", "Copied", Urgency::WhenQuiet).text_color(colors.focus),
            Err(reason) => message("copied", reason.clone(), Urgency::AtOnce)
                .truncate()
                .text_color(colors.error),
        });
        let id = SharedString::from(format!("last copy {at}"));
        let (entry, key) = (entry.clone(), key.clone());
        pressable(id.clone(), id, Look::Bare, colors)
            .role(Role::Button)
            .aria_label(format!("Copy again: {title}"))
            .h(px(COPY))
            .px(px(12.0))
            .gap(px(8.0))
            .justify_start()
            .child(icons::icon(history::sign(&entry), colors.quiet))
            .child(div().flex_1().min_w_0().truncate().child(title))
            .children(done.map(|done| done.text_size(px(SMALL))))
            .on_click(cx.listener(move |this, _, _, cx| {
                let done = history::copy(&this.outside, Source::Copied, &key, &entry, false);
                this.done = Some((entry.id, done));
                cx.notify();
            }))
    }

    fn copies(&self, colors: Colors, cx: &Context<Self>) -> Option<Div> {
        let (key, entries) = self.copied.as_ref()?;
        let some = entries.iter().take(self.room).enumerate();
        let rows = some.map(|(at, entry)| self.copy(at, entry, key, colors, cx));
        let frame = div()
            .flex()
            .flex_col()
            .flex_none()
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(colors.line);
        (self.room > 0 && !entries.is_empty()).then(|| frame.children(rows))
    }

    /// A newer version, if there is one.
    fn update(&self, colors: Colors, cx: &Context<Self>) -> Option<AnyElement> {
        let (line, is_usable) = self.stage.as_ref()?.menu_line()?;
        if !is_usable {
            return Some(
                words("update", line)
                    .text_color(colors.quiet)
                    .into_any_element(),
            );
        }
        let update = button("update", line, colors).w_full();
        let message = FromWindow::Update(update::Wish::Update);
        Some(self.leads(update, message, cx).into_any_element())
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let cards = self.cards(colors, cx);
        let rows = rows(&self.settings).into_iter();
        let rows = Self::framed(
            rows.map(|tool| self.row(tool, colors, cx)).collect(),
            colors,
        );
        let has_nothing = cards.is_none() && rows.is_none() && self.room == 0;
        let nothing = has_nothing.then(|| {
            let choose = button("choose", "Choose What boomrust Does…", colors).w_full();
            self.leads(choose, FromWindow::Now(Request::Settings), cx)
        });
        let home = main_button("Open boomrust", "Open boomrust", colors).flex_1();
        let settings = button("Settings", "Settings", colors).flex_1();
        let quit = icon_button("quit", icons::POWER, "Quit boomrust", Look::Plain, colors);
        let last = div()
            .flex()
            .flex_none()
            .gap(px(GAP))
            .child(self.leads(home, FromWindow::Now(Request::Home), cx))
            .child(self.leads(settings, FromWindow::Now(Request::Settings), cx))
            .child(self.leads(quit, FromWindow::Quit, cx));
        let panel = floating(colors)
            .id("panel")
            .role(Role::Dialog)
            .aria_label("boomrust")
            .size_full()
            .flex_col()
            .items_stretch()
            .p(px(PAD))
            .gap(px(PAD))
            .children(self.update(colors, cx))
            .children(cards)
            .children(rows)
            .children(self.copies(colors, cx))
            .children(nothing)
            // At the bottom, also if something above is gone by now.
            .child(div().flex().flex_1().items_end().child(last.w_full()));
        ground(colors)
            .track_focus(&self.focus)
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .p(px(SHADOW))
            .child(panel)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    use super::*;
    use crate::{
        core::{settings::Change, shortcut::Then, update::Version},
        ui::{
            outside::Outside as _,
            stand_in::{StandIn, check_controls, keys, press},
        },
    };

    const ALL: [Switch; 9] = [
        Switch::Screenshots,
        Switch::Recording,
        Switch::CopyText,
        Switch::ColorPicker,
        Switch::DrawOnScreen,
        Switch::ScreenRuler,
        Switch::KeepAwake,
        Switch::Timer,
        Switch::SnapWindows,
    ];

    fn open<'a>(
        on: &[Switch],
        cx: &'a mut TestAppContext,
    ) -> (Rc<StandIn>, gpui::Entity<Panel>, &'a mut VisualTestContext) {
        cx.update(crate::ui::keys::bind);
        let outside = StandIn::new();
        for tool in Switch::TOOLS {
            let change = Change::Switch(tool, on.contains(&tool));
            outside.settings_file().save(&change).unwrap();
        }
        let size = size_of(&outside.settings_file().load().settings, 0, false);
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(move |window, cx| Panel::new(shared, 0, window, cx));
        cx.simulate_resize(gpui::size(
            px(size.0 + 2.0 * SHADOW),
            px(size.1 + 2.0 * SHADOW),
        ));
        cx.run_until_parked();
        (outside, view, cx)
    }

    fn click(cx: &mut VisualTestContext, name: &'static str) {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
        cx.simulate_click(at.center(), Modifiers::none());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn everything_has_exactly_its_room(cx: &mut TestAppContext) {
        for on in [&ALL[..], &ALL[..1], &ALL[6..], &[]] {
            let (outside, _, cx) = open(on, cx);
            let size = size_of(&outside.settings_file().load().settings, 0, false);
            let last = cx.debug_bounds("Settings").unwrap();
            let bottom = px(size.1 + SHADOW - PAD - 1.0);
            assert!((last.bottom() - bottom).abs() < px(0.6), "{on:?}: {last:?}");
            let above = match on.len() {
                9 => cx.debug_bounds("Places"),
                1 => cx.debug_bounds("Capture"),
                _ => None,
            };
            if let Some(above) = above {
                assert!(above.bottom() < last.top(), "{on:?}");
            }
        }
    }

    #[gpui::test]
    fn the_cards_start_a_tool(cx: &mut TestAppContext) {
        let (outside, _, cx) = open(&ALL, cx);
        click(cx, "Record");
        let record = FromWindow::Do(Request::Capture(Then::Record));
        assert_eq!(*outside.sent.borrow(), [record]);
    }

    #[gpui::test]
    fn what_runs_can_be_stopped(cx: &mut TestAppContext) {
        let (outside, view, cx) = open(&ALL, cx);
        // Six cards, two and three times, the places, and three at the bottom.
        check_controls(cx, 15);
        click(cx, "10 min");
        let start = timer::Wish::Start(Span::FEW[1]);
        assert_eq!(
            outside.sent.take(),
            [FromWindow::Now(Request::Timer(start))]
        );
        let now = view.read_with(cx, |this, _| this.now());
        let running = Running {
            awake: None,
            timer: timer::Timer::new(Span::FEW[1], now),
        };
        let news = News::Message(ToWindow::Running(running));
        view.update(cx, |this, cx| this.hear(news, cx));
        cx.run_until_parked();
        click(cx, "Stop the timer");
        let stop = Request::Timer(timer::Wish::Stop);
        assert_eq!(outside.sent.take(), [FromWindow::Now(stop)]);
    }

    #[gpui::test]
    fn the_keyboard_is_enough(cx: &mut TestAppContext) {
        let (outside, _, cx) = open(&[], cx);
        keys(cx, "tab tab");
        press(cx, "enter");
        assert_eq!(*outside.sent.borrow(), [FromWindow::Now(Request::Home)]);
    }

    #[gpui::test]
    fn a_newer_version_is_on_top(cx: &mut TestAppContext) {
        let (outside, view, cx) = open(&[], cx);
        let stage = Stage::Found(Version::parse("9.0.0").unwrap(), true);
        let news = News::Message(ToWindow::Update(stage));
        view.update(cx, |this, cx| this.hear(news, cx));
        cx.run_until_parked();
        click(cx, "Update to boomrust 9.0.0");
        let update = FromWindow::Update(update::Wish::Update);
        assert_eq!(*outside.sent.borrow(), [update]);
    }
}
