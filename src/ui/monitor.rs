//! The window that says how busy the computer is, and with what.

use std::{collections::VecDeque, thread::available_parallelism, time::Duration};

use gpui::{
    AnyElement, Bounds, Context, Div, FocusHandle, FontWeight, Role, Window, canvas, div, fill,
    point, prelude::*, px, relative, size,
};

use super::{
    controls::{
        BAR, BODY, CARD_CORNER, Choice, Colors, SMALL, TITLE, alert, choices, keep_focus, root,
        title_bar, window_buttons, window_buttons_width, words,
    },
    frame,
    keys::{CloseWindow, MONITOR},
    outside::Shared,
};
use crate::core::monitor::{By, Counters, Load, Part, Program, percent, size as size_text};

pub const WIDTH: f32 = 640.0;
pub const HEIGHT: f32 = 496.0;
/// One look only says what was. So the first two are close together, to show something soon.
const SOON: Duration = Duration::from_millis(500);
const BETWEEN: Duration = Duration::from_secs(2);
/// How many looks the small charts show: two minutes.
const KEPT: usize = 60;
const PROGRAMS: usize = 8;
const ROW: f32 = 32.0;
const NUMBER: f32 = 88.0;
const CHART: f32 = 32.0;

pub struct MonitorWindow {
    home: FocusHandle,
    outside: Shared,
    cores: usize,
    last: Option<Counters>,
    load: Load,
    /// The newest is the last one. It has none before the second look.
    past: VecDeque<Moment>,
    by: By,
    problem: Option<String>,
}

/// What the charts show of one look.
#[derive(Clone, Copy)]
struct Moment {
    processor: f32,
    memory: f32,
    /// In bytes per second, both ways together.
    network: u64,
}

impl MonitorWindow {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = cx.focus_handle();
        window.focus(&home, cx);
        keep_focus(&home, window, cx);
        // It ends with the window.
        cx.spawn(async move |this, cx| {
            let mut wait = SOON;
            while let Ok(look) = this.update(cx, |this, _| this.outside.counters()) {
                let counters = cx.background_executor().spawn(async move { look() }).await;
                if this.update(cx, |this, cx| this.take(counters, cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(wait).await;
                wait = BETWEEN;
            }
        })
        .detach();
        Self {
            home,
            outside,
            cores: available_parallelism().map_or(1, usize::from),
            last: None,
            load: Load::default(),
            past: VecDeque::new(),
            by: By::Processor,
            problem: None,
        }
    }

    fn take(&mut self, counters: Result<Counters, String>, cx: &mut Context<Self>) {
        cx.notify();
        let new = match counters {
            Ok(new) => new,
            Err(reason) => {
                self.problem = Some(reason);
                return;
            }
        };
        self.problem = None;
        self.load = Load::between(self.last.as_ref().unwrap_or(&new), &new, self.cores);
        if self.last.replace(new).is_some() {
            if self.past.len() == KEPT {
                self.past.pop_front();
            }
            self.past.push_back(Moment {
                processor: self.load.processor,
                memory: self.load.memory.share(),
                network: self.load.received.saturating_add(self.load.sent),
            });
        }
    }

    /// Two looks were made, so there is something to say about what happens now.
    fn is_ready(&self) -> bool {
        !self.past.is_empty()
    }

    fn tiles(&self, colors: Colors) -> Div {
        let Load {
            memory,
            disk,
            received,
            sent,
            ..
        } = self.load;
        let soon = |text: String| if self.is_ready() { text } else { "–".into() };
        let most = self.past.iter().map(|one| one.network).max();
        // Below this, even a full chart would only show noise.
        let most = most.unwrap_or(0).max(100_000) as f32;
        let chart = |height: fn(&Moment, f32) -> f32| -> Vec<f32> {
            self.past.iter().map(|one| height(one, most)).collect()
        };
        let of = |part: Part, step| {
            let [used, all] = [part.used, part.all].map(|bytes| size_text(bytes, step));
            format!("{used} of {all}")
        };
        let cores = match self.cores {
            1 => "1 core".into(),
            cores => format!("{cores} cores"),
        };
        div()
            .flex()
            .flex_none()
            .gap(px(8.0))
            .px(px(16.0))
            .child(tile(
                "Processor",
                soon(percent(self.load.processor)),
                cores,
                bars(chart(|one, _| one.processor), colors),
                colors,
            ))
            .child(tile(
                "Memory",
                percent(memory.share()),
                of(memory, 1024),
                bars(chart(|one, _| one.memory), colors),
                colors,
            ))
            .child(tile(
                "Disk",
                percent(disk.share()),
                of(disk, 1000),
                level(disk.share(), colors),
                colors,
            ))
            .child(tile(
                "Network",
                soon(format!("↓ {}/s", size_text(received, 1000))),
                soon(format!("↑ {}/s", size_text(sent, 1000))),
                bars(chart(|one, most| one.network as f32 / most), colors),
                colors,
            ))
    }

    fn programs(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let choice = |label: &'static str, name: &'static str, by: By| {
            let set = cx.listener(move |this: &mut Self, _: &(), _, cx| {
                this.by = by;
                cx.notify();
            });
            Choice::new(label, name, self.by == by, set)
        };
        let all = vec![
            choice("Processor", "Most processor first", By::Processor),
            choice("Memory", "Most memory first", By::Memory),
        ];
        let top = if self.is_ready() {
            self.load.top(self.by, PROGRAMS)
        } else {
            Vec::new()
        };
        let count = top.len();
        let rows = top
            .into_iter()
            .enumerate()
            .map(|(position, program)| self.row(position, count, program, colors));
        let title = words("title", "Programs").font_weight(FontWeight::SEMIBOLD);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px(px(16.0))
            .pt(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .pb(px(4.0))
                    .child(title)
                    .child(choices("Order", all, colors)),
            )
            .child(
                div()
                    .id("programs")
                    .role(Role::List)
                    .aria_label("Programs that use most")
                    .flex()
                    .flex_col()
                    .children(rows),
            )
    }

    fn row(&self, position: usize, count: usize, program: &Program, colors: Colors) -> AnyElement {
        let processor = percent(program.processor);
        let memory = size_text(program.memory, 1024);
        let number = |text: String, is_first: bool| {
            div()
                .flex()
                .flex_none()
                .justify_end()
                .w(px(NUMBER))
                .when(!is_first, |number| number.text_color(colors.quiet))
                .child(text)
        };
        let name = format!("{}: processor {processor}, memory {memory}", program.name);
        div()
            .id(("program", position))
            .debug_selector(move || format!("program {position}"))
            .role(Role::ListItem)
            .aria_label(name)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(count)
            .flex()
            .flex_none()
            .items_center()
            .h(px(ROW))
            .when(position > 0, |row| row.border_t_1())
            .border_color(colors.line)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(program.name.clone()),
            )
            .child(number(processor, self.by == By::Processor))
            .child(number(memory, self.by == By::Memory))
            .into_any_element()
    }
}

