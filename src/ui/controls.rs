//! Colors and the few controls that the windows share.
//!
//! Every control has a role and a name for screen readers, takes part in Tab order, and
//! works with Return and Space.

use std::{rc::Rc, sync::Arc};

use accesskit::{Live, Node};
use boomdesign::Palette;
use gpui::{
    AccessibleAction, AnyElement, App, Background, Canvas, Context, Div, ElementId, FocusHandle,
    FontWeight, Hsla, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, ObjectFit, Render,
    RenderImage, Role, SharedString, Stateful, Toggled, Window, WindowAppearance,
    WindowControlArea, canvas, deferred, div, linear_color_stop, linear_gradient, prelude::*, px,
    rgb, rgba,
};

use crate::core::words;

use super::{
    frame,
    icons::{self, icon},
    keys::{CloseWindow, NextControl, PreviousControl, hint},
};

pub use boomdesign::{
    BAR, BODY, CARD_CORNER, CONTROL, CORNER, HERO, ICON, INNER_CORNER, MARK_CORNER, SMALL,
    STATUS_ICON, TINY_ICON, TITLE,
};

/// Everything the windows are painted with. The values are those of `boomdesign`, and its `design.md` says
/// when to use which.
#[derive(Clone, Copy)]
pub struct Colors {
    pub window: Hsla,
    pub list: Hsla,
    pub raised: Hsla,
    pub line: Hsla,
    pub edge: Hsla,
    pub focus: Hsla,
    pub text: Hsla,
    pub quiet: Hsla,
    pub hint: Hsla,
    pub control: Hsla,
    pub hover: Hsla,
    pub chosen: Hsla,
    pub on_chosen: Hsla,
    pub accent: Hsla,
    pub on_accent: Hsla,
    pub error: Hsla,
    pub danger: Hsla,
    pub good: Hsla,
    pub knob: Hsla,
}

impl From<Palette> for Colors {
    fn from(palette: Palette) -> Self {
        let color = |color: boomdesign::Color| Hsla::from(rgb(color.rgb)).opacity(color.alpha);
        Self {
            window: color(palette.window),
            list: color(palette.list),
            raised: color(palette.raised),
            line: color(palette.line),
            edge: color(palette.edge),
            focus: color(palette.focus),
            text: color(palette.text),
            quiet: color(palette.quiet),
            hint: color(palette.hint),
            control: color(palette.control),
            hover: color(palette.hover),
            chosen: color(palette.chosen),
            on_chosen: color(palette.on_chosen),
            accent: color(palette.accent),
            on_accent: color(palette.on_accent),
            error: color(palette.error),
            danger: color(palette.danger),
            good: color(palette.good),
            knob: color(palette.knob),
        }
    }
}

impl Colors {
    pub fn of(window: &Window) -> Self {
        #[cfg(windows)]
        if let Some(theme) = crate::platform::system::contrast_theme() {
            return Palette::of_theme(theme).into();
        }
        #[cfg(debug_assertions)]
        if std::env::var_os("BOOMRUST_LOOK").is_some_and(|look| look == "contrast") {
            return Palette::of_theme(boomdesign::Theme::AQUATIC).into();
        }
        let is_dark = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        #[cfg(debug_assertions)]
        let is_dark = std::env::var_os("BOOMRUST_LOOK").map_or(is_dark, |look| look == "dark");
        Palette::of(is_dark).into()
    }
}

/// The blue of the app's icon, from top to bottom. What is drawn on it is white.
pub fn brand() -> Background {
    let [from, to] = boomdesign::BRAND.map(rgb);
    linear_gradient(
        180.0,
        linear_color_stop(from, 0.0),
        linear_color_stop(to, 1.0),
    )
}

/// Fills a window, and moves between its controls with Tab.
pub fn root(colors: Colors) -> Div {
    ground(colors)
        .bg(colors.window)
        .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
        .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
}

