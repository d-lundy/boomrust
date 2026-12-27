//! A question over the whole window, for Linux. macOS and Windows have their own dialogs for that.
//! GPUI's own one can't be answered with the keyboard and cuts off long text.

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, PromptButton,
    PromptHandle, PromptLevel, PromptResponse, RenderablePromptHandle, Role, SharedString, Window,
    div, prelude::*, px,
};

use super::{
    controls::{Colors, button, floating, ground, main_button, shade, words},
    frame,
    keys::{CloseWindow, NextControl, PreviousControl},
};

pub struct Question {
    title: SharedString,
    text: Option<SharedString>,
    answers: Vec<(PromptButton, FocusHandle)>,
    focus: FocusHandle,
}

/// For `App::set_prompt_builder`.
pub fn ask(
    _: PromptLevel,
    title: &str,
    text: Option<&str>,
    answers: &[PromptButton],
    handle: PromptHandle,
    window: &mut Window,
    cx: &mut App,
) -> RenderablePromptHandle {
    let question = cx.new(|cx| Question {
        title: title.to_owned().into(),
        text: text.map(|text| text.to_owned().into()),
        answers: answers
            .iter()
            .map(|answer| (answer.clone(), cx.focus_handle()))
            .collect(),
        focus: cx.focus_handle(),
    });
    handle.with_view(question, window, cx)
}

impl Question {
    /// Only between the answers, because the window behind is still there.
    fn step(&self, by: usize, window: &mut Window, cx: &mut App) {
        let mut all = self.answers.iter();
        let now = all.position(|(_, focus)| focus.is_focused(window));
        let count = self.answers.len();
        let next = now.map_or(if by == 1 { 0 } else { count - 1 }, |now| {
            (now + by) % count
        });
        window.focus(&self.answers[next].1, cx);
    }

    fn cancel(&self, cx: &mut Context<Self>) {
        let mut all = self.answers.iter();
        if let Some(at) = all.position(|(answer, _)| answer.is_cancel()) {
            cx.emit(PromptResponse(at));
        }
    }
}

impl EventEmitter<PromptResponse> for Question {}

impl Focusable for Question {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Question {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let last = self.answers.len().saturating_sub(1);
        // The one that does something comes last, as everywhere on this system.
        let answers = self.answers.iter().enumerate().rev();
        let answers = answers.map(|(at, (answer, focus))| {
            let build = if at == 0 { main_button } else { button };
            build(("answer", at), answer.label().clone(), colors)
                .track_focus(focus)
                .when(at == last, |button| button.mr_auto())
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(PromptResponse(at))))
        });
        let card = floating(colors)
            .debug_selector(|| "question".into())
            .id("question")
            .role(Role::AlertDialog)
            .aria_label(self.title.clone())
            .flex_col()
            .items_stretch()
            .w(px(400.0))
            .max_w_full()
            .p(px(20.0))
            .gap(px(8.0))
            .child(words("question-title", self.title.clone()).font_weight(FontWeight::SEMIBOLD))
            .children(
                self.text
                    .clone()
                    .map(|text| words("question-text", text).text_color(colors.quiet)),
            )
            .child(div().pt(px(12.0)).flex().gap(px(8.0)).children(answers));
        let behind = frame::round(div(), window, true, true)
            .size_full()
            .occlude()
            .bg(shade())
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .child(card);
        frame::inside(ground(colors), window)
            .key_context("Question")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NextControl, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousControl, window, cx| {
                this.step(this.answers.len() - 1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &CloseWindow, _, cx| this.cancel(cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => this.cancel(cx),
                    // Without a chosen button, it is the one that stands out.
                    "enter"
                        if !this
                            .answers
                            .iter()
                            .any(|(_, focus)| focus.is_focused(window)) =>
                    {
                        cx.emit(PromptResponse(0));
                    }
                    _ => {}
                }
                // Nothing gets to the window behind. Buttons had the key before.
                cx.stop_propagation();
            }))
            .child(behind)
    }
}
