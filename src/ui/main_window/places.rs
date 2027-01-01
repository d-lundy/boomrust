//! The area Windows: a small screen that shows where a window goes, and a button for each place.

use gpui::{
    App, AppContext, ClickEvent, Context, Div, Entity, FontWeight, Role, Stateful, Window, div,
    prelude::*, px, relative,
};

use super::{MainWindow, captures::nothing, running::GAP};
use crate::{
    core::{
        request::Request,
        selection::PointRect,
        settings::{Settings, Switch},
        shortcut::Purpose,
        snap::Place,
    },
    platform::front_window,
    ui::{
        controls::{
            CARD_CORNER, CORNER, Colors, INNER_CORNER, Look, MARK_CORNER, SMALL, Urgency, button,
            callout, dimmed, heading, message, pressable,
        },
        icons,
        outside::Shared,
        permission_field::{Kind, PermissionField},
        settings::Tab,
    },
};

/// The small screen in a card.
const LITTLE: (f32, f32) = (40.0, 26.0);
const CARDS: f32 = 312.0;
/// How high the large one is for its width.
const SHAPE: f32 = 0.625;
/// What a window in the middle has of it.
const MIDDLE: f64 = 0.6;

/// All but the way back, as they are on the page.
const PLACES: [(Place, &str); 10] = [
    (Place::Left, "Left half"),
    (Place::Right, "Right half"),
    (Place::Top, "Top half"),
    (Place::Bottom, "Bottom half"),
    (Place::TopLeft, "Top left"),
    (Place::TopRight, "Top right"),
    (Place::BottomLeft, "Bottom left"),
    (Place::BottomRight, "Bottom right"),
    (Place::Full, "Fill"),
    (Place::Center, "Middle"),
];

/// Asks macOS. Other systems need no permission for it.
pub type Moving = Option<Entity<PermissionField>>;

pub fn moving(outside: &Shared, window: &mut Window, cx: &mut App) -> Moving {
    front_window::needs_permission()
        .then(|| cx.new(|cx| PermissionField::new(outside.clone(), Kind::MoveWindows, window, cx)))
}

fn name(place: Place) -> &'static str {
    let known = PLACES.iter().find(|(one, _)| *one == place);
    known.map_or("Where it was", |(_, name)| name)
}

fn keys(place: Place, settings: &Settings) -> Option<String> {
    let purpose = Purpose::ALL
        .into_iter()
        .find(|one| one.place() == Some(place));
    let keys = settings.active_shortcut(purpose?);
    keys.map(|keys| keys.symbols())
}

/// A window on a screen of the size 1.
fn on_screen(place: Place) -> PointRect {
    const ALL: f64 = 1000.0;
    let all = PointRect {
        x: 0.0,
        y: 0.0,
        width: ALL,
        height: ALL,
    };
    let middle = |x, y| PointRect {
        x,
        y,
        width: MIDDLE,
        height: MIDDLE,
    };
    match place {
        Place::Center => middle((1.0 - MIDDLE) / 2.0, (1.0 - MIDDLE) / 2.0),
        // Anywhere, as windows are.
        Place::Back => middle(0.12, 0.26),
        place => {
            let part = place.part(all);
            PointRect {
                x: part.x / ALL,
                y: part.y / ALL,
                width: part.width / ALL,
                height: part.height / ALL,
            }
        }
    }
}

fn at(place: Place) -> Div {
    let frame = on_screen(place);
    div()
        .absolute()
        .left(relative(frame.x as f32))
        .top(relative(frame.y as f32))
        .w(relative(frame.width as f32))
        .h(relative(frame.height as f32))
}

impl MainWindow {
    /// Shows it on the small screen, before anything moves.
    pub(super) fn see_place(&mut self, place: Option<Place>, cx: &mut Context<Self>) {
        if self.seen_place != place {
            self.seen_place = place;
            cx.notify();
        }
    }

