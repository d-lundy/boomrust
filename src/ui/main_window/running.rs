//! Keep Awake and the timer: what runs now, and how long it should. On Home they are two cards, and in their own
//! area two rows, where any other time can be typed.

use std::time::Duration;

use gpui::{App, Context, Div, Entity, Role, Stateful, Window, div, prelude::*, px};

use super::MainWindow;
use crate::{
    core::{
        awake::{self, Clock, Length},
        files::LocalTime,
        message::FromWindow,
        recording::time_text,
        request::Request,
        settings::{Change, Switch},
        timer::{self, Span},
    },
    ui::{
        controls::{
            CARD_CORNER, Choice, Colors, Look, SMALL, STATUS_ICON, Urgency, button, choices,
            heading, main_button, message, pressable, words,
        },
        icons,
        keys::{CopyMarked, GoBack, OTHER_TIME},
        search_field::{Changed, SearchField},
    },
};

/// Between two cards.
pub const GAP: f32 = 12.0;
/// Cards go below each other if they can't be this wide.
pub const LEAST: f32 = 200.0;
/// What one types into.
const FIELD: f32 = 232.0;

/// A group of things on a page.
pub fn card(colors: Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .p(px(12.0))
        .gap(px(8.0))
        .rounded(px(CARD_CORNER))
        .border_1()
        .border_color(colors.line)
        .bg(colors.raised)
}

/// The name of a card, and what is at its end.
pub fn top(name: &'static str, end: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(heading(name))
        .child(end)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Runs {
    Awake,
    Timer,
}

/// A time that is being typed.
pub struct Other {
    of: Runs,
    field: Entity<SearchField>,
    is_wrong: bool,
}

impl Runs {
    fn name(self) -> &'static str {
        match self {
            Self::Awake => "Keep awake",
            Self::Timer => "Timer",
        }
    }

    /// What the field says as long as it is empty.
    fn example(self) -> &'static str {
        match self {
            Self::Awake => "18:30, or 3 hours",
            Self::Timer => "45 min, or 1h30m",
        }
    }

    fn sign(self) -> &'static str {
        match self {
            Self::Awake => icons::COFFEE,
            Self::Timer => icons::TIMER,
        }
    }

    /// What it is good for, as long as it is off.
    fn note(self) -> &'static str {
        match self {
            Self::Awake => "Off. The computer goes to sleep as usual.",
            Self::Timer => "Off. It tells you when the time is up.",
        }
    }

    fn tool(self) -> Switch {
        match self {
            Self::Awake => Switch::KeepAwake,
            Self::Timer => Switch::Timer,
        }
    }
}

impl MainWindow {
    /// What it does now. `None` if it is off.
    fn state(&self, of: Runs, cx: &Context<Self>) -> Option<String> {
        let hub = self.hub.read(cx);
        match of {
            Runs::Awake => {
                let awake = hub.running.awake?;
                Some(awake.state(self.now(cx), hub.outside.local_time()))
            }
            Runs::Timer => {
                let timer = hub.running.timer?;
                Some(format!("{} left", time_text(timer.left(self.now(cx)))))
            }
        }
    }

    fn lengths(&self, of: Runs, colors: Colors, cx: &Context<Self>) -> Stateful<Div> {
        match of {
            Runs::Awake => self.awake_lengths(colors, cx),
            Runs::Timer => self.timer_lengths(colors, cx),
        }
    }

