//! The same as a page of the main window: the list, and next to it a card with the text and what can be done
//! with it.

use gpui::{Context, Div, FontWeight, Stateful, Window, div, prelude::*, px};

use super::{CUT, EMPTY, Editing, PLACES, SnippetsWindow};
use crate::ui::{
    controls::{
        CARD_CORNER, CORNER, Colors, SMALL, Urgency, alert, button, dimmed, main_button, message,
        words,
    },
    icons,
    main_window::nothing,
};

const LIST: f32 = 264.0;
const GAP: f32 = 12.0;

impl SnippetsWindow {
    /// Whether there is room for a button that adds one. An empty page has its own.
    pub fn can_add(&self) -> bool {
        self.editing.is_none() && self.trouble.is_none() && !self.all.is_empty()
    }

    pub fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit(None, window, cx);
    }

    /// What was done last, or what went wrong.
    fn news(&self, colors: Colors) -> Stateful<Div> {
        let news =
            match (&self.problem, &self.said) {
                (Some(problem), _) => message("snippet-said", problem.clone(), Urgency::AtOnce)
                    .text_color(colors.error),
                (None, Some(said)) => message("snippet-said", said.clone(), Urgency::WhenQuiet)
                    .text_color(colors.focus),
                (None, None) => div().id("snippet-said"),
            };
        news.flex_1().min_w_0().text_size(px(SMALL))
    }

    fn card(colors: Colors) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .gap(px(GAP))
            .p(px(16.0))
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(colors.line)
            .bg(colors.raised)
    }

    pub(super) fn page(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let page = div().flex().flex_1().size_full().min_h_0().gap(px(16.0));
        if let Some(trouble) = &self.trouble {
            return page.child(alert(trouble.clone(), colors));
        }
        if let Some(editing) = &self.editing {
            return page.child(self.editing_card(editing, colors, cx));
        }
        if self.all.is_empty() {
            let add = main_button("new", "New Snippet", colors)
                .px(px(16.0))
                .on_click(cx.listener(|this, _, window, cx| this.add(window, cx)));
            let empty = nothing(icons::SNIPPET, "No snippets yet", EMPTY.into(), colors);
            // Something may have been deleted just now.
            return page.child(empty.child(add).child(div().child(self.news(colors))));
        }
        let list = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LIST))
            .gap(px(8.0))
            .child(div().flex().flex_none().child(self.search.clone()));
        let Some(snippet) = self.shown.get(self.marked) else {
            let empty = message("nothing", super::NOTHING, Urgency::WhenQuiet);
            return page.child(list.child(empty.px(px(8.0)).text_color(colors.quiet)));
        };
        let note = match self.problem.is_none() && self.said.is_none() && snippet.has_places() {
            true => places(colors),
            // Always there, so that nothing moves when there is something to say.
            false => self.news(colors).flex_none().min_h(px(SMALL * 1.5)),
        };
        let text = div()
            .id("preview")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .p(px(12.0))
            .rounded(px(CORNER))
            .bg(colors.list)
            .border_1()
            .border_color(colors.line)
            .child(words("text", snippet.text.clone()));
        let small = |button: Stateful<Div>| button.px(px(12.0));
        let does = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .child(
                small(button("edit", "Edit", colors))
                    .on_click(cx.listener(|this, _, window, cx| this.edit_marked(window, cx))),
            )
            .child(
                small(button("delete", "Delete…", colors))
                    .on_click(cx.listener(|this, _, window, cx| this.ask_to_remove(window, cx))),
            )
            .child(div().flex_1())
            .child(
                main_button("copy", "Copy", colors)
                    .px(px(16.0))
                    .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
            );
        let card = Self::card(colors)
            .child(
                words("name", snippet.name.clone())
                    .flex_none()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(text)
            .child(note)
            .child(does);
        page.child(list.child(self.list(colors, cx))).child(card)
    }

    fn editing_card(&self, editing: &Editing, colors: Colors, cx: &mut Context<Self>) -> Div {
        let note = match editing.text.read(cx).was_cut() {
            true => message("cut", CUT, Urgency::AtOnce)
                .flex_none()
                .text_size(px(SMALL))
                .text_color(colors.error),
            false => places(colors),
        };
        let save = dimmed(self.edited(cx).is_none(), colors, |colors| {
            main_button("save", "Save", colors)
                .px(px(16.0))
                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))
        });
        let back = button("back", "Cancel", colors)
            .px(px(12.0))
            .on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx)));
        Self::card(colors)
            .child(div().flex().flex_none().child(editing.name.clone()))
            .child(div().flex_1().min_h_0().child(editing.text.clone()))
            .child(note)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.0))
                    .child(self.news(colors))
                    .child(back)
                    .child(save),
            )
    }
}

fn places(colors: Colors) -> Stateful<Div> {
    words("places", PLACES)
        .flex_none()
        .text_size(px(SMALL))
        .text_color(colors.quiet)
}