    fn move_window(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, _| hub.place = place);
        self.open(&Request::Snap(place), window, cx);
    }

    pub(super) fn places(&mut self, colors: Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let page = div()
            .id("windows")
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
        if let Some(reason) = hub.outside.tool_problem(Switch::SnapWindows) {
            let title = "Windows can't be moved here";
            return page.child(nothing(icons::SNAP, title, reason.into(), colors));
        }
        let settings = hub.settings.clone();
        let asks = self.moving.as_ref();
        let asks = asks.filter(|moving| moving.read(cx).needs_help());
        let is_off = asks.is_some();
        let permission = asks.cloned().map(|moving| {
            callout(colors)
                .w_full()
                .flex_none()
                .child(div().w_full().child(moving))
        });
        let place = self.seen_place.unwrap_or(hub.place);
        let screen = self.screen(place, is_off, &settings, colors, cx);
        let cards = self.place_cards(is_off, &settings, colors, cx);
        let has_keys = PLACES
            .iter()
            .any(|(place, _)| keys(*place, &settings).is_some());
        let help = match has_keys {
            true => {
                "This moves the window that you used before this one. Your keys do the same in any program, \
                 and pressed again they take it to the next display."
            }
            false => {
                "This moves the window that you used before this one. With keys of your own it is quicker, and \
                 works in any program."
            }
        };
        page.children(permission)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap(px(GAP))
                    .child(screen)
                    .child(cards),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .gap(px(GAP))
                    .child(
                        message("keys-help", help, Urgency::WhenQuiet)
                            .flex_1()
                            .min_w_0()
                            .text_color(colors.quiet),
                    )
                    .child(
                        button("keys", "Choose Keys in Settings…", colors)
                            .px(px(12.0))
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.show_settings(Some(Tab::Shortcuts), window, cx);
                            })),
                    ),
            )
    }

    fn screen(
        &self,
        place: Place,
        is_off: bool,
        settings: &Settings,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Div {
        let dot = || div().size(px(6.0)).rounded_full().bg(colors.line);
        let window = div()
            .size_full()
            .rounded(px(INNER_CORNER))
            .border_1()
            .border_color(colors.focus)
            .bg(colors.list)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .h(px(16.0))
                    .px(px(6.0))
                    .border_b_1()
                    .border_color(colors.line)
                    .children([dot(), dot(), dot()]),
            );
        let back = dimmed(is_off, colors, |colors| {
            let keys = keys(Place::Back, settings);
            button("back", "Put It Back", colors)
                .px(px(12.0))
                .when_some(keys, |back, keys| back.aria_description(keys))
                .when(!is_off, |back| {
                    back.on_click(cx.listener(|this, _, window, cx| {
                        this.move_window(Place::Back, window, cx);
                    }))
                })
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(12.0))
            .child(
                // As high as its width says.
                div().relative().w_full().pt(relative(SHAPE)).child(
                    div()
                        .absolute()
                        .inset_0()
                        .p(px(8.0))
                        .rounded(px(CARD_CORNER))
                        .border_1()
                        .border_color(colors.line)
                        .bg(colors.control)
                        .child(
                            div()
                                .relative()
                                .size_full()
                                .child(at(place).p(px(2.0)).child(window)),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        message("place", name(place), Urgency::WhenQuiet)
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(back),
            )
    }

    fn place_cards(
        &self,
        is_off: bool,
        settings: &Settings,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Div {
        let card = |(place, name): (Place, &'static str)| {
            let keys = keys(place, settings);
            dimmed(is_off, colors, |colors| {
                let little = div()
                    .flex_none()
                    .w(px(LITTLE.0))
                    .h(px(LITTLE.1))
                    .p(px(1.0))
                    .rounded(px(MARK_CORNER))
                    .border_1()
                    .border_color(colors.edge)
                    .child(
                        div().relative().size_full().child(
                            at(place)
                                .p(px(1.0))
                                .child(div().size_full().rounded_sm().bg(colors.focus)),
                        ),
                    );
                pressable(name, name, Look::Card, colors)
                    .role(Role::Button)
                    .when_some(keys.clone(), |card, keys| card.aria_description(keys))
                    .flex_1()
                    .min_w_0()
                    .h(px(48.0))
                    .justify_start()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .rounded(px(CORNER))
                    .child(little)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name))
                            .children(keys.map(|keys| {
                                div()
                                    .text_size(px(SMALL))
                                    .text_color(colors.quiet)
                                    .child(keys)
                            })),
                    )
                    .on_hover(cx.listener(move |this, is_over: &bool, _, cx| {
                        if *is_over {
                            this.see_place(Some(place), cx);
                        } else if this.seen_place == Some(place) {
                            this.see_place(None, cx);
                        }
                    }))
                    .when(!is_off, |card| {
                        card.on_click(cx.listener(move |this, _, window, cx| {
                            this.move_window(place, window, cx);
                        }))
                    })
            })
        };
        let rows: Vec<_> = PLACES
            .chunks(2)
            .map(|row| {
                let cards = row.iter().copied().map(&card).collect::<Vec<_>>();
                div().flex().gap(px(8.0)).children(cards)
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(CARDS))
            .gap(px(8.0))
            .child(heading("Places"))
            .children(rows)
    }
}