/// A button that goes away takes the focus with it, and no key would work after that. `home` gets it then.
pub fn keep_focus<V: 'static>(home: &FocusHandle, window: &mut Window, cx: &mut Context<V>) {
    let home = home.clone();
    cx.on_focus_lost(window, move |_, window, cx| window.focus(&home, cx))
        .detach();
}

/// What has the size of a window, with the usual text.
pub fn ground(colors: Colors) -> Div {
    div()
        .size_full()
        .text_color(colors.text)
        .text_size(px(BODY))
        .map(|root| {
            // GPUI has its own idea of the usual font there, which few computers have.
            #[cfg(target_os = "linux")]
            let root = root.font_family(crate::platform::text::usual());
            root
        })
}

/// How a button is filled.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Plain,
    /// Only visible while the pointer is on it.
    Bare,
    /// A choice that is on, among others that are `Bare`.
    Chosen,
    /// Shows something that can be typed.
    Field,
    /// The main action.
    Strong,
}

/// A plain button. Add `on_click` and maybe `tooltip`.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    colors: Colors,
) -> Stateful<Div> {
    labelled(id, label.into(), Look::Plain, colors).role(Role::Button)
}

/// A square button with an icon. The tooltip has to say what it does.
pub fn icon_button(
    id: impl Into<ElementId>,
    shape: &'static str,
    name: &'static str,
    look: Look,
    colors: Colors,
) -> Stateful<Div> {
    let color = if look == Look::Chosen {
        colors.focus
    } else {
        colors.text
    };
    pressable(id, name, look, colors)
        .role(Role::Button)
        .size(px(CONTROL))
        .tooltip(tip(hint(name)))
        .child(icon(shape, color))
}

/// The main action of a window.
pub fn main_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    colors: Colors,
) -> Stateful<Div> {
    labelled(id, label.into(), Look::Strong, colors).role(Role::Button)
}

type Choose = Rc<dyn Fn(&(), &mut Window, &mut App)>;

/// One of several, in `choices`.
pub struct Choice {
    label: SharedString,
    /// For screen readers.
    name: SharedString,
    is_on: bool,
    choose: Choose,
}

impl Choice {
    pub fn new(
        label: impl Into<SharedString>,
        name: impl Into<SharedString>,
        is_on: bool,
        choose: impl Fn(&(), &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            label: label.into(),
            name: name.into(),
            is_on,
            choose: Rc::new(choose),
        }
    }
}

/// A few choices of which one is on. As usual, Tab goes to the group and the arrow keys go
/// through it.
pub fn choices(name: &'static str, all: Vec<Choice>, colors: Colors) -> Stateful<Div> {
    let count = all.len();
    let at = all.iter().position(|choice| choice.is_on).unwrap_or(0);
    // The group has the focus, so it also says what is on.
    let label = match all.get(at) {
        Some(now) => format!("{name}: {}", now.name),
        None => name.into(),
    };
    let chooses: Vec<_> = all.iter().map(|choice| choice.choose.clone()).collect();
    div()
        .id(name)
        .debug_selector(move || name.into())
        .role(Role::RadioGroup)
        .aria_label(label)
        .focusable()
        // As usual on macOS, a click leaves the focus where it is, so typing goes on.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .tab_stop(true)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            let to = match event.keystroke.key.as_str() {
                "left" | "up" => at + count - 1,
                "right" | "down" => at + 1,
                _ => return,
            };
            cx.stop_propagation();
            if let Some(choose) = chooses.get(to % count.max(1)) {
                choose(&(), window, cx);
            }
        })
        .flex()
        .flex_none()
        .items_center()
        .h(px(CONTROL))
        .p(px(1.0))
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(move |style| style.border_color(colors.focus))
        .rounded(px(CORNER))
        .bg(colors.control)
        .children(all.into_iter().enumerate().map(|(index, choice)| {
            let (name, choose) = (choice.name, choice.choose);
            div()
                .id(name.clone())
                .debug_selector({
                    let name = name.clone();
                    move || name.to_string()
                })
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_toggled(toggled(choice.is_on))
                .aria_position_in_set(index + 1)
                .aria_size_of_set(count)
                .flex()
                .items_center()
                .justify_center()
                .h(px(CONTROL - 6.0))
                .px(px(12.0))
                .rounded(px(INNER_CORNER))
                .map(|shown| match choice.is_on {
                    true => shown
                        .bg(colors.chosen)
                        .text_color(colors.on_chosen)
                        .shadow_sm()
                        .font_weight(FontWeight::MEDIUM),
                    false => shown
                        .text_color(colors.quiet)
                        .hover(move |style| style.text_color(colors.text)),
                })
                .on_click(move |_, window, cx| choose(&(), window, cx))
                .child(choice.label)
        }))
}

