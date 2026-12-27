//! What Linux leaves to the program: the shadow of a window, its round corners, the edges that
//! resize it, and its buttons. Some desktops draw all that themselves, and then nothing is done here.
//! macOS and Windows always do.

use gpui::{
    AnyElement, App, Bounds, BoxShadow, CursorStyle, Decorations, Div, HitboxBehavior, MouseButton,
    Pixels, Point, ResizeEdge, Role, Size, Styled, Tiling, Window, WindowButton, black, canvas,
    deferred, div, point, prelude::*, px,
};

use super::{
    controls::{BAR, CARD_CORNER, Colors, TINY_ICON},
    icons,
    keys::CloseWindow,
};

/// Room for the shadow, which also resizes the window.
pub const SHADOW: f32 = 12.0;
/// How wide each button is.
const BUTTON: f32 = 36.0;

/// Which sides touch something, if boomrust draws the frame.
fn own(window: &Window) -> Option<Tiling> {
    match window.window_decorations() {
        Decorations::Client { tiling } => Some(tiling),
        Decorations::Server => None,
    }
}

/// From the top, clockwise.
pub fn shadow(window: &Window) -> [Pixels; 4] {
    let Some(tiling) = own(window) else {
        return [px(0.0); 4];
    };
    let sides = [tiling.top, tiling.right, tiling.bottom, tiling.left];
    sides.map(|is_tiled| px(if is_tiled { 0.0 } else { SHADOW }))
}

/// How wide the window is without its shadow.
pub fn width(window: &Window) -> Pixels {
    let [_, right, _, left] = shadow(window);
    window.viewport_size().width - left - right
}

/// The buttons that the desktop wants on its windows, always in the same order.
fn wanted(window: &Window, cx: &App) -> Vec<WindowButton> {
    if own(window).is_none() {
        return Vec::new();
    }
    let can = window.window_controls();
    let layout = cx.button_layout();
    let is_wanted = |button: &WindowButton| {
        let works = match button {
            WindowButton::Minimize => can.minimize,
            WindowButton::Maximize => can.maximize,
            WindowButton::Close => return true,
        };
        works
            && layout.as_ref().is_none_or(|layout| {
                let mut all = layout.left.iter().chain(&layout.right).flatten();
                all.any(|other| other == button)
            })
    };
    let all = [
        WindowButton::Minimize,
        WindowButton::Maximize,
        WindowButton::Close,
    ];
    all.into_iter().filter(is_wanted).collect()
}

/// How much of the end of the title bar they take.
pub fn taken(window: &Window, cx: &App) -> f32 {
    wanted(window, cx).len() as f32 * BUTTON
}

