//! The window that makes a password. It keeps none, and none is in the log.

use gpui::{Context, Div, FocusHandle, FontWeight, Window, div, prelude::*, px};

use super::{
    controls::{
        BAR, CARD_CORNER, Choice, Colors, SMALL, Urgency, alert, button, choices, main_button,
        message, root, rows, setting, spoken, switch, title_bar, window_buttons,
        window_buttons_width, words,
    },
    frame,
    keys::{CloseWindow, CopyMarked, PASSWORD, PASSWORD_BOX, symbols},
    outside::Shared,
};
use crate::{
    core::password::{LENGTHS, Wish},
    platform,
};

pub const WIDTH: f32 = 520.0;
pub const HEIGHT: f32 = 512.0;

pub struct PasswordWindow {
    outside: Shared,
    wish: Wish,
    /// Or why there is none.
    password: Result<String, String>,
    problem: Option<String>,
    focus: FocusHandle,
}

impl PasswordWindow {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let wish = Wish::default();
        Self {
            outside,
            wish,
            password: make(wish),
            problem: None,
            focus,
        }
    }

    fn wish(&mut self, wish: Wish, cx: &mut Context<Self>) {
        self.wish = wish;
        self.password = make(wish);
        self.problem = None;
        cx.notify();
    }

    /// Copies it as a secret, and closes the window.
    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(password) = &self.password else {
            return;
        };
        match self.outside.copy_secret(password) {
            Ok(()) => window.remove_window(),
            Err(reason) => {
                self.problem = Some(format!("This could not be copied. {reason}"));
                cx.notify();
            }
        }
    }

    fn shown(&self, colors: Colors) -> Div {
        let password = self.password.clone().unwrap_or_default();
        let shown = spoken(div().id("password"), format!("Password: {password}"))
            .debug_selector(|| "password".into())
            .key_context(PASSWORD_BOX)
            .track_focus(&self.focus)
            .tab_stop(true)
            .flex()
            .items_center()
            // Enough for the longest one, so that nothing jumps.
            .h(px(80.0))
            .px(px(16.0))
            .rounded(px(CARD_CORNER))
            .bg(colors.raised)
            .border_1()
            .border_color(colors.line)
            .focus_visible(|shown| shown.border_color(colors.focus))
            .font_family(platform::text::fixed_width())
            .text_size(px(16.0))
            .child(div().flex_1().min_w_0().child(password));
        let strength = message("strength", self.wish.strength(), Urgency::WhenQuiet)
            .text_size(px(SMALL))
            .text_color(colors.quiet);
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(shown)
            .child(strength)
    }

    fn options(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let wish = self.wish;
        let lengths = LENGTHS.map(|length| {
            let set = cx.listener(move |this: &mut Self, _: &(), _, cx| {
                this.wish(
                    Wish {
                        length,
                        ..this.wish
                    },
                    cx,
                );
            });
            Choice::new(
                length.to_string(),
                length.to_string(),
                wish.length == length,
                set,
            )
        });
        let lengths = choices("Length", lengths.into(), colors);
        let mut all = vec![setting("Length", None, lengths, colors).into_any_element()];
        type Change = fn(&mut Wish);
        let switches: [(
            &'static str,
            &'static str,
            Option<&'static str>,
            bool,
            Change,
        ); 4] = [
            ("capitals", "Capital letters", None, wish.capitals, |wish| {
                wish.capitals ^= true;
            }),
            ("digits", "Digits", None, wish.digits, |wish| {
                wish.digits ^= true;
            }),
            ("symbols", "Symbols", None, wish.symbols, |wish| {
                wish.symbols ^= true;
            }),
            (
                "easy",
                "Easy to read and type",
                Some("Without 0, O, 1, l and I"),
                wish.is_easy,
                |wish| wish.is_easy ^= true,
            ),
        ];
        for (id, label, note, is_on, change) in switches {
            let row = switch(id, label, note, is_on, colors);
            let row = row.on_click(cx.listener(move |this, _, _, cx| {
                let mut wish = this.wish;
                change(&mut wish);
                this.wish(wish, cx);
            }));
            all.push(row.into_any_element());
        }
        div().flex().flex_col().children(rows(all, colors))
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let again = button("again", "New One", colors)
            .px(px(12.0))
            .on_click(cx.listener(|this, _, _, cx| this.wish(this.wish, cx)));
        let copy = main_button("copy", "Copy", colors)
            .px(px(12.0))
            .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx)));
        let hint = format!(
            "{} copies it. The clipboard history leaves it out.",
            symbols("enter")
        );
        let no_password = self.password.as_ref().err();
        let problem = self.problem.as_ref().or(no_password).cloned();
        div()
            .flex_none()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(colors.line)
            .children(problem.map(|problem| alert(problem, colors)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        words("hint", hint)
                            .flex_1()
                            .min_w_0()
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    )
                    .child(again)
                    .child(copy),
            )
    }
}