/// Keys as they look on a keyboard.
pub fn keycaps(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    colors: Colors,
) -> Stateful<Div> {
    let text = text.into();
    let keys = words::split_keys(&text);
    div()
        .id(id)
        .map(|keys| spoken(keys, text))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.0))
        .children(keys.into_iter().map(|key| {
            div()
                .min_w(px(24.0))
                .h(px(24.0))
                .px(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(INNER_CORNER))
                .border_1()
                .border_color(colors.line)
                .bg(colors.raised)
                .text_size(px(SMALL))
                .font_weight(FontWeight::MEDIUM)
                .child(key)
        }))
}

fn labelled(
    id: impl Into<ElementId>,
    label: SharedString,
    look: Look,
    colors: Colors,
) -> Stateful<Div> {
    pressable(id, label.clone(), look, colors)
        .px(px(12.0))
        .child(label)
}

/// A row with a label on the left and a switch on the right.
pub fn switch(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    note: Option<&'static str>,
    on: bool,
    colors: Colors,
) -> Stateful<Div> {
    switch_with(id, label, note, None, on, colors)
}

/// The same, with something more before the switch itself.
pub fn switch_with(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    note: Option<&'static str>,
    beside: Option<AnyElement>,
    on: bool,
    colors: Colors,
) -> Stateful<Div> {
    let label = label.into();
    div()
        .id(id)
        .debug_selector({
            let label = label.clone();
            move || format!("switch {label}")
        })
        .role(Role::Switch)
        .aria_label(label.clone())
        .aria_toggled(toggled(on))
        .focusable()
        // As usual on macOS, a click leaves the focus where it is, so typing goes on.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .tab_stop(true)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .rounded(px(CORNER))
        // The border shows the focus, and is not part of the row's width.
        .px(px(6.0))
        .mx(px(-8.0))
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(|style| style.border_color(colors.focus))
        .child(labels(label, note, colors).flex_1())
        .children(beside)
        .child(
            div()
                .flex_none()
                .w(px(36.0))
                .h(px(20.0))
                .p(px(2.0))
                .rounded_full()
                .flex()
                .when(on, |track| track.bg(colors.accent).justify_end())
                .when(!on, |track| track.bg(colors.edge))
                .child(div().size(px(16.0)).rounded_full().bg(colors.knob)),
        )
}

/// An option with a check mark. `name` is for screen readers.
pub fn check(name: &'static str, label: &'static str, on: bool, colors: Colors) -> Stateful<Div> {
    let mark = div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(16.0))
        .rounded(px(MARK_CORNER))
        .map(|mark| match on {
            true => mark
                .bg(colors.accent)
                .child(icon(icons::CHECK, colors.on_accent).size(px(TINY_ICON))),
            false => mark.bg(colors.list).border_1().border_color(colors.edge),
        });
    pressable(name, name, Look::Bare, colors)
        .role(Role::Switch)
        .aria_toggled(toggled(on))
        .px(px(6.0))
        .gap(px(6.0))
        .child(mark)
        .child(label)
}

/// What a row is about, with a quiet line of explanation.
pub fn labels(label: SharedString, note: Option<&'static str>, colors: Colors) -> Div {
    div().min_w_0().child(label).children(note.map(|note| {
        div()
            .text_size(px(SMALL))
            .text_color(colors.quiet)
            .child(note)
    }))
}

