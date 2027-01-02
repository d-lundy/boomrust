//! The bar for a recording. First it asks what the video should have, and then it shows how long it is.

use std::time::Duration;

use gpui::{
    Context, FocusHandle, FontWeight, Hsla, KeyDownEvent, MouseButton, Role, Task, Window, div,
    prelude::*, px,
};

use super::{
    controls::{
        Colors, Look, SMALL, Urgency, button, floating, ground, icon_button, keep_focus,
        main_button, message, pressable, toggled, words,
    },
    frame::SHADOW,
    icons,
    keys::{CloseWindow, NextControl, PreviousControl, RECORD},
    outside::Shared,
};
use crate::core::{
    message::FromWindow,
    recording::time_text,
    request::Request,
    settings::{Change, Settings, Switch},
    shortcut::Then,
};

pub const ASKS: (f32, f32) = (792.0, 42.0);
pub const RUNS: (f32, f32) = (344.0, 42.0);

/// How long it waits, if that is wanted.
const LATER: u32 = 3;

enum Step {
    Asks,
    /// Seconds left.
    Counts(u32),
    /// Seconds since the beginning.
    Runs(u64),
}

pub struct RecordBar {
    outside: Shared,
    focus: FocusHandle,
    settings: Settings,
    step: Step,
    problem: Option<String>,
    counting: Option<Task<()>>,
}

impl RecordBar {
    pub fn new(
        outside: Shared,
        is_running: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        keep_focus(&focus, window, cx);
        let settings = outside.settings_file().load().settings;
        Self {
            outside,
            focus,
            settings,
            step: if is_running {
                Step::Runs(0)
            } else {
                Step::Asks
            },
            problem: None,
            counting: None,
        }
    }

    pub fn show_time(&mut self, seconds: u64, cx: &mut Context<Self>) {
        self.step = Step::Runs(seconds);
        cx.notify();
    }

    fn turn(&mut self, switch: Switch, cx: &mut Context<Self>) {
        let change = Change::Switch(switch, !self.settings.is_on(switch));
        match self.outside.settings_file().save(&change) {
            Ok(()) => {
                self.settings.apply(&change);
                self.problem = None;
                self.outside.send(FromWindow::SettingsChanged);
            }
            Err(reason) => self.problem = Some(format!("This could not be saved: {reason}")),
        }
        cx.notify();
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.step {
            Step::Asks if self.settings.record_later => self.count(LATER, window, cx),
            Step::Asks => self.record(window),
            _ => {}
        }
    }

    fn record(&self, window: &mut Window) {
        self.outside.send(FromWindow::Record);
        window.remove_window();
    }

    fn count(&mut self, left: u32, window: &Window, cx: &mut Context<Self>) {
        self.step = Step::Counts(left);
        self.counting = Some(cx.spawn_in(window, async move |this, cx| {
            let second = Duration::from_secs(1);
            cx.background_executor().timer(second).await;
            let _ = this.update_in(cx, |this, window, cx| match left {
                0 | 1 => this.record(window),
                _ => this.count(left - 1, window, cx),
            });
        }));
        cx.notify();
    }

