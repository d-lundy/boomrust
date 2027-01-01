//! Home: what one can start, what happened last, and what runs right now.

use std::time::{Duration, SystemTime};

use gpui::{
    AnyElement, App, Context, Div, FontWeight, ObjectFit, Role, SharedString, Window, div,
    prelude::*, px, relative,
};

use super::{Area, MainWindow, captures::preview, starts::of_home};
use crate::{
    core::{
        awake::{self, Length},
        history::{Entry, Source, ago},
        message::FromWindow,
        monitor::percent,
        recording::time_text,
        request::Request,
        settings::{Change, Switch},
        shortcut::Then,
        timer::{self, Span},
        vault::Key,
    },
    ui::{
        controls::{
            CARD_CORNER, Choice, Colors, Look, SMALL, Urgency, button, choices, heading, message,
            pressable, words,
        },
        history, icons,
    },
};

/// Between two cards.
const GAP: f32 = 12.0;
/// Of a picture of a capture.
const PICTURE: f32 = 80.0;
const CAPTURES: usize = 4;
const COPIES: usize = 5;
/// The cards at the bottom go below each other if they can't be this wide.
const LEAST: f32 = 200.0;

fn card(colors: Colors) -> Div {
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
fn top(name: &'static str, end: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .child(heading(name))
        .child(end)
}

/// A card that has nothing yet.
fn empty(text: &'static str, colors: Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .min_h(px(120.0))
        .text_center()
        .child(words(text, text).max_w(px(280.0)).text_color(colors.quiet))
}

impl MainWindow {
    fn now(&self, cx: &Context<Self>) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(self.hub.read(cx).outside.now())
    }

    pub(super) fn home(
        &mut self,
        colors: Colors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let hub = self.hub.read(cx);
        let (settings, running) = (hub.settings.clone(), hub.running);
        let looks = settings.is_on(Switch::SystemMonitor);
        let runs = running.awake.is_some() || running.timer.is_some();
        self.follow_clock(looks || runs, looks, cx);

        let cards = of_home().into_iter().filter(|one| one.is_on(&settings));
        let cards: Vec<_> = cards
            .map(|one| self.start_card(one, false, colors, cx))
            .collect();
        let mut sections = vec![div().flex().gap(px(8.0)).children(cards)];
        let copies = self.last_copies(colors, cx);
        let captures = self.last_captures(copies.is_none(), colors, window, cx);
        sections.push(
            div()
                .flex()
                .gap(px(GAP))
                .children(captures)
                .children(copies),
        );
        let running = [
            settings.keep_awake.then(|| self.awake(colors, cx)),
            settings.timer.then(|| self.timer(colors, cx)),
            looks.then(|| self.load(colors, cx)),
        ];
        let running = running.into_iter().flatten();
        sections.push(div().flex().flex_wrap().gap(px(GAP)).children(running));
        let is_off = |tool: &&Switch| !settings.is_on(**tool);
        if Switch::TOOLS.iter().any(|tool| is_off(&tool)) {
            sections.push(Self::more(colors, cx));
        }
        let sections = sections.into_iter();
        sections.map(|one| one.pb(px(GAP))).collect()
    }

    fn more(colors: Colors, cx: &mut Context<Self>) -> Div {
        let more = button("more", "Choose What boomrust Does…", colors)
            .px(px(12.0))
            .on_click(cx.listener(|this, _, _, cx| {
                this.hub.read(cx).outside.send(FromWindow::Tools);
            }));
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(16.0))
            .child(
                words("hint", "boomrust can do more than what is here now.")
                    .text_color(colors.quiet),
            )
            .child(more)
    }

    fn all(
        name: &'static str,
        colors: Colors,
        show: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        pressable(name, name, Look::Bare, colors)
            .role(Role::Button)
            .px(px(8.0))
            .text_color(colors.quiet)
            .child("Show all")
            .on_click(cx.listener(move |this, _, window, cx| show(this, window, cx)))
            .into_any_element()
    }

    /// `None` if nothing can make one. If it `is_alone`, all are in one row.
    fn last_captures(
        &self,
        is_alone: bool,
        colors: Colors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let hub = self.hub.read(cx);
        if !Area::Captures.is_shown(&hub.settings) {
            return None;
        }
        let is_known = hub.shelf.is_known();
        let mut items = hub.items();
        items.truncate(CAPTURES);
        self.hub
            .update(cx, |hub, cx| hub.want(items.clone(), window, cx));
        let end = match items.is_empty() {
            true => div().into_any_element(),
            false => Self::all(
                "Show all captures",
                colors,
                |this, _, cx| this.go_to(Area::Captures, cx),
                cx,
            ),
        };
        let card = card(colors).child(top("Last captures", end));
        if items.is_empty() {
            let text = "What you capture and save appears here.";
            let (then, label) = match self.hub.read(cx).settings.screenshots {
                true => (Then::Choose, "Capture Something"),
                false => (Then::Record, "Record Something"),
            };
            let start = button("first-capture", label, colors)
                .px(px(12.0))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open(&Request::Capture(then), window, cx);
                }));
            let empty = empty(text, colors).child(start);
            return Some(card.when(is_known, |card| card.child(empty)));
        }
        let columns = if is_alone { CAPTURES } else { 2 };
        let hub = self.hub.read(cx);
        let now = hub.outside.now();
        let tiles = items.iter().enumerate().map(|(at, item)| {
            let name = hub.name(item);
            let ago = ago(now.saturating_sub(item.time));
            let item = item.clone();
            let id = SharedString::from(format!("last capture {at}"));
            pressable(id.clone(), id, Look::Bare, colors)
                .role(Role::Button)
                .aria_label(format!("{name}, {ago}"))
                .flex_1()
                .min_w_0()
                .h_auto()
                .flex_col()
                .items_start()
                .p(px(4.0))
                .child(preview(hub, &item, ObjectFit::Cover, colors).h(px(PICTURE)))
                .child(div().w_full().pt(px(4.0)).truncate().child(name))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.show_capture(item.clone(), cx);
                    this.focus_captures(window, cx);
                }))
                .into_any_element()
        });
        let mut tiles: Vec<_> = tiles.collect();
        let missing = tiles.len().next_multiple_of(columns) - tiles.len();
        tiles.extend((0..missing).map(|_| div().flex_1().p(px(4.0)).into_any_element()));
        let mut rows = Vec::new();
        while !tiles.is_empty() {
            let row = tiles.drain(..columns);
            rows.push(div().flex().gap(px(4.0)).children(row));
        }
        Some(card.children(rows))
    }

    /// `None` if this computer can't do it.
    fn last_copies(&self, colors: Colors, cx: &mut Context<Self>) -> Option<Div> {
        let hub = self.hub.read(cx);
        let card = card(colors);
        if !hub.settings.clipboard_history {
            if hub.outside.tool_problem(Switch::ClipboardHistory).is_some() {
                return None;
            }
            let text = "boomrust can remember what you copy, so that you find it again. \
                        Nothing leaves this computer. What a password manager marks as secret is \
                        left out.";
            let on = button("history-on", "Remember What I Copy", colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.save(&Change::Switch(Switch::ClipboardHistory, true), cx);
                }));
            return Some(
                card.child(top("Clipboard", div()))
                    .child(empty(text, colors).child(on)),
            );
        }
        let now = hub.outside.now();
        let copied = hub.copied.as_ref().filter(|(_, all)| !all.is_empty());
        let copied = copied.map(|(key, all)| {
            let some: Vec<Entry> = all.iter().take(COPIES).cloned().collect();
            (key.clone(), some)
        });
        let end = Self::all(
            "Show all copies",
            colors,
            |this, window, cx| this.open(&Request::History, window, cx),
            cx,
        );
        let card = card.child(top("Clipboard", end));
        let Some((key, all)) = copied else {
            return Some(card.child(empty("What you copy appears here.", colors)));
        };
        let rows = all.into_iter().enumerate();
        let rows = rows.map(|(at, entry)| self.copy(at, entry, key.clone(), now, colors, cx));
        let rows: Vec<_> = rows.collect();
        Some(card.child(div().flex().flex_col().gap(px(2.0)).children(rows)))
    }

    /// One thing that was copied. A click copies it again.
    fn copy(
        &self,
        at: usize,
        entry: Entry,
        key: Key,
        now: u64,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let title = history::title(&entry);
        let note = match entry.is_pinned {
            true => "Pinned".into(),
            false => ago(now.saturating_sub(entry.time)),
        };
        let done = self.copied.as_ref().filter(|(id, _)| *id == entry.id);
        let small = match done.map(|(_, done)| done) {
            None => div()
                .text_color(colors.quiet)
                .child(note.clone())
                .id("note"),
            Some(Ok(())) => {
                message("copied", "Copied", Urgency::WhenQuiet).text_color(colors.focus)
            }
            Some(Err(reason)) => {
                message("copied", reason.clone(), Urgency::AtOnce).text_color(colors.error)
            }
        };
        let id = SharedString::from(format!("last copy {at}"));
        pressable(id.clone(), id, Look::Bare, colors)
            .role(Role::Button)
            .aria_label(format!("Copy again: {title}"))
            .aria_description(note)
            .w_full()
            .h(px(44.0))
            .px(px(6.0))
            .gap(px(8.0))
            .justify_start()
            .child(icons::icon(history::sign(&entry), colors.quiet))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(title))
                    .child(small.text_size(px(SMALL)).truncate()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                let outside = &this.hub.read(cx).outside;
                let done = history::copy(outside, Source::Copied, &key, &entry, false);
                this.copied = Some((entry.id, done));
                cx.notify();
            }))
            .into_any_element()
    }

    /// Keep Awake: what it does now, and for how long it should.
    pub(super) fn awake(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let hub = self.hub.read(cx);
        let running = hub.running.awake;
        let local = hub.outside.local_time();
        let state = running.map(|awake| awake.state(self.now(cx), local));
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
        Self::running(
            "Keep awake",
            state,
            choices("Keep awake for", all, colors),
            colors,
        )
    }

    pub(super) fn timer(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let running = self.hub.read(cx).running.timer;
        let state = running.map(|timer| format!("{} left", time_text(timer.left(self.now(cx)))));
        let mut spans = Span::FEW.to_vec();
        if let Some(timer) = running
            && !spans.contains(&timer.span)
        {
            spans.push(timer.span);
        }
        let spans = spans.into_iter().map(|span| {
            let is_on = running.is_some_and(|timer| timer.span == span);
            let wish = Request::Timer(timer::Wish::Start(span));
            Choice::new(
                span.short(),
                format!("Timer: {span}"),
                is_on,
                self.asks(wish),
            )
        });
        let off = self.asks(Request::Timer(timer::Wish::Stop));
        let off = Choice::new("Off", "Timer: off", running.is_none(), off);
        let all = std::iter::once(off).chain(spans).collect();
        Self::running("Timer", state, choices("Timer for", all, colors), colors)
    }

    /// The menu bar process does it, and says what runs then.
    fn asks(&self, request: Request) -> impl Fn(&(), &mut Window, &mut App) + 'static {
        let hub = self.hub.clone();
        move |(), _, cx| {
            let outside = &hub.read(cx).outside;
            outside.send(FromWindow::Now(request.clone()));
        }
    }

    fn running(
        name: &'static str,
        state: Option<String>,
        choices: impl IntoElement,
        colors: Colors,
    ) -> Div {
        let color = if state.is_some() {
            colors.focus
        } else {
            colors.quiet
        };
        let state = state.unwrap_or_else(|| "Off".into());
        let state = words(format!("{name} now"), state)
            .truncate()
            .text_color(color);
        card(colors)
            .min_w(px(LEAST))
            .child(top(name, state))
            .child(div().flex().child(choices))
    }

    /// How busy the computer is. More is in its area.
    fn load(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let shares = self
            .load
            .as_ref()
            .map(|load| [load.processor, load.memory.share()]);
        let bar = |name: &'static str, at: usize| {
            let share = shares.map(|shares| shares[at]);
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().w(px(64.0)).text_color(colors.quiet).child(name))
                .child(
                    div()
                        .flex_1()
                        .h(px(6.0))
                        .rounded_full()
                        .bg(colors.control)
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(colors.accent)
                                .w(relative(share.unwrap_or(0.0).clamp(0.0, 1.0))),
                        ),
                )
                .child(
                    div()
                        .w(px(36.0))
                        .text_right()
                        .font_weight(FontWeight::MEDIUM)
                        .child(share.map_or("–".into(), percent)),
                )
        };
        let says = match shares {
            Some([processor, memory]) => {
                format!(
                    "Processor {}, memory {}",
                    percent(processor),
                    percent(memory)
                )
            }
            None => "Not known yet".into(),
        };
        div().flex().flex_1().min_w(px(LEAST)).child(
            pressable("load", "Load", Look::Card, colors)
                .role(Role::Button)
                .aria_description(says)
                .w_full()
                .h_auto()
                .flex_col()
                .items_stretch()
                .gap(px(8.0))
                .p(px(12.0))
                .child(bar("Processor", 0))
                .child(bar("Memory", 1))
                .on_click(cx.listener(|this, _, _, cx| this.go_to(Area::System, cx))),
        )
    }
}