fn tile(
    name: &'static str,
    value: String,
    note: String,
    picture: impl IntoElement,
    colors: Colors,
) -> impl IntoElement {
    let quiet = |text: String| {
        div()
            .text_size(px(SMALL))
            .text_color(colors.quiet)
            .truncate()
            .child(text)
    };
    // A screen reader would say an arrow as an arrow.
    let spoken = format!("{name}: {value}, {note}")
        .replace('↓', "received")
        .replace('↑', "sent")
        .replace('–', "not known yet");
    div()
        .id(name)
        .debug_selector(move || name.into())
        .role(Role::Label)
        .aria_label(spoken)
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .p(px(12.0))
        .rounded(px(CARD_CORNER))
        .bg(colors.raised)
        .border_1()
        .border_color(colors.line)
        .child(quiet(name.into()))
        .child(
            div()
                .text_size(px(TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .truncate()
                .child(value),
        )
        .child(quiet(note))
        .child(div().h(px(CHART)).mt(px(8.0)).child(picture))
}

/// One bar for each look, the newest on the right. `heights` are from 0 to 1.
fn bars(heights: Vec<f32>, colors: Colors) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |area, (), window, _| {
            let step = area.size.width / KEPT as f32;
            // The ground, so an idle chart is not an empty hole.
            let ground = Bounds::new(
                point(area.left(), area.bottom() - px(1.0)),
                size(area.size.width, px(1.0)),
            );
            window.paint_quad(fill(ground, colors.line));
            for (back, height) in heights.iter().rev().enumerate() {
                let height = (area.size.height * height.clamp(0.0, 1.0)).max(px(1.0));
                let left = area.right() - step * (back + 1) as f32;
                let bar = Bounds::new(
                    point(left, area.bottom() - height),
                    size((step - px(0.5)).max(px(1.0)), height),
                );
                window.paint_quad(fill(bar, colors.accent));
            }
        },
    )
    .size_full()
}

/// How full something is that hardly changes.
fn level(share: f32, colors: Colors) -> impl IntoElement {
    div().flex().items_end().size_full().child(
        div()
            .w_full()
            .h(px(8.0))
            .rounded(px(4.0))
            .bg(colors.control)
            .child(
                div()
                    .h_full()
                    .w(relative(share))
                    .rounded(px(4.0))
                    .bg(colors.accent),
            ),
    )
}

