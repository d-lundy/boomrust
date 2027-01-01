//! The area Colors: a picked color in all formats, its shades, the last ones, and what can be read on it.

use gpui::{
    ClickEvent, Context, Div, FontWeight, KeyDownEvent, MouseButton, Role, Stateful, div,
    prelude::*, px, relative,
};

use super::{MainWindow, captures::nothing, running::GAP};
use crate::{
    core::{
        color::{ColorFormat, SHADES, contrast, ratio_text, says, shades},
        document::Color,
        request::Request,
        shortcut::{Purpose, Then},
    },
    platform,
    ui::{
        controls::{
            CARD_CORNER, CORNER, Colors, SMALL, Urgency, button, heading, main_button, message,
            rows, toggled, words,
        },
        editor::panels::solid,
        icons,
        keys::{COPY_BOX, CopyMarked},
    },
};

const WHITE: Color = [255; 3];
const BLACK: Color = [0; 3];
/// Of the letters.
const LARGE: f32 = 18.0;
const SHADE: f32 = 40.0;
/// How many of the last colors are next to each other.
const COLUMNS: usize = 6;
/// The ring around the chosen one, and the gap to it.
const RING: f32 = 2.0;

/// The color that the page is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    /// The shades are of this one.
    pub(super) picked: Color,
    /// It, or one of its shades.
    pub(super) shade: usize,
}

impl Chosen {
    pub fn new(picked: Color) -> Self {
        Self {
            picked,
            shade: SHADES / 2,
        }
    }

    fn color(self) -> Color {
        shades(self.picked)[self.shade]
    }
}

/// White or black, whichever can be read better on it.
fn on(color: Color) -> Color {
    match contrast(WHITE, color) > contrast(BLACK, color) {
        true => WHITE,
        false => BLACK,
    }
}

impl MainWindow {
    pub(super) fn copy_color(&mut self, format: ColorFormat, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        if let Some(chosen) = hub.color {
            let text = format.write(chosen.color());
            let done = hub.outside.copy_text(&text);
            let done = done.map(|()| (format, text));
            self.copied_color =
                Some(done.map_err(|reason| format!("This could not be copied. {reason}")));
            cx.notify();
        }
    }

    pub(super) fn choose_color(&mut self, chosen: Chosen, cx: &mut Context<Self>) {
        self.copied_color = None;
        self.hub.update(cx, |hub, cx| {
            hub.color = Some(chosen);
            cx.notify();
        });
    }