/// A setting that is not possible here, with the reason in place of its switch.
pub fn unavailable(name: &'static str, reason: &'static str, colors: Colors) -> Stateful<Div> {
    labels(name.into(), Some(reason), colors)
        .id(name)
        .map(|labels| spoken(labels, format!("{name}. {reason}")))
}

/// A picture, as large as its place allows. GPUI's `img` could also load files, and would bring code for
/// every format of pictures that there is.
pub fn image(image: Arc<RenderImage>, fit: ObjectFit) -> Canvas<()> {
    let paint = move |bounds, (), window: &mut Window, _: &mut App| {
        let place = fit.get_bounds(bounds, image.size(0));
        let painted = window.paint_image(bounds, place, Default::default(), image, 0, false);
        debug_assert!(painted.is_ok());
    };
    canvas(|_, _, _| (), paint).size_full()
}

/// A panel that floats above the picture.
pub fn floating(colors: Colors) -> Div {
    div()
        .occlude()
        .flex()
        .items_center()
        .gap(px(2.0))
        .p(px(4.0))
        .rounded(px(CARD_CORNER))
        .border_1()
        .border_color(colors.line)
        .bg(colors.raised)
        .shadow_lg()
}

/// What all buttons share.
pub fn pressable(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    look: Look,
    colors: Colors,
) -> Stateful<Div> {
    let (fill, hover, text) = match look {
        Look::Plain => (colors.control, colors.hover, colors.text),
        Look::Bare => (gpui::transparent_black(), colors.hover, colors.text),
        Look::Chosen => (colors.control, colors.hover, colors.text),
        Look::Field => (colors.list, colors.list, colors.text),
        Look::Strong => (colors.accent, colors.accent.opacity(0.85), colors.on_accent),
    };
    // The ring has to differ from the fill.
    let ring = if look == Look::Strong {
        colors.text
    } else {
        colors.focus
    };
    let name = name.into();
    div()
        .id(id)
        .debug_selector({
            let name = name.clone();
            move || name.to_string()
        })
        .aria_label(name)
        .focusable()
        // As usual on macOS, a click leaves the focus where it is, so typing goes on.
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .tab_stop(true)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(px(CONTROL))
        .rounded(px(CORNER))
        .map(|button| match look {
            Look::Field => button.border_1().border_color(colors.edge),
            _ => button.border_2().border_color(gpui::transparent_black()),
        })
        .when(matches!(look, Look::Plain | Look::Strong), |button| {
            button.font_weight(FontWeight::MEDIUM)
        })
        .bg(fill)
        .text_color(text)
        .hover(|style| style.bg(hover))
        .focus_visible(|style| style.border_color(ring))
}

/// Shows that a button does nothing right now.
pub fn dimmed(button: Stateful<Div>, dim: bool) -> Stateful<Div> {
    button.when(dim, |button| {
        button.opacity(0.4).aria_description("Not available now")
    })
}

pub fn toggled(on: bool) -> Toggled {
    if on { Toggled::True } else { Toggled::False }
}

/// The title bar of a window that draws its own. Moves the window.
pub fn title_bar() -> Div {
    if cfg!(windows) {
        // Windows also knows what a double and a right click mean. Controls on it use `occlude`.
        let bar = div().relative().flex().flex_none().items_center();
        return bar.window_control_area(WindowControlArea::Drag);
    }
    div().relative().flex().flex_none().items_center().child(
        div().absolute().inset_0().on_mouse_down(
            MouseButton::Left,
            |event: &MouseDownEvent, window, _| {
                if event.click_count == 2 {
                    if cfg!(target_os = "linux") {
                        window.zoom_window();
                    } else {
                        window.titlebar_double_click();
                    }
                } else {
                    window.start_window_move();
                }
            },
        ),
    )
}

/// How much of the bar's end the buttons of the window take.
pub fn window_buttons_width(window: &Window, cx: &App) -> f32 {
    if cfg!(windows) {
        3.0 * WINDOW_BUTTON
    } else {
        frame::taken(window, cx)
    }
}

