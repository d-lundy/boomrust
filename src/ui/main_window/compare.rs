//! Two copied texts next to each other, with what is different marked.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, Div, FocusHandle, ListAlignment, ListState, Role, StyledText, div,
    prelude::*, px,
};

use super::MainWindow;
use crate::{
    core::compare::{Comparison, Line, Row},
    platform,
    ui::{
        controls::{
            self, CARD_CORNER, Colors, SMALL, Urgency, button, dimmed, main_button, message, words,
        },
        keys::{GoBack, MarkNext, MarkPrevious, SEARCH, STEP},
    },
};

/// For the numbers of the lines.
const NUMBERS: f32 = 40.0;

pub struct Both {
    result: Rc<Comparison>,
    lines: ListState,
    /// Which of the differences the user went to.
    place: Option<usize>,
    pub focus: FocusHandle,
}

impl Both {
    pub fn new<V>(result: Comparison, cx: &mut Context<V>) -> Self {
        Self {
            lines: ListState::new(result.rows.len(), ListAlignment::Top, px(200.0)),
            result: Rc::new(result),
            place: None,
            focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// Goes to the next difference, or to the one before.
    fn go(&mut self, is_forward: bool) {
        let last = self.result.places.len().saturating_sub(1);
        let place = match (self.place, is_forward) {
            (None, _) => 0,
            (Some(place), true) => last.min(place + 1),
            (Some(place), false) => place.saturating_sub(1),
        };
        if let Some(row) = self.result.places.get(place) {
            self.place = Some(place);
            // With two lines before it, to see where it is.
            self.lines.scroll_to(gpui::ListOffset {
                item_ix: row.saturating_sub(2),
                offset_in_item: px(0.0),
            });
        }
    }

    fn says(&self) -> String {
        match self.place {
            Some(place) if !self.result.is_rough => {
                format!("Difference {} of {}", place + 1, self.result.places.len())
            }
            _ => count(&self.result),
        }
    }

    fn line(&self, position: usize, colors: Colors) -> AnyElement {
        let Some(row) = self.result.rows.get(position).copied() else {
            return div().into_any_element();
        };
        let [old, new] = self.result.sides(row);
        let text = |line: &Option<Line>| {
            line.as_ref()
                .map_or("nothing", |line| &line.text)
                .to_owned()
        };
        let spoken = match row {
            Row::Same(..) => text(&new),
            _ => format!("Different. Before: {}. Now: {}", text(&old), text(&new)),
        };
        let place = self.place.and_then(|place| self.result.places.get(place));
        let is_here = place == Some(&position);
        controls::spoken(div().id(("line", position)), spoken)
            .debug_selector(move || format!("line {position}"))
            .flex()
            .w_full()
            .border_l_2()
            .border_color(match is_here {
                true => colors.focus,
                false => gpui::transparent_black(),
            })
            .child(side(row.in_old().zip(old), row, true, colors))
            .child(side(row.in_new().zip(new), row, false, colors))
            .into_any_element()
    }
}

/// How many differences there are, in words.
fn count(result: &Comparison) -> String {
    match result.places.len() {
        0 if result.is_same() => "Both texts are the same.".into(),
        0 => "All lines are the same. Only the line breaks are different.".into(),
        _ if result.is_rough => "Most of the two texts is different.".into(),
        1 => "1 difference".into(),
        count => format!("{count} differences"),
    }
}

fn side(line: Option<(usize, Line)>, row: Row, is_old: bool, colors: Colors) -> Div {
    let is_same = matches!(row, Row::Same(..));
    // Not only the color says it.
    let (sign, color) = match (is_same, is_old) {
        (true, _) => ("", colors.quiet),
        (false, true) => ("−", colors.error),
        (false, false) => ("+", colors.good),
    };
    let (part, behind) = colors.difference(color);
    let side = div()
        .flex()
        .flex_1()
        .min_w_0()
        .gap(px(8.0))
        .px(px(8.0))
        .py(px(2.0));
    let Some((number, line)) = line else {
        return side;
    };
    let marks = line.marks.into_iter().map(|mark| (mark, part));
    side.when(!is_same, |side| side.bg(behind))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_end()
                .w(px(NUMBERS))
                .text_color(colors.quiet)
                .child((number + 1).to_string()),
        )
        .child(div().flex_none().w(px(8.0)).text_color(color).child(sign))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(StyledText::new(line.text).with_highlights(marks)),
        )
}

impl MainWindow {
    pub(super) fn both(&self, both: &Both, colors: Colors, cx: &mut Context<Self>) -> Div {
        let result = &both.result;
        let last = result.places.len().saturating_sub(1);
        let is_first = both.place.unwrap_or(0) == 0;
        let is_last = result.places.is_empty() || both.place == Some(last);
        let step = |id, name, is_off, is_forward| {
            dimmed(is_off, colors, |colors| {
                button(id, name, colors).on_click(cx.listener(move |this, _, _, cx| {
                    this.go_to_difference(is_forward, cx);
                }))
            })
        };
        let name = |id, name| {
            words(id, name)
                .flex_1()
                .px(px(16.0))
                .py(px(8.0))
                .text_size(px(SMALL))
                .text_color(colors.quiet)
        };
        let line = cx.processor(move |this: &mut Self, position, _, _| {
            let both = this.copies.both.as_ref();
            both.map_or_else(
                || div().into_any_element(),
                |both| both.line(position, colors),
            )
        });
        let lines = div()
            .id("lines")
            .role(Role::Group)
            .aria_label("Both texts")
            .key_context(SEARCH)
            .track_focus(&both.focus)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(colors.line)
            .overflow_hidden()
            .focus_visible(|lines| lines.border_color(colors.focus))
            .bg(colors.list)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .border_b_1()
                    .border_color(colors.line)
                    .child(name("before", "Copied first"))
                    .child(name("now", "Copied last")),
            )
            .child(
                gpui::list(both.lines.clone(), line)
                    .flex_1()
                    .font_family(platform::text::fixed_width())
                    .text_size(px(SMALL)),
            );
        div()
            .key_context(STEP)
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.stop_comparing(window, cx)))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| this.go_to_difference(true, cx)))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| {
                this.go_to_difference(false, cx);
            }))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(12.0))
            .child(lines)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        message("differences", both.says(), Urgency::WhenQuiet)
                            .flex_1()
                            .text_color(colors.quiet),
                    )
                    .child(step("previous", "Previous", is_first, false))
                    .child(step("next", "Next", is_last, true))
                    .child(
                        main_button("back", "Done", colors)
                            .px(px(16.0))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.stop_comparing(window, cx);
                            })),
                    ),
            )
    }

    fn go_to_difference(&mut self, is_forward: bool, cx: &mut Context<Self>) {
        if let Some(both) = &mut self.copies.both {
            both.go(is_forward);
            cx.notify();
        }
    }
}
