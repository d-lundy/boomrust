//! Makes passwords, in the area Clipboard. It keeps none, and none is in the log.

use gpui::{Context, Div, FocusHandle, Window, div, prelude::*, px, relative};

use super::{MainWindow, running::GAP};
use crate::{
    core::password::{LENGTHS, Strength, Wish},
    platform,
    ui::{
        controls::{
            CARD_CORNER, CORNER, Choice, Colors, INNER_CORNER, SMALL, Urgency, button, choices,
            heading, main_button, message, rows, spoken, switch, words,
        },
        keys::{CopyMarked, PASSWORD_BOX},
    },
};

const SWITCHES: f32 = 264.0;
/// Of the letters.
const LARGE: f32 = 18.0;

pub struct Passwords {
    pub focus: FocusHandle,
    wish: Wish,
    /// Or why there is none. It is made when the page is seen, and gone when the user leaves it.
    pub(super) password: Option<Result<String, String>>,
    said: Option<Result<(), String>>,
}

impl Passwords {
    pub fn new<V>(cx: &mut Context<V>) -> Self {
        Self {
            focus: cx.focus_handle(),
            wish: Wish::default(),
            password: None,
            said: None,
        }
    }

    pub fn forget(&mut self) {
        self.password = None;
        self.said = None;
    }
}

fn make(wish: Wish) -> Result<String, String> {
    let password = wish.password(getrandom::fill);
    password.map_err(|error| format!("The system gave no random numbers: {error}"))
}

impl MainWindow {
    pub(super) fn wish(&mut self, wish: Wish, cx: &mut Context<Self>) {
        self.passwords.wish = wish;
        self.passwords.forget();
        cx.notify();
    }

    /// Copies it as a secret.
    fn copy_password(&mut self, cx: &mut Context<Self>) {
        if let Some(Ok(password)) = &self.passwords.password {
            let done = self.hub.read(cx).outside.copy_secret(password);
            let done = done.map_err(|reason| format!("This could not be copied. {reason}"));
            self.passwords.said = Some(done);
            cx.notify();
        }
    }

    pub(super) fn password_page(&mut self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let wish = self.passwords.wish;
        self.passwords.password.get_or_insert_with(|| make(wish));
        div()
            .flex()
            .flex_col()
            .gap(px(GAP))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(GAP))
                    .child(self.password_card(colors, cx))
                    .child(self.password_options(colors, cx)),
            )
            .child(
                words(
                    "password-note",
                    "boomrust never saves a password, and the clipboard history leaves it out. \
                     Keep it in your password manager.",
                )
                .text_color(colors.quiet),
            )
    }

    fn password_card(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let passwords = &self.passwords;
        let made = passwords.password.clone().unwrap_or(Ok(String::new()));
        let (password, trouble) = match made {
            Ok(password) => (password, None),
            Err(reason) => (String::new(), Some(reason)),
        };
        let shown = spoken(div().id("password"), format!("Password: {password}"))
            .debug_selector(|| "password".into())
            .key_context(PASSWORD_BOX)
            .track_focus(&passwords.focus)
            .tab_stop(true)
            .on_action(cx.listener(|this, _: &CopyMarked, _, cx| this.copy_password(cx)))
            .flex()
            .items_center()
            // Enough for the longest one, so that nothing jumps.
            .h(px(96.0))
            .px(px(16.0))
            .rounded(px(CORNER))
            .bg(colors.list)
            .border_1()
            .border_color(colors.line)
            .focus_visible(|shown| shown.border_color(colors.focus))
            .font_family(platform::text::fixed_width())
            .text_size(px(LARGE))
            .child(div().flex_1().min_w_0().child(password));
        let strength = passwords.wish.strength();
        let color = match strength {
            Strength::Weak => colors.error,
            Strength::Good => colors.focus,
            Strength::Strong | Strength::VeryStrong => colors.good,
        };
        let bar = div().h(px(4.0)).rounded_full().bg(colors.control).child(
            div()
                .h_full()
                .rounded_full()
                .bg(color)
                .w(relative(strength.share())),
        );
        let said = match (&trouble, &passwords.said) {
            (Some(reason), _) | (None, Some(Err(reason))) => {
                message("password-said", reason.clone(), Urgency::AtOnce).text_color(colors.error)
            }
            (None, Some(Ok(()))) => message(
                "password-said",
                "Copied. Paste it where you need it.",
                Urgency::WhenQuiet,
            )
            .text_color(colors.focus),
            (None, None) => div().id("password-said"),
        };
        let wish = passwords.wish;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(GAP))
            .p(px(16.0))
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(colors.line)
            .bg(colors.raised)
            .child(shown)
            .child(
                div().flex().flex_col().gap(px(6.0)).child(bar).child(
                    message("strength", strength.name(), Urgency::WhenQuiet)
                        .text_size(px(SMALL))
                        .text_color(colors.quiet),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        button("again", "New One", colors)
                            .on_click(cx.listener(move |this, _, _, cx| this.wish(wish, cx))),
                    )
                    .child(said.flex_1().min_w_0().text_size(px(SMALL)))
                    .child(
                        main_button("copy-password", "Copy", colors)
                            .px(px(16.0))
                            .on_click(cx.listener(|this, _, _, cx| this.copy_password(cx))),
                    ),
            )
    }

    fn password_options(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let wish = self.passwords.wish;
        let lengths = LENGTHS.map(|length| {
            let set = cx.listener(move |this: &mut Self, _: &(), _, cx| {
                let wish = this.passwords.wish;
                this.wish(Wish { length, ..wish }, cx);
            });
            let label = length.to_string();
            Choice::new(label.clone(), label, wish.length == length, set)
        });
        let lengths = div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.0))
            .py(px(4.0))
            .child(heading("Length"))
            .child(choices("Number of signs", lengths.into(), colors));
        let mut all = vec![lengths.into_any_element()];
        type Change = fn(&mut Wish);
        let switches: [(&str, &str, &str, bool, Change); 3] = [
            ("digits", "Digits", "0 to 9", wish.digits, |wish| {
                wish.digits ^= true;
            }),
            (
                "symbols",
                "Symbols",
                "Such as ! # % &",
                wish.symbols,
                |wish| wish.symbols ^= true,
            ),
            (
                "easy",
                "Easy to read",
                "Without 0, O, 1, l and I",
                wish.is_easy,
                |wish| wish.is_easy ^= true,
            ),
        ];
        for (id, label, note, is_on, change) in switches {
            let row = switch(id, label, Some(note), is_on, colors);
            let row = row.on_click(cx.listener(move |this, _, _, cx| {
                let mut wish = this.passwords.wish;
                change(&mut wish);
                this.wish(wish, cx);
            }));
            all.push(row.into_any_element());
        }
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(SWITCHES))
            .rounded(px(INNER_CORNER))
            .children(rows(all, colors))
    }

    pub(super) fn focus_password(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.passwords.focus, cx);
    }
}
