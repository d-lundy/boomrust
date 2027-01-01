//! Home for somebody new: what would you like to do first?

use gpui::{AnyElement, Context, Div, FontWeight, Role, Window, div, prelude::*, px};

use super::{Area, MainWindow};
use crate::{
    core::{
        request::Request,
        settings::{Change, Switch},
        shortcut::{Keeper, Then},
    },
    ui::{
        controls::{Colors, Look, STATUS_ICON, TITLE, heading, pressable, switch, words},
        icons,
        settings::{UPDATES, UPDATES_NOTE},
    },
};

/// Of the three cards together.
const WIDTH: f32 = 720.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum First {
    Capture,
    Copies,
    Windows,
    Color,
    Files,
}

impl First {
    /// The ones that come first are for more people.
    const ALL: [Self; 5] = [
        Self::Capture,
        Self::Copies,
        Self::Windows,
        Self::Color,
        Self::Files,
    ];

    const fn tool(self) -> Switch {
        match self {
            Self::Capture => Switch::Screenshots,
            Self::Copies => Switch::ClipboardHistory,
            Self::Windows => Switch::SnapWindows,
            Self::Color => Switch::ColorPicker,
            Self::Files => Switch::ConvertPictures,
        }
    }

    /// Its sign, its name, what it does, and what a click does.
    const fn says(self) -> [&'static str; 4] {
        match self {
            Self::Capture => [
                icons::CAPTURE,
                "Capture the screen",
                "Drag over anything, then copy it, draw on it or save it",
                "Try it now",
            ],
            Self::Copies => [
                icons::CLIPBOARD,
                "Find what you copied",
                "boomrust remembers texts, links and pictures, only on this computer",
                "Turn it on",
            ],
            Self::Windows => [
                icons::SNAP,
                "Arrange your windows",
                "One key puts a window on the left, on the right or everywhere",
                "Choose keys",
            ],
            Self::Color => [
                icons::PALETTE,
                "Pick a color",
                "Click any color on the screen, and its code is copied",
                "Try it now",
            ],
            Self::Files => [
                icons::CONVERT,
                "Convert pictures",
                "Make many pictures smaller, or give them another format",
                "Choose pictures",
            ],
        }
    }
}

impl MainWindow {
    /// Whether Home asks. What was made meanwhile, with a shortcut for example, is better than a question.
    pub(super) fn is_first(&self, cx: &Context<Self>) -> bool {
        let hub = self.hub.read(cx);
        hub.is_new && hub.area == Area::Home && hub.items().is_empty()
    }

    pub(super) fn first(&self, colors: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let hub = self.hub.read(cx);
        let outside = hub.outside.clone();
        let updates = hub.settings.updates;
        let can = |one: &First| outside.tool_problem(one.tool()).is_none();
        let cards = First::ALL.into_iter().filter(can).take(3);
        let cards: Vec<_> = cards.map(|one| Self::first_card(one, colors, cx)).collect();
        let text = "Pick one and boomrust shows you how. What you make is then here on Home.";
        let quiet = |name, text| {
            words(name, text)
                .max_w(px(480.0))
                .text_center()
                .text_color(colors.quiet)
        };
        // Nothing uses the network before somebody has said so.
        let updates = outside.has_updates().then(|| {
            let row = switch(UPDATES, UPDATES, Some(UPDATES_NOTE), updates, colors);
            div()
                .w_full()
                .child(row.on_click(cx.listener(move |this, _, _, cx| {
                    this.save(&Change::Switch(Switch::Updates, !updates), cx);
                })))
        });
        let no_tray = (!outside.has_tray()).then(|| {
            let text = "This desktop has no place for boomrust's icon. Open boomrust again to get back to \
                        this window.";
            quiet("no-tray", text)
        });
        // Elsewhere, boomrust has keys from the start, or the desktop asks for them.
        let no_keys = (outside.keeper() == Keeper::User).then(|| {
            let text = "On this desktop you add the keys for boomrust yourself. Settings says how, under Shortcuts.";
            quiet("no-keys", text)
        });
        div()
            .id("first")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.0))
            .pb(px(24.0))
            .child(
                div()
                    .min_h_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(24.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(8.0))
                            .child(heading("What would you like to do first?").text_size(px(TITLE)))
                            .child(quiet("first-note", text)),
                    )
                    .child(
                        div()
                            .w_full()
                            .max_w(px(WIDTH))
                            .flex()
                            .flex_col()
                            .gap(px(24.0))
                            .child(div().flex().gap(px(12.0)).children(cards))
                            .children(updates),
                    )
                    .child(quiet(
                        "first-later",
                        "You can change all of this later in Settings.",
                    ))
                    .children(no_keys)
                    .children(no_tray),
            )
    }

    fn first_card(what: First, colors: Colors, cx: &mut Context<Self>) -> AnyElement {
        let [shape, name, note, does] = what.says();
        let line = |text: &'static str| -> Div { div().w_full().child(text) };
        pressable(name, name, Look::Card, colors)
            .role(Role::Button)
            .aria_description(format!("{note}. {does}"))
            .flex_1()
            .min_w_0()
            .h_auto()
            .flex_col()
            .items_start()
            .gap(px(8.0))
            .p(px(16.0))
            .child(icons::icon(shape, colors.focus).size(px(STATUS_ICON)))
            .child(line(name).font_weight(FontWeight::SEMIBOLD))
            .child(line(note).flex_1().text_color(colors.quiet))
            .child(
                line(does)
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(colors.focus),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.begin_with(what, window, cx);
            }))
            .into_any_element()
    }

    fn begin_with(&mut self, what: First, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            First::Capture => self.open(&Request::Capture(Then::Choose), window, cx),
            First::Color => self.open(&Request::Capture(Then::Color), window, cx),
            First::Files => self.open(&Request::Convert, window, cx),
            First::Windows => self.show_keys_of(Area::Windows, window, cx),
            First::Copies => {
                self.save(&Change::Switch(Switch::ClipboardHistory, true), cx);
                self.open(&Request::History, window, cx);
            }
        }
    }
}