    pub(super) fn colors(&mut self, colors: Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let page = div()
            .id("colors")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(GAP))
            .px(px(24.0))
            .pt(px(4.0))
            .pb(px(24.0));
        let hub = self.hub.read(cx);
        let pick = hub.settings.active_shortcut(Purpose::Color);
        let (chosen, picked) = (hub.color, hub.colors.clone());
        let pick_color = main_button("pick", "Pick a Color", colors)
            .px(px(16.0))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                this.open(&Request::Capture(Then::Color), window, cx);
            }));
        let Some(chosen) = chosen else {
            let mut note =
                "Click anywhere on the screen. The color is copied then, and here you see \
                            it in all formats, with its shades."
                    .to_owned();
            if let Some(keys) = pick {
                note = format!("{note} {} does it in any program.", keys.symbols());
            }
            let empty = nothing(icons::PALETTE, "No color yet", note, colors);
            return page.child(empty.child(pick_color));
        };
        let said = match &self.copied_color {
            Some(Ok((_, text))) => {
                message("color-said", format!("Copied {text}"), Urgency::WhenQuiet)
                    .text_color(colors.focus)
            }
            Some(Err(reason)) => {
                message("color-said", reason.clone(), Urgency::AtOnce).text_color(colors.error)
            }
            None => words("color-note", "Your last colors, until boomrust quits")
                .text_color(colors.quiet),
        };
        let top = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(GAP))
            .child(said.flex_1().min_w_0().truncate())
            .child(pick_color);
        let main = div()
            .flex()
            .gap(px(GAP))
            .child(Self::swatch(chosen))
            .child(self.formats(chosen.color(), colors, cx));
        let below = div()
            .flex()
            .gap(px(GAP))
            .child(self.last_colors(chosen, &picked, colors, cx))
            .child(Self::readable(chosen.color(), colors));
        let shades = self.shades(chosen, colors, cx);
        page.children([top, main, shades, below].map(|part| part.flex_none()))
    }

    /// The color itself, large.
    fn swatch(chosen: Chosen) -> Div {
        let color = chosen.color();
        let hex = ColorFormat::Hex;
        let note = match color == chosen.picked {
            true => "Picked from the screen".into(),
            false => format!("A shade of {}", hex.write(chosen.picked)),
        };
        div()
            .flex()
            .flex_col()
            .justify_between()
            .flex_none()
            .w(relative(0.34))
            .p(px(16.0))
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(gpui::black().opacity(0.15))
            .bg(solid(color))
            .text_color(solid(on(color)))
            .child(
                words("color", hex.write(color))
                    .font_family(platform::text::fixed_width())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(LARGE)),
            )
            .child(words("color-from", note).text_size(px(SMALL)))
    }

    fn formats(&self, color: Color, colors: Colors, cx: &mut Context<Self>) -> Div {
        let row = |format: ColorFormat| {
            let name = format.name();
            let is_copied = matches!(&self.copied_color, Some(Ok((one, _))) if *one == format);
            let label = if is_copied { "Copied" } else { "Copy" };
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_none()
                        .w(px(40.0))
                        .text_color(colors.quiet)
                        .child(name),
                )
                .child(
                    words(name, format.write(color))
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .font_family(platform::text::fixed_width())
                        .text_size(px(SMALL)),
                )
                .child(
                    button(("copy", format as usize), label, colors)
                        .aria_label(format!("Copy {name}"))
                        .debug_selector(move || format!("copy {name}"))
                        .w(px(72.0))
                        .on_click(cx.listener(move |this, _, _, cx| this.copy_color(format, cx))),
                )
                .into_any_element()
        };
        let all = ColorFormat::ALL.map(row).into();
        div().flex_1().min_w_0().children(rows(all, colors))
    }

    /// Colors next to each other. They have the focus together, the arrow keys go through them, and Return copies
    /// the chosen one.
    #[expect(clippy::too_many_arguments)]
    fn color_group(
        &self,
        name: &'static str,
        columns: usize,
        at: Option<usize>,
        now: Color,
        all: &[Chosen],
        each: impl Fn(Stateful<Div>, usize) -> Stateful<Div>,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let count = all.len();
        let buttons: Vec<_> = all
            .iter()
            .enumerate()
            .map(|(index, chosen)| {
                let chosen = *chosen;
                let color = div()
                    .id((name, index))
                    .debug_selector(move || format!("{name} {index}"))
                    .role(Role::RadioButton)
                    .aria_label(ColorFormat::Hex.write(chosen.color()))
                    .aria_toggled(toggled(at == Some(index)))
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(count)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_color(chosen, cx)));
                each(color, index)
            })
            .collect();
        let all = all.to_vec();
        div()
            .id(name)
            .debug_selector(move || name.into())
            .role(Role::RadioGroup)
            .aria_label(format!("{name}: {}", ColorFormat::Hex.write(now)))
            .key_context(COPY_BOX)
            .focusable()
            .tab_stop(true)
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_action(cx.listener(|this, _: &CopyMarked, _, cx| {
                let format = this.hub.read(cx).settings.color_format;
                this.copy_color(format, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                // Two keys can come before the next picture.
                let now = this.hub.read(cx).color;
                let now = all.iter().position(|one| Some(*one) == now);
                let at = now.or(at).unwrap_or(0);
                let to = match event.keystroke.key.as_str() {
                    "left" => at + count - 1,
                    "right" => at + 1,
                    "up" if at >= columns => at - columns,
                    "down" if at + columns < count => at + columns,
                    "up" | "down" => at,
                    _ => return,
                };
                cx.stop_propagation();
                this.choose_color(all[to % count], cx);
            }))
            .rounded(px(CORNER))
            .border_2()
            .border_color(gpui::transparent_black())
            .focus_visible(|group| colors.ring(group, colors.focus))
            .children(buttons)
    }

    fn shades(&self, chosen: Chosen, colors: Colors, cx: &mut Context<Self>) -> Div {
        let all = shades(chosen.picked);
        let each = |shade: Stateful<Div>, index: usize| {
            let mark = div().size(px(8.0)).rounded_full();
            shade
                .flex()
                .items_center()
                .justify_center()
                .flex_1()
                .h(px(SHADE))
                .bg(solid(all[index]))
                .when(index == 0, |shade| shade.rounded_l(px(CORNER)))
                .when(index + 1 == SHADES, |shade| shade.rounded_r(px(CORNER)))
                .when(index == chosen.shade, |shade| {
                    shade.child(mark.bg(solid(on(all[index]))))
                })
        };
        let each_one: Vec<_> = (0..SHADES)
            .map(|shade| Chosen { shade, ..chosen })
            .collect();
        let (at, now) = (Some(chosen.shade), chosen.color());
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(heading("Shades"))
            .child(
                self.color_group("Shade", SHADES, at, now, &each_one, each, colors, cx)
                    .flex(),
            )
    }

    fn last_colors(
        &self,
        chosen: Chosen,
        picked: &[Color],
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Div {
        let at = picked.iter().position(|&one| one == chosen.picked);
        let each = |last: Stateful<Div>, index: usize| {
            let ring = match at == Some(index) {
                true => colors.focus,
                false => gpui::transparent_black(),
            };
            last.w(relative(1.0 / COLUMNS as f32))
                .h(px(SHADE))
                .p(px(1.0))
                .rounded(px(CORNER))
                .border(px(RING))
                .border_color(ring)
                .child(
                    div()
                        .size_full()
                        .rounded(px(CORNER - RING))
                        .border_1()
                        .border_color(colors.line)
                        .bg(solid(picked[index])),
                )
        };
        let all: Vec<_> = picked.iter().map(|&one| Chosen::new(one)).collect();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(6.0))
            .child(heading("Last colors"))
            .child(
                self.color_group(
                    "Last color",
                    COLUMNS,
                    at,
                    chosen.picked,
                    &all,
                    each,
                    colors,
                    cx,
                )
                .flex()
                .flex_wrap(),
            )
    }

    /// Whether white and black text can be read on it.
    fn readable(color: Color, colors: Colors) -> Div {
        let card = |name: &'static str, text: Color| {
            let ratio = contrast(text, color);
            div()
                .flex()
                .flex_col()
                .justify_between()
                .flex_1()
                .min_w_0()
                .h(px(2.0 * SHADE))
                .p(px(12.0))
                .rounded(px(CARD_CORNER))
                .border_1()
                .border_color(colors.line)
                .bg(solid(color))
                .text_color(solid(text))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                .child(
                    words(name, format!("{}, {}", ratio_text(ratio), says(ratio)))
                        .text_size(px(SMALL)),
                )
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(6.0))
            .child(heading("Contrast"))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .pt(px(2.0))
                    .child(card("White text", WHITE))
                    .child(card("Black text", BLACK)),
            )
    }
}