    /// Back to the choices, and from there away.
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.step {
            Step::Asks => window.remove_window(),
            Step::Counts(_) => {
                self.counting = None;
                self.step = Step::Asks;
                cx.notify();
            }
            // Only Stop ends a recording.
            Step::Runs(_) => {}
        }
    }

    /// One thing that the video can have. A dot and the name say whether it does.
    fn choice(
        &self,
        switch: Switch,
        (name, off, width): (&'static str, &'static str, f32),
        colors: Colors,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let is_on = self.settings.is_on(switch);
        let (color, shown) = match is_on {
            true => (colors.good, name),
            false => (colors.quiet, off),
        };
        pressable(name, name, Look::Plain, colors)
            .role(Role::Switch)
            .aria_toggled(toggled(is_on))
            // The longer of both names fits, so that nothing moves under the pointer.
            .w(px(width))
            .gap(px(8.0))
            .child(dot(color, is_on))
            .child(shown)
            .on_click(cx.listener(move |this, _, _, cx| this.turn(switch, cx)))
    }

    fn asks(&self, colors: Colors, cx: &Context<Self>) -> gpui::Div {
        let start = main_button("start", "Start Recording", colors)
            .on_click(cx.listener(|this, _, window, cx| this.start(window, cx)));
        let close = icon_button("close", icons::CLOSE, "Don't Record", Look::Bare, colors)
            .on_click(|_, window, _| window.remove_window());
        let choices = [
            (
                Switch::RecordSound,
                ("Computer Sound", "Computer Sound Off", 176.0),
            ),
            (
                Switch::RecordMicrophone,
                ("Microphone", "Microphone Off", 144.0),
            ),
            (
                Switch::RecordPointer,
                ("Mouse Pointer", "Mouse Pointer Off", 160.0),
            ),
            (Switch::RecordLater, ("After 3 s", "At Once", 100.0)),
        ];
        let choices = choices.map(|(switch, names)| self.choice(switch, names, colors, cx));
        floating(colors)
            .gap(px(4.0))
            .children(choices)
            .child(start.flex_grow(1.0))
            .child(close)
    }

    fn counts(left: u32, colors: Colors, cx: &Context<Self>) -> gpui::Div {
        let now = main_button("now", "Start Now", colors)
            .on_click(cx.listener(|this, _, window, _| this.record(window)));
        let back = button("back", "Cancel", colors)
            .on_click(cx.listener(|this, _, window, cx| this.back(window, cx)));
        let text = message(
            "left",
            format!("The recording starts in {left}"),
            Urgency::AtOnce,
        );
        floating(colors)
            .gap(px(4.0))
            .pl(px(12.0))
            .child(text.mr(px(8.0)).font_weight(FontWeight::SEMIBOLD))
            .child(back)
            .child(now)
    }

    fn runs(&self, seconds: u64, colors: Colors, cx: &Context<Self>) -> gpui::Div {
        let stop = button("stop", "Stop", colors).on_click(cx.listener(|this, _, _, _| {
            // The same as the shortcut. The bar goes when boomrust says so.
            let stop = FromWindow::Now(Request::Capture(Then::Record));
            this.outside.send(stop);
        }));
        let time = words("time", time_text(seconds))
            .min_w(px(40.0))
            .font_weight(FontWeight::SEMIBOLD);
        let note = words("note", "This bar is not in the video")
            .text_size(px(SMALL))
            .text_color(colors.quiet);
        floating(colors)
            .gap(px(8.0))
            .pl(px(12.0))
            .child(dot(colors.error, true))
            .child(time)
            .child(note)
            .child(div().ml_auto().child(stop))
    }
}

/// Filled, or only a ring, so that it does not depend on the color alone.
fn dot(color: Hsla, is_filled: bool) -> gpui::Div {
    let dot = div().flex_none().size(px(8.0)).rounded_full();
    let dot = dot.border_1().border_color(color);
    dot.when(is_filled, |dot| dot.bg(color))
}