impl Render for MonitorWindow {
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
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("System Monitor"),
            );
        let problem = self.problem.clone().map(|problem| {
            div()
                .flex_none()
                .px(px(16.0))
                .pb(px(12.0))
                .child(alert(problem, colors))
        });
        let page = root(colors)
            .key_context(MONITOR)
            .track_focus(&self.home)
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
            .child(
                frame::round(div(), window, true, true)
                    .size_full()
                    .flex()
                    .flex_col()
                    .text_size(px(BODY))
                    .bg(colors.list)
                    .child(bar)
                    .child(self.tiles(colors))
                    .child(self.programs(colors, cx))
                    .children(problem),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window)
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, rc::Rc, sync::OnceLock, time::Instant};

    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

    use super::*;
    use crate::{
        core::monitor::Process,
        ui::{
            keys::bind,
            stand_in::{StandIn, check_controls, keys},
        },
    };

    thread_local! {
        static LOOKS: Cell<u64> = const { Cell::new(0) };
    }

    /// Each look is a second after the last one, and half of the computer was busy.
    fn made_up() -> Result<Counters, String> {
        static START: OnceLock<Instant> = OnceLock::new();
        let look = LOOKS.replace(LOOKS.get() + 1);
        let cores = available_parallelism().map_or(1, usize::from) as u64;
        let one = |number: u32, name: &str, busy, memory| Process {
            number,
            name: name.into(),
            busy: Duration::from_millis(look * busy * cores),
            memory,
        };
        let mut processes = vec![
            one(1, "Browser", 100, 3 << 30),
            one(2, "Compiler", 300, 1 << 30),
        ];
        let long = "a very long name ".repeat(20);
        processes.extend((3..30).map(|number| one(number, &format!("{long}{number}"), 1, 1 << 20)));
        Ok(Counters {
            time: *START.get_or_init(Instant::now) + Duration::from_secs(look),
            busy: look * 50,
            all: look * 100,
            memory: Part {
                used: 8 << 30,
                all: 16 << 30,
            },
            disk: Part {
                used: 250_000_000_000,
                all: 1_000_000_000_000,
            },
            received: look * 2_500_000,
            sent: look * 40_000,
            processes,
        })
    }

    type Opened<'a> = (
        Entity<MonitorWindow>,
        Rc<StandIn>,
        &'a mut VisualTestContext,
    );

    fn open(cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(bind);
        LOOKS.set(0);
        let outside = StandIn::new();
        *outside.counters.borrow_mut() = made_up;
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| MonitorWindow::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        cx.run_until_parked();
        (view, outside, cx)
    }

    fn wait(cx: &mut VisualTestContext, time: Duration) {
        cx.executor().advance_clock(time);
        cx.run_until_parked();
    }

    fn first(view: &Entity<MonitorWindow>, cx: &mut VisualTestContext) -> String {
        view.update(cx, |view, _| view.load.top(view.by, 1)[0].name.clone())
    }

    #[gpui::test]
    fn it_says_what_happened_between_two_looks(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        // What is used can be said at once, but not what happens.
        view.update(cx, |view, _| {
            assert!(!view.is_ready());
            assert_eq!(view.load.memory.share(), 0.5);
        });
        assert!(cx.debug_bounds("program 0").is_none());
        wait(cx, SOON);
        view.update(cx, |view, _| {
            assert!(view.is_ready());
            assert_eq!(view.load.processor, 0.5);
            assert_eq!((view.load.received, view.load.sent), (2_500_000, 40_000));
        });
        assert_eq!(first(&view, cx), "Compiler");
        let last = cx.debug_bounds("program 7").unwrap();
        assert!(last.bottom() < px(HEIGHT) && last.right() < px(WIDTH));
        assert!(cx.debug_bounds("program 8").is_none());
        let memory = cx.debug_bounds("Most memory first").unwrap();
        cx.simulate_click(memory.center(), Modifiers::default());
        cx.run_until_parked();
        assert_eq!(first(&view, cx), "Browser");
        check_controls(cx, 0);
    }

    #[gpui::test]
    fn it_looks_only_while_it_is_open(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        wait(cx, SOON);
        assert_eq!(LOOKS.get(), 2);
        for _ in 0..KEPT + 5 {
            wait(cx, BETWEEN);
        }
        assert_eq!(LOOKS.get(), KEPT as u64 + 7);
        view.update(cx, |view, _| assert_eq!(view.past.len(), KEPT));

        // A problem is said, and goes away again.
        *outside.counters.borrow_mut() = || Err("Nobody knows.".into());
        wait(cx, BETWEEN);
        view.update(cx, |view, _| {
            assert_eq!(view.problem.as_deref(), Some("Nobody knows."));
        });
        *outside.counters.borrow_mut() = made_up;
        wait(cx, BETWEEN);
        view.update(cx, |view, _| assert_eq!(view.problem, None));

        drop(view);
        let before = LOOKS.get();
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
        for _ in 0..5 {
            wait(cx, BETWEEN);
        }
        assert!(LOOKS.get() <= before + 1);
    }
}