const WINDOW_BUTTON: f32 = 46.0;
/// The size of the system's signs on its own windows.
const WINDOW_SIGN: f32 = 10.0;

/// The buttons that minimize, maximize and close, above everything else in the window. Windows does
/// what they are for, and shows its choice of layouts at the one in the middle. macOS brings its own.
pub fn window_buttons(colors: Colors, window: &Window, cx: &App) -> Option<AnyElement> {
    if !cfg!(windows) {
        return frame::buttons(colors, window, cx);
    }
    let (sign, name) = match window.is_maximized() {
        true => ("\u{e923}", "Restore"),
        false => ("\u{e922}", "Maximize"),
    };
    let color = match window.is_window_active() {
        true => colors.text,
        false => colors.quiet,
    };
    let buttons = [
        ("\u{e921}", "Minimize", WindowControlArea::Min),
        (sign, name, WindowControlArea::Max),
        ("\u{e8bb}", "Close window", WindowControlArea::Close),
    ];
    let buttons = buttons.map(|(sign, name, area)| {
        let is_close = area == WindowControlArea::Close;
        div()
            .id(name)
            .debug_selector(move || name.into())
            .role(Role::Button)
            .aria_label(name)
            .occlude()
            .window_control_area(area)
            // Windows does this for the mouse, but tools for accessibility press the button itself.
            .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
                press_window_button(area, window, cx);
            })
            .flex()
            .items_center()
            .justify_center()
            .w(px(WINDOW_BUTTON))
            .h_full()
            .text_color(color)
            // Windows 10 and 11 both have this font.
            .font_family("Segoe MDL2 Assets")
            .text_size(px(WINDOW_SIGN))
            .hover(move |style| match is_close {
                true => style.bg(colors.danger).text_color(colors.on_accent),
                false => style.bg(colors.hover),
            })
            .child(sign)
    });
    let buttons = div()
        .absolute()
        .top_0()
        .right_0()
        .h(px(BAR))
        .flex()
        .children(buttons);
    Some(deferred(buttons).with_priority(3).into_any_element())
}

fn press_window_button(area: WindowControlArea, window: &mut Window, cx: &mut App) {
    match area {
        WindowControlArea::Min => window.minimize_window(),
        #[cfg(windows)]
        WindowControlArea::Max if window.is_maximized() => {
            crate::platform::dialog::restore_window();
        }
        WindowControlArea::Max => window.zoom_window(),
        // The window may have to ask something first.
        _ => window.dispatch_action(Box::new(CloseWindow), cx),
    }
}

/// A card of rows with a line between them. Each row is a section of a `Page` of its own, so that
/// the page can scroll to it.
pub fn rows(rows: Vec<AnyElement>, colors: Colors) -> impl Iterator<Item = Div> {
    let last = rows.len().saturating_sub(1);
    rows.into_iter().enumerate().map(move |(index, row)| {
        div()
            .min_h(px(48.0))
            .px(px(16.0))
            .py(px(8.0))
            .flex()
            .flex_col()
            .justify_center()
            .bg(colors.raised)
            .border_color(colors.line)
            .border_x_1()
            .border_t_1()
            .when(index == 0, |row| row.rounded_t(px(CARD_CORNER)))
            .when(index == last, |row| {
                row.rounded_b(px(CARD_CORNER)).border_b_1()
            })
            .child(row)
    })
}

/// Something that needs the user, and what to do about it.
pub fn callout(colors: Colors) -> Div {
    div()
        .p(px(16.0))
        .rounded(px(CARD_CORNER))
        .bg(colors.control)
        .flex()
        .flex_col()
        .items_start()
        .gap(px(8.0))
}

pub fn alert(text: String, colors: Colors) -> Div {
    div()
        .pb(px(12.0))
        .child(message("problem", text, Urgency::AtOnce).text_color(colors.error))
}