impl Render for RecordBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let bar = match self.step {
            Step::Asks => self.asks(colors, cx),
            Step::Counts(left) => Self::counts(left, colors, cx),
            Step::Runs(seconds) => self.runs(seconds, colors, cx),
        };
        let problem = self.problem.clone();
        let problem = problem.map(|problem| {
            let problem = message("problem", problem, Urgency::AtOnce);
            floating(colors)
                .px(px(12.0))
                .text_color(colors.error)
                .child(problem)
        });
        ground(colors)
            .track_focus(&self.focus)
            .key_context(RECORD)
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.back(window, cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                // For a button that has the focus, the key means that button.
                if event.keystroke.key == "enter" && this.focus.is_focused(window) {
                    this.start(window, cx);
                }
            }))
            .p(px(SHADOW))
            .child(
                bar.id("bar")
                    .role(Role::Dialog)
                    .aria_label("Recording")
                    .size_full()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default()),
            )
            .children(problem)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

    use super::*;
    use crate::ui::{
        outside::Outside as _,
        stand_in::{StandIn, check_controls, keys, press},
    };

    type Opened<'a> = (Rc<StandIn>, Entity<RecordBar>, &'a mut VisualTestContext);

    fn open(is_running: bool, cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(crate::ui::keys::bind);
        let outside = StandIn::new();
        let shared: Shared = outside.clone();
        let (view, cx) =
            cx.add_window_view(move |window, cx| RecordBar::new(shared, is_running, window, cx));
        let (width, height) = if is_running { RUNS } else { ASKS };
        cx.simulate_resize(gpui::size(
            px(width + 2.0 * SHADOW),
            px(height + 2.0 * SHADOW),
        ));
        cx.run_until_parked();
        (outside, view, cx)
    }

    fn click(cx: &mut VisualTestContext, name: &'static str) {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
        cx.simulate_click(at.center(), Modifiers::none());
        cx.run_until_parked();
    }

    fn pass(cx: &mut VisualTestContext, seconds: u64) {
        for _ in 0..seconds {
            cx.executor().advance_clock(Duration::from_secs(1));
            cx.run_until_parked();
        }
    }

    #[gpui::test]
    fn what_is_chosen_stays_for_the_next_time(cx: &mut TestAppContext) {
        let (outside, _, cx) = open(false, cx);
        check_controls(cx, 6);
        for name in ["Computer Sound", "Microphone", "Mouse Pointer", "After 3 s"] {
            click(cx, name);
        }
        let settings = outside.settings_file().load().settings;
        assert!(settings.record_sound && settings.record_microphone && settings.record_later);
        assert!(!settings.record_pointer);
        assert_eq!(
            *outside.sent.borrow(),
            [const { FromWindow::SettingsChanged }; 4]
        );
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui::test]
    fn enter_starts_and_escape_does_not(cx: &mut TestAppContext) {
        let (outside, _, cx) = open(false, cx);
        keys(cx, "enter");
        assert_eq!(*outside.sent.borrow(), [FromWindow::Record]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn escape_records_nothing(cx: &mut TestAppContext) {
        let (outside, _, cx) = open(false, cx);
        keys(cx, "escape");
        assert!(outside.sent.borrow().is_empty());
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn enter_on_a_choice_changes_it(cx: &mut TestAppContext) {
        let (outside, _, cx) = open(false, cx);
        keys(cx, "tab");
        press(cx, "enter");
        assert_eq!(*outside.sent.borrow(), [FromWindow::SettingsChanged]);
        assert!(outside.settings_file().load().settings.record_sound);
    }

    #[gpui::test]
    fn it_counts_to_zero_or_back_to_the_choices(cx: &mut TestAppContext) {
        let (outside, _, cx) = open(false, cx);
        click(cx, "After 3 s");
        outside.sent.borrow_mut().clear();
        click(cx, "Start Recording");
        pass(cx, 2);
        check_controls(cx, 2);
        keys(cx, "escape");
        pass(cx, 5);
        assert!(outside.sent.borrow().is_empty(), "it was stopped");
        click(cx, "Start Recording");
        pass(cx, 3);
        assert_eq!(*outside.sent.borrow(), [FromWindow::Record]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn only_stop_ends_a_recording(cx: &mut TestAppContext) {
        let (outside, view, cx) = open(true, cx);
        view.update(cx, |view, cx| view.show_time(3661, cx));
        check_controls(cx, 1);
        keys(cx, "escape");
        assert_eq!(cx.windows().len(), 1);
        click(cx, "Stop");
        let stop = FromWindow::Now(Request::Capture(Then::Record));
        assert_eq!(*outside.sent.borrow(), [stop]);
    }

    #[gpui::test]
    fn everything_fits_into_the_bar(cx: &mut TestAppContext) {
        let (_, _, cx) = open(false, cx);
        let places = |cx: &mut VisualTestContext| {
            [
                "Computer Sound",
                "Mouse Pointer",
                "Start Recording",
                "Don't Record",
            ]
            .map(|name| cx.debug_bounds(name).unwrap())
        };
        let before = places(cx);
        assert!(before[3].right() < px(ASKS.0 + SHADOW), "{before:?}");
        for name in ["Computer Sound", "Microphone", "Mouse Pointer", "After 3 s"] {
            click(cx, name);
        }
        assert_eq!(places(cx), before, "nothing moves under the pointer");
    }
}