    fn awake_lengths(&self, colors: Colors, cx: &Context<Self>) -> Stateful<Div> {
        let hub = self.hub.read(cx);
        let running = hub.running.awake;
        // What runs until a time of day shows that time, also if Settings has another one by now.
        let clock = match running.map(|awake| awake.length) {
            Some(Length::Until(clock)) => clock,
            _ => hub.settings.awake_until,
        };
        let mut lengths = vec![
            (Length::Hour, "1 hour".to_owned()),
            (Length::Until(clock), clock.to_string()),
            (Length::UntilStopped, "Always".into()),
        ];
        if running.is_some_and(|awake| awake.length == Length::TwoHours) {
            lengths.insert(1, (Length::TwoHours, "2 hours".into()));
        }
        let lengths = lengths.into_iter().map(|(length, label)| {
            let name = match length {
                Length::Until(_) => format!("Until {label}"),
                Length::UntilStopped => "Until I stop it".into(),
                _ => format!("For {label}"),
            };
            let is_on = running.is_some_and(|awake| awake.length == length);
            let wish = Request::Awake(awake::Wish::Start(length));
            Choice::new(label, name, is_on, self.asks(wish))
        });
        let off = self.asks(Request::Awake(awake::Wish::Stop));
        let off = Choice::new("Off", "Keep awake: off", running.is_none(), off);
        let all = std::iter::once(off).chain(lengths).collect();
        choices("Keep awake for", all, colors)
    }

    fn timer_lengths(&self, colors: Colors, cx: &Context<Self>) -> Stateful<Div> {
        let running = self.hub.read(cx).running.timer;
        let mut spans = Span::FEW.to_vec();
        if let Some(timer) = running
            && !spans.contains(&timer.span)
        {
            spans.push(timer.span);
        }
        let spans = spans.into_iter().map(|span| {
            let is_on = running.is_some_and(|timer| timer.span == span);
            let wish = Request::Timer(timer::Wish::Start(span));
            let name = format!("Timer: {span}");
            Choice::new(span.short(), name, is_on, self.asks(wish))
        });
        let off = self.asks(Request::Timer(timer::Wish::Stop));
        let off = Choice::new("Off", "Timer: off", running.is_none(), off);
        let all = std::iter::once(off).chain(spans).collect();
        choices("Timer for", all, colors)
    }