fn make(wish: Wish) -> Result<String, String> {
    let password = wish.password(getrandom::fill);
    password.map_err(|error| format!("The system gave no random numbers: {error}"))
}

impl Render for PasswordWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        platform::graphics::tidy_soon();
        let colors = Colors::of(window);
        // On a Mac, its three buttons are on the left.
        let left = if cfg!(target_os = "macos") {
            88.0
        } else {
            16.0
        };
        let title = div().font_weight(FontWeight::SEMIBOLD);
        let bar = title_bar()
            .h(px(BAR))
            .pl(px(left))
            .pr(px(16.0 + window_buttons_width(window, cx)))
            .child(title.child("Make a Password"));
        let body = div()
            .id("body")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(16.0))
            .px(px(16.0))
            .pb(px(16.0))
            .child(self.shown(colors))
            .child(self.options(colors, cx));
        let page = root(colors)
            .key_context(PASSWORD)
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
            .on_action(cx.listener(|this, _: &CopyMarked, window, cx| this.copy(window, cx)))
            .child(
                frame::round(div(), window, true, true)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(bar)
                    .child(body)
                    .child(self.bottom(colors, cx)),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{Entity, TestAppContext, VisualTestContext, size};

    use super::*;
    use crate::ui::{
        keys::bind,
        stand_in::{StandIn, check_controls, keys, press},
    };

    type Opened<'a> = (
        Entity<PasswordWindow>,
        Rc<StandIn>,
        &'a mut VisualTestContext,
    );

    fn open(cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(bind);
        let outside = StandIn::new();
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| PasswordWindow::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        cx.run_until_parked();
        (view, outside, cx)
    }

    fn password(view: &Entity<PasswordWindow>, cx: &VisualTestContext) -> String {
        view.read_with(cx, |view, _| view.password.clone().unwrap())
    }

    #[gpui::test]
    fn it_is_copied_as_a_secret(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let made = password(&view, cx);
        assert_eq!(made.len(), 20);
        *outside.fails.borrow_mut() = true;
        keys(cx, "enter");
        view.update(cx, |view, _| assert!(view.problem.is_some()));
        *outside.fails.borrow_mut() = false;
        keys(cx, "enter");
        assert_eq!(*outside.secrets.borrow(), [made.clone(), made]);
        assert!(outside.copied_text.borrow().is_empty());
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn every_change_makes_a_new_one(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        let click = |cx: &mut VisualTestContext, name: &'static str| {
            let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
            assert!(at.bottom() < px(HEIGHT) && at.right() < px(WIDTH), "{name}");
            cx.simulate_click(at.center(), gpui::Modifiers::none());
            cx.run_until_parked();
        };
        let first = password(&view, cx);
        click(cx, "New One");
        let second = password(&view, cx);
        assert_ne!(first, second);
        for name in ["switch Capital letters", "switch Digits", "switch Symbols"] {
            click(cx, name);
        }
        let small = password(&view, cx);
        assert!(small.bytes().all(|sign| sign.is_ascii_lowercase()));
        click(cx, "switch Easy to read and type");
        assert!(!password(&view, cx).contains('l'));
        view.update(cx, |view, cx| {
            view.wish(
                Wish {
                    length: 64,
                    ..Wish::default()
                },
                cx,
            );
        });
        cx.run_until_parked();
        assert_eq!(password(&view, cx).len(), 64);
        let shown = cx.debug_bounds("password").unwrap();
        assert!(shown.right() < px(WIDTH));
        check_controls(cx, 7);
        // Return on a button presses that, and does not copy.
        view.update_in(cx, |view, window, cx| {
            window.focus(&view.focus, cx);
            window.focus_next(cx);
        });
        press(cx, "enter");
        assert_eq!(cx.windows().len(), 1);
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }
}
