//! A small picture of the capture screen. It shows what the capture settings do.

use gpui::{
    Div, FontWeight, Role, SharedString, Stateful, div, linear_color_stop, linear_gradient,
    prelude::*, px, rgb, rgba,
};

use super::{controls::Colors, icons};
use crate::core::{settings::Settings, shortcut::Then};

const WIDTH: f32 = 460.0;
pub const HEIGHT: f32 = 204.0;

const BUTTONS: [(&str, &str); 7] = [
    ("Copy", icons::DUPLICATE),
    ("Save", icons::SAVE),
    ("Edit", icons::PEN),
    ("Pin", icons::PIN),
    ("Scroll", icons::SCROLL),
    ("Record", icons::RECORD),
    ("Cancel", icons::CLOSE),
];

/// Always looks the same in light and dark, as a screen does.
pub fn scene(settings: &Settings, colors: Colors) -> Stateful<Div> {
    let stage = div()
        .relative()
        .flex_none()
        .w(px(WIDTH))
        .h(px(HEIGHT))
        .child(window(28.0, 44.0, 176.0, 116.0))
        // The capture screen darkens everything but the selection. The colors of the desktop
        // are dark already.
        .child(
            at(28.0, 44.0, 176.0, 116.0)
                .rounded(px(7.0))
                .bg(rgba(0x0000_0066)),
        )
        .when(settings.highlight_windows, |stage| {
            stage.child(
                at(28.0, 44.0, 176.0, 116.0)
                    .rounded(px(7.0))
                    .border_2()
                    .border_color(colors.accent)
                    .bg(colors.accent.opacity(0.2)),
            )
        })
        .child(window(226.0, 36.0, 208.0, 112.0))
        .child(
            at(225.0, 35.0, 210.0, 114.0)
                .border_1()
                .border_color(gpui::white()),
        )
        .child(
            small(225.0, 15.0)
                .rounded(px(3.0))
                .bg(rgba(0x0000_00c0))
                .child("832 × 448"),
        )
        .when(settings.pointer, |stage| {
            stage.child(
                at(338.0, 88.0, 22.0, 22.0)
                    .child(icons::icon(icons::POINTER, gpui::black()).size(px(22.0))),
            )
        })
        .when(settings.magnifier, |stage| stage.child(magnifier()))
        .child(outcome(settings, colors));
    div()
        .id("scene")
        .role(Role::Image)
        .aria_label("What a capture looks like")
        .flex()
        .flex_none()
        .justify_center()
        .h(px(HEIGHT))
        .overflow_hidden()
        .rounded(px(12.0))
        .bg(linear_gradient(
            160.0,
            linear_color_stop(rgb(0x24_42_52), 0.0),
            linear_color_stop(rgb(0x62_74_70), 1.0),
        ))
        .child(stage)
}

/// What the user sees once something is selected.
fn outcome(settings: &Settings, colors: Colors) -> Div {
    let row = div()
        .absolute()
        .top(px(156.0))
        .right(px(WIDTH - 435.0))
        .flex()
        .items_center()
        .gap(px(3.0))
        .p(px(4.0))
        .rounded(px(8.0))
        .bg(rgb(0x20_22_27))
        .text_size(px(10.0))
        .text_color(gpui::white());
    let done = match settings.then {
        Then::Choose | Then::Record | Then::Color | Then::Text | Then::Measure => {
            let shown = |(name, _): &(&str, &str)| match *name {
                "Record" => settings.recording,
                "Scroll" => settings.scrolling,
                _ => true,
            };
            return row.children(BUTTONS.into_iter().filter(shown).map(|(name, shape)| {
                let is_main = name == "Copy";
                let color = if is_main {
                    colors.on_accent
                } else {
                    gpui::white()
                };
                div()
                    .h(px(20.0))
                    .px(px(7.0))
                    .flex()
                    .items_center()
                    .rounded(px(5.0))
                    .bg(if is_main {
                        colors.accent
                    } else {
                        rgba(0xffff_ff1c).into()
                    })
                    .text_color(color)
                    .map(|button| {
                        if settings.icon_buttons {
                            button.child(icons::icon(shape, color).size(px(13.0)))
                        } else {
                            button.child(name)
                        }
                    })
            }));
        }
        Then::Copy => "Copied",
        Then::Save => "Saved",
        Then::Both => "Copied and saved",
    };
    if !settings.confirmations {
        return div();
    }
    row.px(px(12.0))
        .py(px(7.0))
        .font_weight(FontWeight::SEMIBOLD)
        .child(done)
}

fn at(x: f32, y: f32, width: f32, height: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(width))
        .h(px(height))
}

fn small(x: f32, y: f32) -> Div {
    div()
        .absolute()
        .left(px(x))
        .top(px(y))
        .px(px(5.0))
        .py(px(1.0))
        .text_size(px(10.0))
        .text_color(gpui::white())
}

fn window(x: f32, y: f32, width: f32, height: f32) -> Div {
    let line = |share: f32| {
        div()
            .h(px(5.0))
            .w(px((width - 24.0) * share))
            .rounded_full()
            .bg(rgb(0xc3_c9_d2))
    };
    at(x, y, width, height)
        .rounded(px(7.0))
        .overflow_hidden()
        .bg(rgb(0xf6_f7_f9))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(18.0))
                .flex_none()
                .rounded_t(px(7.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .bg(rgb(0xdd_e1_e7))
                .children([0; 3].map(|_| div().size(px(5.0)).rounded_full().bg(rgb(0xa4_ab_b6)))),
        )
        .child(
            div()
                .p(px(12.0))
                .flex()
                .flex_col()
                .gap(px(9.0))
                .children([0.55, 0.9, 0.75, 0.4].map(line)),
        )
}

/// Large pixels, with the color of the one in the middle.
fn magnifier() -> Div {
    const PIXELS: [[u32; 5]; 5] = [
        [0xf6f7f9, 0xf6f7f9, 0xf6f7f9, 0xf6f7f9, 0xf6f7f9],
        [0xf6f7f9, 0xdfe3e8, 0xc3c9d2, 0xc3c9d2, 0xc3c9d2],
        [0xf6f7f9, 0xc3c9d2, 0xc3c9d2, 0xc3c9d2, 0xc3c9d2],
        [0xf6f7f9, 0xdfe3e8, 0xc3c9d2, 0xc3c9d2, 0xc3c9d2],
        [0xf6f7f9, 0xf6f7f9, 0xf6f7f9, 0xf6f7f9, 0xf6f7f9],
    ];
    // Clearly apart from the buttons, which are wider in the font of macOS.
    at(52.0, 104.0, 62.0, 78.0)
        .rounded(px(6.0))
        .overflow_hidden()
        .border_1()
        .border_color(gpui::white())
        .bg(gpui::black())
        .children(PIXELS.map(|row| {
            div()
                .flex()
                .children(row.map(|color| div().w(px(12.0)).h(px(12.0)).flex_none().bg(rgb(color))))
        }))
        .child(
            at(23.0, 23.0, 14.0, 14.0)
                .border_1()
                .border_color(rgb(0xff_33_33)),
        )
        .child(
            div()
                .text_size(px(9.0))
                .text_center()
                .text_color(gpui::white())
                .child(SharedString::from("#C3C9D2")),
        )
}