    /// The menu bar process does it, and says what runs then.
    fn asks(&self, request: Request) -> impl Fn(&(), &mut Window, &mut App) + 'static {
        let hub = self.hub.clone();
        move |(), _, cx| {
            let outside = &hub.read(cx).outside;
            outside.send(FromWindow::Now(request.clone()));
        }
    }

    /// On Home.
    pub(super) fn runs_card(&self, of: Runs, colors: Colors, cx: &Context<Self>) -> Div {
        let state = self.state(of, cx);
        let color = if state.is_some() {
            colors.focus
        } else {
            colors.quiet
        };
        let state = words(
            format!("{} now", of.name()),
            state.unwrap_or_else(|| "Off".into()),
        )
        .truncate()
        .text_color(color);
        card(colors)
            .min_w(px(LEAST))
            .child(top(of.name(), state))
            .child(div().flex().child(self.lengths(of, colors, cx)))
    }

    /// In the area. `None` if both tools are off.
    pub(super) fn runs_rows(&self, colors: Colors, cx: &mut Context<Self>) -> Option<Div> {
        let settings = &self.hub.read(cx).settings;
        let all: Vec<_> = [Runs::Awake, Runs::Timer]
            .into_iter()
            .filter(|one| settings.is_on(one.tool()))
            .collect();
        let rows: Vec<_> = all
            .into_iter()
            .enumerate()
            .map(|(at, of)| {
                let row = self.runs_row(of, colors, cx);
                row.when(at > 0, |row| row.border_t_1().border_color(colors.line))
            })
            .collect();
        let card = div()
            .flex()
            .flex_col()
            .flex_none()
            .px(px(12.0))
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(colors.line)
            .bg(colors.raised);
        (!rows.is_empty()).then(|| card.children(rows))
    }

    fn runs_row(&self, of: Runs, colors: Colors, cx: &mut Context<Self>) -> Div {
        let state = self.state(of, cx);
        let other = self.other.as_ref().filter(|other| other.of == of);
        let (text, color) = match &state {
            _ if other.is_some_and(|other| other.is_wrong) => {
                let text = format!("Type a time such as {}.", of.example());
                (text, colors.error)
            }
            Some(state) => (state.clone(), colors.focus),
            None => (of.note().into(), colors.quiet),
        };
        let note = format!("{} now", of.name());
        let note = match other.is_some_and(|other| other.is_wrong) {
            true => message(note, text, Urgency::AtOnce),
            false => words(note, text).truncate(),
        };
        let sign = if state.is_some() {
            colors.focus
        } else {
            colors.quiet
        };
        let row = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .py(px(8.0))
            .child(icons::icon(of.sign(), sign).size(px(STATUS_ICON)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(heading(of.name()))
                    .child(note.text_size(px(SMALL)).text_color(color)),
            );
        let Some(other) = other else {
            let name = match of {
                Runs::Awake => "Other time to keep awake",
                Runs::Timer => "Other time for the timer",
            };
            let more = pressable(name, name, Look::Plain, colors)
                .role(Role::Button)
                .px(px(12.0))
                .child("Other…")
                .on_click(cx.listener(move |this, _, window, cx| this.type_time(of, window, cx)));
            return row.child(self.lengths(of, colors, cx)).child(more);
        };
        row.child(
            div()
                .key_context(OTHER_TIME)
                .on_action(cx.listener(|this, _: &CopyMarked, window, cx| {
                    this.start_typed(window, cx);
                }))
                .on_action(cx.listener(|this, _: &GoBack, window, cx| {
                    this.leave_time(window, cx);
                }))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.0))
                .child(div().flex().w(px(FIELD)).child(other.field.clone()))
                .child(
                    button("no-time", "Cancel", colors)
                        .px(px(12.0))
                        .on_click(cx.listener(|this, _, window, cx| this.leave_time(window, cx))),
                )
                .child(
                    main_button("start-time", "Start", colors)
                        .px(px(12.0))
                        .on_click(cx.listener(|this, _, window, cx| this.start_typed(window, cx))),
                ),
        )
    }

    pub(super) fn type_time(&mut self, of: Runs, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| SearchField::for_name(of.example(), "", window, cx));
        cx.subscribe(&field, |this, _, _: &Changed, cx| {
            if let Some(other) = &mut this.other {
                other.is_wrong = false;
            }
            cx.notify();
        })
        .detach();
        self.other = Some(Other {
            of,
            field,
            is_wrong: false,
        });
        cx.notify();
    }

    fn leave_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.other = None;
        self.page.take_focus(window, cx);
        cx.notify();
    }

    fn start_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(other) = &mut self.other else {
            return;
        };
        let text = other.field.read(cx).text().trim().to_owned();
        let request = match other.of {
            Runs::Timer => timer::Wish::from_key(&text)
                .filter(|wish| *wish != timer::Wish::Stop)
                .map(Request::Timer),
            Runs::Awake => {
                let now = self.hub.read(cx).outside.local_time();
                let time: Option<Clock> = text.parse().ok();
                if let Some(clock) = time {
                    // It is offered the next time, too.
                    self.save(&Change::AwakeUntil(clock), cx);
                }
                let clock = time.or_else(|| end_of(&text, now));
                clock.map(|clock| Request::Awake(awake::Wish::Start(Length::Until(clock))))
            }
        };
        match (request, &mut self.other) {
            (Some(request), _) => {
                self.hub.read(cx).outside.send(FromWindow::Now(request));
                self.leave_time(window, cx);
            }
            (None, Some(other)) => other.is_wrong = true,
            (None, None) => {}
        }
        cx.notify();
    }
}

/// Reads how long it should take. A number alone could mean hours or minutes.
fn end_of(text: &str, now: LocalTime) -> Option<Clock> {
    let is_number = text.bytes().all(|byte| byte.is_ascii_digit());
    let span: Span = text.parse().ok().filter(|_| !is_number)?;
    // The clock has no seconds, and it should not be too early.
    Some(Clock::after(now, span.time() + Duration::from_secs(59)))
}
