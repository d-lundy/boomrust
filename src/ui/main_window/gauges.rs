//! How busy the computer is, in four cards with small charts.

use std::collections::VecDeque;

use gpui::{Bounds, Div, FontWeight, canvas, div, fill, point, prelude::*, px, relative, size};

use crate::{
    core::monitor::{Load, Part, percent, size as size_text},
    ui::controls::{CARD_CORNER, Colors, MARK_CORNER, SMALL, TITLE, spoken},
};

/// How many looks the charts show: two minutes.
pub const KEPT: usize = 60;
const CHART: f32 = 32.0;

/// The newest is the last one.
pub type Past = VecDeque<Moment>;

/// What the charts show of one look.
#[derive(Clone, Copy)]
pub struct Moment {
    processor: f32,
    memory: f32,
    /// In bytes per second, both ways together.
    network: u64,
}

pub fn remember(past: &mut Past, load: &Load) {
    if past.len() == KEPT {
        past.pop_front();
    }
    past.push_back(Moment {
        processor: load.processor,
        memory: load.memory.share(),
        network: load.received.saturating_add(load.sent),
    });
}

/// `load` is `None` before the second look, because one alone says nothing. Without `charts` they are lower.
pub fn gauges(load: Option<&Load>, past: &Past, cores: usize, charts: bool, colors: Colors) -> Div {
    let say = |text: &dyn Fn(&Load) -> String| load.map_or_else(|| "–".into(), text);
    let most = past.iter().map(|one| one.network).max();
    // Below this, even a full chart would only show noise.
    let most = most.unwrap_or(0).max(100_000) as f32;
    let chart = |height: fn(&Moment, f32) -> f32| {
        let heights: Vec<f32> = past.iter().map(|one| height(one, most)).collect();
        charts.then(|| bars(heights, colors).into_any_element())
    };
    let of = |part: Part, step| {
        let [used, all] = [part.used, part.all].map(|bytes| size_text(bytes, step));
        format!("{used} of {all}")
    };
    let cores = match cores {
        1 => "1 core".into(),
        cores => format!("{cores} cores"),
    };
    let disk = load.map_or(0.0, |load| load.disk.share());
    div()
        .flex()
        .flex_none()
        .gap(px(8.0))
        .child(gauge(
            "Processor",
            say(&|load| percent(load.processor)),
            cores,
            chart(|one, _| one.processor),
            colors,
        ))
        .child(gauge(
            "Memory",
            say(&|load| percent(load.memory.share())),
            say(&|load| of(load.memory, 1024)),
            chart(|one, _| one.memory),
            colors,
        ))
        .child(gauge(
            "Disk",
            say(&|load| percent(load.disk.share())),
            say(&|load| of(load.disk, 1000)),
            charts.then(|| level(disk, colors).into_any_element()),
            colors,
        ))
        .child(gauge(
            "Network",
            say(&|load| format!("↓ {}/s", size_text(load.received, 1000))),
            say(&|load| format!("↑ {}/s", size_text(load.sent, 1000))),
            chart(|one, most| one.network as f32 / most),
            colors,
        ))
}

fn gauge(
    name: &'static str,
    value: String,
    note: String,
    picture: Option<gpui::AnyElement>,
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
    let text = format!("{name}: {value}, {note}")
        .replace('↓', "received")
        .replace('↑', "sent")
        .replace('–', "not known yet");
    div()
        .id(name)
        .debug_selector(move || format!("gauge {name}"))
        .map(|card| spoken(card, text))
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
        .children(picture.map(|picture| div().h(px(CHART)).mt(px(8.0)).child(picture)))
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
            .rounded(px(MARK_CORNER))
            .bg(colors.control)
            .child(
                div()
                    .h_full()
                    .w(relative(share))
                    .rounded(px(MARK_CORNER))
                    .bg(colors.accent),
            ),
    )
}
