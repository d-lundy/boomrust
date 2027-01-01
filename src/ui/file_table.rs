//! What the pages for many files share: the table with the old and the new names, and the dialog.

use std::path::PathBuf;

use gpui::{
    Context, Div, FontWeight, PathPromptOptions, Stateful, UniformList, div, prelude::*, px,
};

use super::{
    controls::{CARD_CORNER, Colors, Look, SMALL, icon_button, words},
    icons, words,
};

const ROW: f32 = 40.0;
/// Two small buttons fit, so that the columns are straight.
const BUTTONS: f32 = 64.0;
const GAP: f32 = 12.0;

/// What becomes of a file.
pub enum New {
    Will(String),
    Is(String),
    Problem(String),
    /// It stays as it is.
    Same,
}

/// Around everything else on such a page.
pub fn page() -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_h_0()
        .gap(px(GAP))
}

/// Where one says what should happen.
pub fn card(colors: Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(GAP))
        .p(px(16.0))
        .rounded(px(CARD_CORNER))
        .border_1()
        .border_color(colors.line)
        .bg(colors.raised)
}

fn cells(old: impl IntoElement, new: impl IntoElement, end: impl IntoElement) -> Div {
    let half = || div().flex_1().min_w_0();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(GAP))
        .pl(px(16.0))
        .pr(px(8.0))
        .child(half().child(old))
        .child(half().child(new))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_end()
                .w(px(BUTTONS))
                .child(end),
        )
}

pub fn table(rows: UniformList, colors: Colors) -> Div {
    let top = cells("File", "Becomes", div())
        .py(px(8.0))
        .text_size(px(SMALL))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colors.quiet);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .rounded(px(CARD_CORNER))
        .border_1()
        .border_color(colors.line)
        .bg(colors.raised)
        .child(top)
        .child(rows.flex_1().min_h_0())
        .child(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .py(px(8.0))
                .border_t_1()
                .border_color(colors.line)
                .text_size(px(SMALL))
                .text_color(colors.quiet)
                .child("Drop more files anywhere in this window"),
        )
}

pub fn row(
    position: usize,
    old: String,
    new: New,
    buttons: impl IntoElement,
    colors: Colors,
) -> Div {
    let (text, color) = match new {
        New::Will(text) => (text, colors.text),
        New::Is(text) => (text, colors.focus),
        New::Problem(text) => (text, colors.error),
        New::Same => ("Stays".into(), colors.quiet),
    };
    let new = words(("new", position), text).truncate().text_color(color);
    cells(words(("old", position), old).truncate(), new, buttons)
        .w_full()
        .h(px(ROW))
        .border_t_1()
        .border_color(colors.line)
}

pub fn remove(position: usize, colors: Colors) -> Stateful<Div> {
    let name = "Remove from the list";
    icon_button(("remove", position), icons::CLOSE, name, Look::Bare, colors)
}

/// Shows the dialog of the system. `then` gets the files, or why there was no dialog. It is not called if the
/// user chooses nothing.
pub fn ask_for_files<V: 'static>(
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, Result<Vec<PathBuf>, String>, &mut Context<V>) + 'static,
) {
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: true,
        prompt: Some("Add".into()),
    });
    cx.spawn(async move |this, cx| {
        let answer = match paths.await {
            Ok(Ok(Some(paths))) => Ok(paths),
            Ok(Err(_)) => Err(format!("{} did not show the dialog.", words::SYSTEM)),
            _ => return,
        };
        let _ = this.update(cx, |this, cx| then(this, answer, cx));
    })
    .detach();
}