pub fn buttons(colors: Colors, window: &Window, cx: &App) -> Option<AnyElement> {
    let buttons = wanted(window, cx);
    if buttons.is_empty() {
        return None;
    }
    let color = match window.is_window_active() {
        true => colors.text,
        false => colors.quiet,
    };
    let buttons = buttons.into_iter().map(|button| {
        let (name, shape) = match button {
            WindowButton::Minimize => ("Minimize", icons::MINUS),
            WindowButton::Maximize if window.is_maximized() => ("Restore", icons::DUPLICATE),
            WindowButton::Maximize => ("Maximize", icons::SQUARE),
            WindowButton::Close => ("Close window", icons::CLOSE),
        };
        let sign = div()
            .flex()
            .items_center()
            .justify_center()
            .size(px(24.0))
            .rounded_full()
            .bg(colors.control)
            .child(icons::icon(shape, color).size(px(TINY_ICON)));
        div()
            .id(name)
            .group("window-button")
            .debug_selector(move || name.into())
            .role(Role::Button)
            .aria_label(name)
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .w(px(BUTTON))
            .h_full()
            .child(sign.group_hover("window-button", move |style| style.bg(colors.hover)))
            .on_click(move |_, window, cx| match button {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                // The window may have to ask something first.
                WindowButton::Close => window.dispatch_action(Box::new(CloseWindow), cx),
            })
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

/// Rounds the corners of something that reaches the edges of the window: its left and its right ones.
/// GPUI does not cut off what is inside something round, so all that fill a corner need this.
pub fn round<E: Styled>(element: E, window: &Window, on_left: bool, on_right: bool) -> E {
    let [top, right, bottom, left] = shadow(window);
    let right = if on_right { right } else { px(0.0) };
    let left = if on_left { left } else { px(0.0) };
    let pairs = [(top, left), (top, right), (bottom, right), (bottom, left)];
    let [tl, tr, br, bl] = pairs.map(|(a, b)| match a > px(0.0) && b > px(0.0) {
        true => px(CARD_CORNER),
        false => px(0.0),
    });
    element
        .rounded_tl(tl)
        .rounded_tr(tr)
        .rounded_br(br)
        .rounded_bl(bl)
}

/// Leaves room for the shadow around something that lies over the whole window.
pub fn inside<E: Styled>(element: E, window: &Window) -> E {
    let [top, right, bottom, left] = shadow(window);
    element.pt(top).pr(right).pb(bottom).pl(left)
}

/// It has to fit into `SHADOW`, and to be seen on any background.
fn shade(is_active: bool) -> Vec<BoxShadow> {
    let shadow = |opacity: f32, down: f32, blur: f32| BoxShadow {
        color: black().opacity(opacity),
        offset: point(px(0.0), px(down)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
        inset: false,
    };
    let strength = if is_active { 0.35 } else { 0.2 };
    vec![shadow(strength, 2.0, 8.0), shadow(0.25, 0.0, 2.0)]
}

/// Puts everything around the contents that the desktop doesn't.
pub fn around(contents: Div, colors: Colors, window: &mut Window) -> Div {
    let Some(tiling) = own(window) else {
        return contents;
    };
    window.set_client_inset(px(SHADOW));
    let outline = round(div(), window, true, true)
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .border_1()
        .border_color(colors.line);
    let contents = round(contents, window, true, true)
        .relative()
        .overflow_hidden()
        .cursor(CursorStyle::Arrow)
        .occlude()
        .when(!tiling.is_tiled(), |contents| {
            contents.shadow(shade(window.is_window_active()))
        })
        .child(outline);
    inside(div(), window)
        .size_full()
        .relative()
        .child(
            canvas(
                |area, window, _| window.insert_hitbox(area, HitboxBehavior::Normal),
                |area, hitbox, window, _| {
                    if let Some(edge) = edge_at(window.mouse_position(), area.size) {
                        window.set_cursor_style(cursor(edge), &hitbox);
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        // The pointer changes on its way along the edge.
        .on_mouse_move(|event, window, _| {
            if edge_at(event.position, window.viewport_size()).is_some() {
                window.refresh();
            }
        })
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            if let Some(edge) = edge_at(event.position, window.viewport_size()) {
                window.start_window_resize(edge);
            }
        })
        .child(contents)
}

/// Which edge is there. A corner is a bit longer than the shadow is wide.
fn edge_at(at: Point<Pixels>, all: Size<Pixels>) -> Option<ResizeEdge> {
    let near = |distance: Pixels| (distance < px(SHADOW), distance < px(2.0 * SHADOW));
    let (top, bottom) = (near(at.y), near(all.height - at.y));
    let (left, right) = (near(at.x), near(all.width - at.x));
    if !(top.0 || bottom.0 || left.0 || right.0) {
        return None;
    }
    Some(match (top.1, bottom.1, left.1, right.1) {
        (true, _, true, _) => ResizeEdge::TopLeft,
        (true, _, _, true) => ResizeEdge::TopRight,
        (_, true, true, _) => ResizeEdge::BottomLeft,
        (_, true, _, true) => ResizeEdge::BottomRight,
        _ if top.0 => ResizeEdge::Top,
        _ if bottom.0 => ResizeEdge::Bottom,
        _ if left.0 => ResizeEdge::Left,
        _ => ResizeEdge::Right,
    })
}

fn cursor(edge: ResizeEdge) -> CursorStyle {
    match edge {
        ResizeEdge::Top | ResizeEdge::Bottom => CursorStyle::ResizeUpDown,
        ResizeEdge::Left | ResizeEdge::Right => CursorStyle::ResizeLeftRight,
        ResizeEdge::TopLeft | ResizeEdge::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        ResizeEdge::TopRight | ResizeEdge::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
    }
}

/// For where the window opens, because the shadow is a part of it.
pub fn with_shadow(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    bounds.dilate(px(SHADOW))
}

#[cfg(test)]
mod tests {
    use gpui::size;

    use super::*;

    #[test]
    fn edges_resize_and_the_inside_does_not() {
        let all = size(px(500.0), px(400.0));
        let at = |x, y| edge_at(point(px(x), px(y)), all);
        assert_eq!(at(250.0, 200.0), None);
        assert_eq!(at(20.0, 20.0), None, "a corner is not larger inside");
        assert_eq!(at(1.0, 1.0), Some(ResizeEdge::TopLeft));
        assert_eq!(at(499.0, 380.0), Some(ResizeEdge::BottomRight));
        assert_eq!(at(499.0, 5.0), Some(ResizeEdge::TopRight));
        assert_eq!(at(3.0, 395.0), Some(ResizeEdge::BottomLeft));
        assert_eq!(at(250.0, 2.0), Some(ResizeEdge::Top));
        assert_eq!(at(250.0, 398.0), Some(ResizeEdge::Bottom));
        assert_eq!(at(2.0, 200.0), Some(ResizeEdge::Left));
        assert_eq!(at(498.0, 200.0), Some(ResizeEdge::Right));
    }
}