/// A label on the left and controls on the right.
pub fn setting(
    label: &'static str,
    note: Option<&'static str>,
    control: impl IntoElement,
    colors: Colors,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.0))
        .child(labels(label.into(), note, colors))
        .child(control)
}

pub fn heading(text: &'static str) -> Stateful<Div> {
    div()
        .id(text)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(text)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

/// Text that a screen reader can read.
pub fn words(id: impl Into<ElementId>, text: impl Into<SharedString>) -> Stateful<Div> {
    let text = text.into();
    div()
        .id(id)
        .debug_selector({
            let text = text.clone();
            move || text_name(&text)
        })
        .map(|words| spoken(words, text.clone()))
        .child(text)
}

/// Makes a text of something that is no control. For texts, Windows and Linux read the value and not the
/// label.
pub fn spoken(element: Stateful<Div>, text: impl Into<SharedString>) -> Stateful<Div> {
    element.role(Role::Label).aria_value(text)
}

/// Says which row of a list is marked. The keyboard stays in the search field, so no screen reader would
/// tell it by itself.
pub fn says_marked(list: Stateful<Div>, marked: Option<impl Into<SharedString>>) -> Stateful<Div> {
    let Some(marked) = marked.map(Into::<SharedString>::into) else {
        return list;
    };
    list.a11y_synthetic_children(move |builder| {
        let mut node = Node::new(Role::Label);
        node.set_value(marked.to_string());
        node.set_live(Live::Polite);
        builder.push_child(builder.synthetic_node_id("marked"), node);
        #[cfg(test)]
        ANNOUNCED.with_borrow_mut(|all| all.push((marked.to_string(), Urgency::WhenQuiet)));
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Urgency {
    /// After what is being read now.
    WhenQuiet,
    /// Something went wrong.
    AtOnce,
}

/// Text that is read aloud when it appears or changes, wherever the user is in the window.
pub fn message(
    id: impl Into<ElementId>,
    text: impl Into<SharedString>,
    urgency: Urgency,
) -> Stateful<Div> {
    let text = text.into();
    words(id, text.clone()).a11y_synthetic_children(move |builder| {
        builder.parent_node().set_live(match urgency {
            Urgency::WhenQuiet => Live::Polite,
            Urgency::AtOnce => Live::Assertive,
        });
        #[cfg(test)]
        ANNOUNCED.with_borrow_mut(|all| all.push((text.to_string(), urgency)));
    })
}

#[cfg(test)]
thread_local! {
    /// Each message, once for each time that its window was drawn.
    pub static ANNOUNCED: std::cell::RefCell<Vec<(String, Urgency)>> = Default::default();
}

/// How tests find a text.
pub fn text_name(text: &str) -> String {
    format!("text: {text}")
}

struct Tip(SharedString);

impl Render for Tip {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        // `hint` puts two spaces before the keys.
        let (name, keys) = self.0.split_once("  ").unwrap_or((&self.0, ""));
        div()
            .flex()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(4.0))
            .rounded(px(INNER_CORNER))
            .bg(colors.raised)
            .border_1()
            .border_color(colors.line)
            .shadow_sm()
            .text_size(px(SMALL))
            .text_color(colors.text)
            .child(name.to_owned())
            .when(!keys.is_empty(), |tip| {
                tip.child(div().text_color(colors.quiet).child(keys.to_owned()))
            })
    }
}

pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text = text.into();
    move |_, cx| cx.new(|_| Tip(text.clone())).into()
}

/// Behind a panel that has to be closed first.
pub fn shade() -> gpui::Rgba {
    rgba(0x00000066)
}

#[cfg(test)]
mod tests {
    use super::Colors;
    use boomdesign::{Palette, Theme};
    use gpui::{Hsla, Rgba};

    fn over(top: Hsla, below: Hsla) -> Rgba {
        let (top, below) = (Rgba::from(top), Rgba::from(below));
        let mix = |t: f32, b: f32| t * top.a + b * (1.0 - top.a);
        Rgba {
            r: mix(top.r, below.r),
            g: mix(top.g, below.g),
            b: mix(top.b, below.b),
            a: 1.0,
        }
    }

    fn contrast(one: Rgba, other: Rgba) -> f32 {
        let light = |c: Rgba| {
            let part = |c: f32| match c <= 0.04045 {
                true => c / 12.92,
                false => ((c + 0.055) / 1.055).powf(2.4),
            };
            0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b) + 0.05
        };
        let (one, other) = (light(one), light(other));
        one.max(other) / one.min(other)
    }

    /// As WCAG AA asks: 4.5 for text, 3 for what shows where something is.
    #[test]
    fn everything_can_be_seen() {
        let themes = [Theme::AQUATIC, Theme::DESERT, Theme::DUSK, Theme::NIGHT_SKY];
        let looks = [Palette::of(false), Palette::of(true)].into_iter();
        let looks = looks.chain(themes.map(Palette::of_theme)).map(Colors::from);
        for (number, c) in (1..).zip(looks) {
            let nothing = gpui::transparent_black();
            for below in [c.window, c.list, c.raised] {
                let on = |top: Hsla, fill: Hsla| contrast(over(top, top), over(fill, below));
                for fill in [nothing, c.control, c.hover] {
                    for (name, color, least) in [
                        ("text", c.text, 4.5),
                        ("quiet", c.quiet, 4.5),
                        ("focus", c.focus, 3.0),
                    ] {
                        let seen = on(color, fill);
                        assert!(seen >= least, "{name}, look {number}, {seen}");
                    }
                }
                for (name, color, least) in [
                    ("hint", c.hint, 4.5),
                    ("error", c.error, 4.5),
                    ("good", c.good, 3.0),
                    ("edge", c.edge, 3.0),
                ] {
                    let seen = on(color, nothing);
                    assert!(seen >= least, "{name}, look {number}, {seen}");
                }
            }
            for (top, below, least) in [
                // Also the keys on the main button.
                (c.on_accent, c.accent, 4.5),
                (c.on_chosen, c.chosen, 4.5),
                (c.knob, c.edge, 3.0),
                (c.knob, c.accent, 3.0),
                (c.on_accent, c.danger, 4.5),
            ] {
                let seen = contrast(over(top, top), over(below, below));
                assert!(seen >= least, "look {number}, {seen}");
            }
        }
    }

    /// New sizes have to come from the scheme. `scene.rs` is a small picture, so it has its own.
    #[test]
    fn sizes_come_from_the_scheme() {
        const SOURCES: [&str; 10] = [
            include_str!("controls.rs"),
            include_str!("editor/canvas.rs"),
            include_str!("editor/field.rs"),
            include_str!("editor/panels.rs"),
            include_str!("page.rs"),
            include_str!("permission_field.rs"),
            include_str!("settings.rs"),
            include_str!("shortcut_field.rs"),
            include_str!("tools.rs"),
            include_str!("welcome.rs"),
        ];
        // Without this test itself.
        let sources = SOURCES.map(|source| source.split("mod tests {").next().unwrap());
        for source in sources {
            let numbers = |what: &'static str| {
                let after = source.split(what).skip(1);
                after.filter_map(|part| part.split(')').next()?.parse::<f32>().ok())
            };
            for what in [".text_size(px(", ".rounded(px("] {
                let sizes: Vec<_> = numbers(what).collect();
                assert!(sizes.is_empty(), "{what}{sizes:?}");
            }
            for what in [
                ".gap(px(",
                ".gap_x(px(",
                ".gap_y(px(",
                ".p(px(",
                ".px(px(",
                ".py(px(",
                ".pt(px(",
                ".pb(px(",
                ".pl(px(",
                ".pr(px(",
                ".mt(px(",
                ".mb(px(",
                ".ml(px(",
                ".mr(px(",
            ] {
                for size in numbers(what) {
                    assert!(boomdesign::SPACES.contains(&size), "{what}{size}");
                }
            }
        }
    }
}
