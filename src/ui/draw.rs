//! Drawing over everything on the screen. Each display has a see-through window, and all of them show the
//! same drawing.

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui::{
    AnyElement, AnyWindowHandle, App, AsyncApp, Bounds, Context, CursorStyle, Div, Entity,
    FocusHandle, LineCap, LineJoin, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    Path, PathBuilder, PathStyle, Pixels, QuitMode, Role, Stateful, StrokeOptions, WeakEntity,
    Window, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, canvas, div,
    point, prelude::*, px,
};

use super::{
    News,
    controls::{
        Colors, Look, SMALL, button, dimmed, floating, ground, main_button, pressable, tip, toggled,
    },
    editor::panels::{solid, swatch},
    fail, icons,
    keys::{
        CloseWindow, DRAW, Delete, DrawWith, Larger, NextControl, PreviousControl, Smaller, Undo,
        hint, symbols,
    },
    next_news,
};
use crate::{
    core::{
        document::Color,
        drawing::{COLORS, Drawing, Mark, Shape, Tool, WIDTHS},
        geometry::{self, Point},
        message::ToWindow,
        render::readable_on,
    },
    platform,
};

/// Between the bar and the edge of the screen.
const EDGE: f32 = 24.0;

fn describe(tool: Tool) -> (&'static str, &'static str) {
    match tool {
        Tool::Pen => ("Pen", icons::PEN),
        Tool::Arrow => ("Arrow", icons::ARROW),
        Tool::Line => ("Line", icons::LINE),
        Tool::Box => ("Rectangle", icons::RECTANGLE),
        Tool::Number => ("Number", icons::MARKER),
    }
}

/// What all the windows share.
pub struct Board {
    drawing: Drawing,
    tool: Tool,
    color: Color,
    width: f32,
    /// The bar can go out of the way of what is under it.
    is_bar_on_top: bool,
    /// Shows what is needed less often.
    has_more: bool,
}

impl Board {
    pub fn new() -> Self {
        Self {
            drawing: Drawing::default(),
            tool: Tool::default(),
            color: COLORS[0].1,
            width: WIDTHS[1],
            is_bar_on_top: false,
            has_more: false,
        }
    }

    fn step_width(&mut self, by: isize) {
        let now = WIDTHS.iter().position(|width| *width == self.width);
        let next = now.unwrap_or_default().saturating_add_signed(by);
        self.width = WIDTHS[next.min(WIDTHS.len() - 1)];
    }
}

pub struct DrawWindow {
    board: Entity<Board>,
    display: usize,
    focus: FocusHandle,
    /// Whether the button of the mouse went down here and is still held.
    is_drawing: bool,
    /// The paths of what is finished, because making them takes longer than showing them.
    ready: Vec<(Arc<Mark>, Vec<Path>)>,
}

impl DrawWindow {
    pub fn new(
        board: Entity<Board>,
        display: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        super::controls::keep_focus(&focus, window, cx);
        cx.observe(&board, |_, _, cx| cx.notify()).detach();
        // Its size is wrong as soon as there are other displays, and it could cover something for good.
        let displays = displays(cx);
        cx.observe_window_bounds(window, move |_, _, cx| {
            if self::displays(cx) != displays {
                cx.quit();
            }
        })
        .detach();
        Self {
            board,
            display,
            focus,
            is_drawing: false,
            ready: Vec::new(),
        }
    }

    /// Changes something that every window shows.
    fn change(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut Board)) {
        self.board.update(cx, |board, cx| {
            f(board);
            cx.notify();
        });
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.is_drawing = true;
        let (display, at) = (self.display, place(event.position));
        self.change(cx, |board| {
            let (tool, color, width) = (board.tool, board.color, board.width);
            board.drawing.start(display, tool, at, color, width);
        });
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        // Moving the pointer alone must not draw the window again.
        if !self.is_drawing {
            return;
        }
        // The button may have been let go where this window could not see it.
        if event.pressed_button != Some(MouseButton::Left) {
            return self.mouse_up(cx);
        }
        let at = place(event.position);
        // Nothing changes on the other displays.
        self.board.update(cx, |board, _| {
            board.drawing.go_to(at, event.modifiers.shift)
        });
        cx.notify();
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.is_drawing) {
            self.change(cx, |board| board.drawing.finish());
        }
    }

    /// Everything on this display, from bottom to top.
    fn marks(&mut self, cx: &App) -> Vec<gpui::AnyElement> {
        let drawing = &self.board.read(cx).drawing;
        let here = || {
            let marks = drawing.marks().iter();
            marks.filter(|mark| mark.display == self.display)
        };
        let same = here()
            .zip(&self.ready)
            .take_while(|(mark, (ready, _))| Arc::ptr_eq(mark, ready))
            .count();
        self.ready.truncate(same);
        let new = here().skip(same).map(|mark| (mark.clone(), paths(mark)));
        let new: Vec<_> = new.collect();
        self.ready.extend(new);
        let open = drawing.open().filter(|mark| mark.display == self.display);
        let done = self
            .ready
            .iter()
            .map(|(mark, paths)| show(mark, paths.clone()));
        done.chain(open.map(|mark| show(mark, paths(mark))))
            .collect()
    }

    fn color(
        &self,
        which: (&'static str, Color),
        colors: Colors,
        cx: &Context<Self>,
    ) -> AnyElement {
        let (name, color) = which;
        let is_chosen = self.board.read(cx).color == color;
        swatch(name, solid(color), is_chosen, colors)
            .tooltip(tip(name))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.change(cx, |board| board.color = color);
            }))
            .into_any_element()
    }

    /// What is needed less often.
    fn more(&self, colors: Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let board = self.board.read(cx);
        let (width, is_on_top) = (board.width, board.is_bar_on_top);
        let widths = ["Thin", "Medium", "Thick"].into_iter().zip(WIDTHS);
        let widths = widths.map(|(name, one)| {
            let chosen = one == width;
            let ink = match chosen {
                true => colors.on_marked(true).focus,
                false => colors.text,
            };
            pressable(name, name, look(chosen), colors)
                .role(Role::RadioButton)
                .aria_toggled(toggled(chosen))
                .gap(px(8.0))
                .px(px(8.0))
                .text_size(px(SMALL))
                .tooltip(tip(format!("{name}  [ ]")))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |board| board.width = one);
                }))
                .child(div().w(px(18.0)).h(px(one * 0.6)).rounded_full().bg(ink))
                .child(name)
        });
        let other = if is_on_top { TO_BOTTOM } else { TO_TOP };
        let others = COLORS.into_iter().filter(|(name, _)| !is_usual(name));
        let others: Vec<_> = others.map(|one| self.color(one, colors, cx)).collect();
        floating(colors)
            .id("more-drawing")
            .role(Role::Toolbar)
            .aria_label("More for drawing")
            .children(widths)
            .child(between(colors))
            .children(others)
            .child(between(colors))
            .child(
                button("move-bar", other, colors)
                    .text_size(px(SMALL))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.change(cx, |board| board.is_bar_on_top = !board.is_bar_on_top);
                    })),
            )
    }

    fn bar(&self, colors: Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let board = self.board.read(cx);
        let (now, color, has_more) = (board.tool, board.color, board.has_more);
        let (can_undo, has_marks) = (board.drawing.can_undo(), !board.drawing.is_empty());
        let tools = Tool::ALL.map(|tool| {
            let (name, shape) = describe(tool);
            named(name, name, shape, look(tool == now), colors)
                .role(Role::RadioButton)
                .aria_toggled(toggled(tool == now))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.change(cx, |board| board.tool = tool);
                }))
        });
        // The chosen one is always there.
        let shown = COLORS
            .into_iter()
            .filter(|(name, one)| is_usual(name) || (!has_more && *one == color));
        let swatches: Vec<_> = shown.map(|one| self.color(one, colors, cx)).collect();
        let undo = dimmed(!can_undo, colors, |colors| {
            named("Undo", "Undo", icons::UNDO, Look::Bare, colors)
        });
        let clear = dimmed(!has_marks, colors, |colors| {
            named(CLEAR, "Clear", icons::DELETE, Look::Bare, colors)
        });
        let more = named("More", "More", icons::SLIDERS, look(has_more), colors)
            .aria_expanded(has_more)
            .on_click(cx.listener(|this, _, _, cx| {
                this.change(cx, |board| board.has_more = !board.has_more);
            }));
        let done = main_button("done", "Done", colors)
            .gap(px(8.0))
            .mx(px(4.0))
            .tooltip(tip("Ends drawing and takes it away"))
            .child(div().text_size(px(SMALL)).child(symbols("escape")))
            .on_click(|_, window, cx| end(window, cx));
        floating(colors)
            .id("bar")
            .role(Role::Toolbar)
            .aria_label("Draw on Screen")
            .max_w_full()
            // A display on its side can be narrow.
            .flex_wrap()
            .justify_center()
            .children(tools)
            .child(between(colors))
            .children(swatches)
            .child(between(colors))
            .child(undo.on_click(cx.listener(|this, _, _, cx| {
                this.change(cx, |board| board.drawing.undo());
            })))
            .child(clear.on_click(cx.listener(|this, _, _, cx| {
                this.change(cx, |board| board.drawing.clear());
            })))
            .child(more)
            .child(done)
    }
}

/// Whether a color is always in the bar. They are seen on nearly everything.
fn is_usual(color: &str) -> bool {
    ["Red", "Yellow", "Blue", "White"].contains(&color)
}

fn between(colors: Colors) -> Div {
    div()
        .flex_none()
        .w(px(1.0))
        .h(px(24.0))
        .mx(px(8.0))
        .bg(colors.line)
}

/// A button with its name below the icon, so that nobody has to guess.
fn named(
    name: &'static str,
    label: &'static str,
    shape: &'static str,
    look: Look,
    colors: Colors,
) -> Stateful<Div> {
    let color = match look {
        Look::Chosen => colors.on_marked(true).focus,
        _ => colors.text,
    };
    pressable(name, name, look, colors)
        .role(Role::Button)
        .flex_col()
        .gap(px(2.0))
        .min_w(px(56.0))
        .h(px(48.0))
        .px(px(4.0))
        .tooltip(tip(hint(name)))
        .child(icons::icon(shape, color))
        .child(div().text_size(px(SMALL)).child(label))
}

pub const CLEAR: &str = "Clear everything";
const TO_TOP: &str = "Move to the Top";
const TO_BOTTOM: &str = "Move to the Bottom";

fn look(chosen: bool) -> Look {
    if chosen { Look::Chosen } else { Look::Bare }
}

fn place(at: gpui::Point<Pixels>) -> Point {
    geometry::point(at.x.into(), at.y.into())
}

fn to_screen(at: Point) -> gpui::Point<Pixels> {
    point(px(at.x), px(at.y))
}

fn paths(mark: &Mark) -> Vec<Path> {
    let stroke = || {
        PathBuilder::default().with_style(PathStyle::Stroke(StrokeOptions {
            line_width: mark.width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        }))
    };
    let through = |points: &[Point], is_closed: bool| {
        let mut path = stroke();
        let points: Vec<_> = points.iter().copied().map(to_screen).collect();
        path.add_polygon(&points, is_closed);
        path.build().ok()
    };
    let all = match &mark.shape {
        Shape::Pen(points) => vec![pen(points, stroke())],
        Shape::Line(from, to) => vec![through(&[*from, *to], false)],
        Shape::Arrow(from, _) => match mark.tip() {
            Some((end, corners)) => {
                let mut tip = PathBuilder::fill();
                tip.add_polygon(&corners.map(to_screen), true);
                vec![through(&[*from, end], false), tip.build().ok()]
            }
            None => Vec::new(),
        },
        Shape::Box(a, b) => {
            let corners = [*a, geometry::point(b.x, a.y), *b, geometry::point(a.x, b.y)];
            vec![through(&corners, true)]
        }
        Shape::Number(..) => Vec::new(),
    };
    all.into_iter().flatten().collect()
}

/// A smooth line: it goes through the middle between each two points, and bends at the points.
fn pen(points: &[Point], mut path: PathBuilder) -> Option<Path> {
    let (first, last) = (*points.first()?, *points.last()?);
    path.move_to(to_screen(first));
    for pair in points.windows(2).skip(1) {
        let middle = geometry::point(
            f32::midpoint(pair[0].x, pair[1].x),
            f32::midpoint(pair[0].y, pair[1].y),
        );
        path.curve_to(to_screen(middle), to_screen(pair[0]));
    }
    // A line without a length has no ends that could be round.
    let end = match points.len() {
        1 => geometry::point(last.x + 0.1, last.y),
        _ => last,
    };
    path.line_to(to_screen(end));
    path.build().ok()
}

fn show(mark: &Mark, paths: Vec<Path>) -> gpui::AnyElement {
    let color = solid(mark.color);
    let Shape::Number(at, number) = mark.shape else {
        let paint = move |_, (), window: &mut Window, _: &mut App| {
            for path in paths {
                window.paint_path(path, color);
            }
        };
        return canvas(|_, _, _| (), paint)
            .absolute()
            .size_full()
            .into_any_element();
    };
    let radius = mark.radius();
    let text = number.to_string();
    // Three digits still fit.
    let letters = radius * if text.len() > 2 { 0.8 } else { 1.1 };
    div()
        .absolute()
        .left(px(at.x - radius))
        .top(px(at.y - radius))
        .size(px(radius * 2.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(color)
        .text_color(solid(readable_on(mark.color)))
        .text_size(px(letters))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(text)
        .into_any_element()
}

/// The pointer counts for the drawing also where it is over the bar or outside of the window.
fn listen(view: WeakEntity<DrawWindow>, window: &mut Window) {
    let this = view.clone();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase.bubble() {
            let _ = this.update(cx, |this, cx| this.mouse_move(event, cx));
        }
    });
    window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
        if phase.bubble() && event.button == MouseButton::Left {
            let _ = view.update(cx, |this, cx| this.mouse_up(cx));
        }
    });
}

impl Render for DrawWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let marks = self.marks(cx);
        let board = self.board.read(cx);
        let (is_on_top, has_more) = (board.is_bar_on_top, board.has_more);
        let more = has_more.then(|| self.more(colors, cx));
        let view = cx.weak_entity();
        let bar = div()
            .absolute()
            .left_0()
            .right_0()
            .map(|row| match is_on_top {
                true => row.top(px(EDGE)),
                false => row.bottom(px(EDGE)),
            })
            .px(px(EDGE))
            .flex()
            // What opens does not push the bar away from the mouse.
            .map(|all| match is_on_top {
                true => all.flex_col(),
                false => all.flex_col_reverse(),
            })
            .items_center()
            .gap(px(8.0))
            .child(self.bar(colors, cx))
            .children(more);
        ground(colors)
            .id("drawing")
            .key_context(DRAW)
            .track_focus(&self.focus)
            .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
            .on_action(|_: &PreviousControl, window, cx| window.focus_prev(cx))
            .on_action(|_: &CloseWindow, window, cx| end(window, cx))
            .on_action(cx.listener(|this, _: &Undo, _, cx| {
                this.change(cx, |board| board.drawing.undo());
            }))
            .on_action(cx.listener(|this, _: &Delete, _, cx| {
                this.change(cx, |board| board.drawing.clear());
            }))
            .on_action(cx.listener(|this, _: &Larger, _, cx| {
                this.change(cx, |board| board.step_width(1));
            }))
            .on_action(cx.listener(|this, _: &Smaller, _, cx| {
                this.change(cx, |board| board.step_width(-1));
            }))
            .on_action(cx.listener(|this, DrawWith(tool): &DrawWith, _, cx| {
                this.change(cx, |board| board.tool = *tool);
            }))
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, (), window, _| listen(view.clone(), window),
                )
                .absolute()
                .size_full(),
            )
            .children(marks)
            .child(bar)
    }
}

/// All windows go at once, with everything on them.
fn end(window: &mut Window, cx: &mut App) {
    window.remove_window();
    cx.quit();
}

/// Which displays there are, and where.
fn displays(cx: &App) -> Vec<(gpui::DisplayId, Bounds<Pixels>)> {
    let all = cx.displays();
    all.iter().map(|one| (one.id(), one.bounds())).collect()
}

/// Where the windows go. They leave room for the menu bar or the taskbar, so that boomrust's icon can always
/// be clicked.
fn windows(cx: &App) -> Vec<WindowOptions> {
    let options = |display, bounds| WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: false,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        display_id: display,
        window_background: WindowBackgroundAppearance::Transparent,
        ..super::usual_options()
    };
    #[cfg(target_os = "linux")]
    if !platform::system::has_wayland() {
        // For GPUI all displays are one there.
        let areas = platform::drawing::areas().into_iter();
        return areas
            .map(|area| {
                let origin = point(px(area.x as f32), px(area.y as f32));
                let size = gpui::size(px(area.width as f32), px(area.height as f32));
                options(None, Bounds { origin, size })
            })
            .collect();
    }
    let displays = cx.displays();
    displays
        .iter()
        .map(|display| {
            let free = display.visible_bounds();
            // It is above the Dock, which has nothing of boomrust.
            #[cfg(target_os = "macos")]
            let free = {
                let whole = display.bounds().size;
                Bounds {
                    origin: point(px(0.0), free.origin.y),
                    size: gpui::size(whole.width, whole.height - free.origin.y),
                }
            };
            let options = options(Some(display.id()), free);
            #[cfg(target_os = "linux")]
            let options = WindowOptions {
                kind: WindowKind::LayerShell(on_a_layer()),
                // The desktop decides. It knows where its panels are.
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(0.0), px(0.0)),
                    size: gpui::size(px(0.0), px(0.0)),
                })),
                ..options
            };
            options
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn on_a_layer() -> gpui::layer_shell::LayerShellOptions {
    use gpui::layer_shell::{Anchor, KeyboardInteractivity, Layer, LayerShellOptions};
    LayerShellOptions {
        namespace: "boomrust-draw".into(),
        layer: Layer::Overlay,
        anchor: Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
        // Not over the panels.
        exclusive_zone: Some(px(0.0)),
        // Esc has to work without a click.
        keyboard_interactivity: KeyboardInteractivity::Exclusive,
        ..Default::default()
    }
}

/// Opens a window on each display. It ends when boomrust says so, and also when boomrust is gone.
pub fn open(cx: &mut App) {
    let board = cx.new(|_| Board::new());
    super::come_to_front(cx);
    // They may all be gone for a while.
    cx.set_quit_mode(QuitMode::Explicit);
    let is_resting = Rc::new(Cell::new(false));
    let rests = is_resting.clone();
    cx.on_window_closed(move |cx, _| {
        if !rests.get() && cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
    let places = displays(cx);
    cx.spawn(async move |cx| {
        let Some(mut windows) = show_all(&board, cx).await else {
            return;
        };
        #[cfg(debug_assertions)]
        if let Some(first) = windows.first() {
            super::press_keys(*first, cx).await;
        }
        loop {
            let news = cx.background_executor().spawn(async { next_news() });
            match news.await {
                None | Some(News::Message(ToWindow::Close)) => break,
                Some(News::Message(ToWindow::Rest)) => {
                    is_resting.set(true);
                    for window in windows.drain(..) {
                        let _ = window.update(cx, |_, window, _| window.remove_window());
                    }
                }
                Some(News::Message(ToWindow::Resume)) if is_resting.get() => {
                    // What is drawn belongs to the displays from before.
                    if cx.update(|cx| displays(cx)) != places {
                        break;
                    }
                    let Some(again) = show_all(&board, cx).await else {
                        return;
                    };
                    windows = again;
                    is_resting.set(false);
                }
                Some(_) => {}
            }
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// `None` if that is not possible, and then the user knows it already.
async fn show_all(board: &Entity<Board>, cx: &mut AsyncApp) -> Option<Vec<AnyWindowHandle>> {
    let mut open = Vec::new();
    for (at, mut options) in cx.update(|cx| windows(cx)).into_iter().enumerate() {
        // The one with the keyboard. Its keys count for all.
        options.focus = at == 0;
        let board = board.clone();
        #[cfg(windows)]
        let next = platform::first_frame::NextWindow::hide();
        let opening = cx.update(|cx| {
            let build = move |window: &mut Window, cx: &mut App| {
                cx.new(|cx| DrawWindow::new(board, at, window, cx)).into()
            };
            super::open_window(options, Box::new(build), cx)
        });
        match opening.await {
            Ok(window) => open.push(window.into()),
            Err(error) => {
                eprintln!("The window could not be opened: {error}");
                // Some displays with a window and some without would only confuse.
                fail("You can't draw on the screen now", ADVICE, cx);
                return None;
            }
        }
        #[cfg(windows)]
        next.show();
        platform::drawing::settle(platform::main_thread(), at);
    }
    Some(open)
}

const ADVICE: &str = "The window for it could not be opened. Try again.";

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, VisualTestContext};

    use super::*;
    use crate::ui::{
        keys::bind,
        stand_in::{check_controls, keys},
    };

    type Opened<'a> = (Entity<DrawWindow>, Entity<Board>, &'a mut VisualTestContext);

    fn open(cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(bind);
        let board = cx.new(|_| Board::new());
        let shared = board.clone();
        let (view, cx) = cx.add_window_view(|window, cx| DrawWindow::new(shared, 0, window, cx));
        cx.simulate_resize(gpui::size(px(1280.0), px(800.0)));
        cx.run_until_parked();
        (view, board, cx)
    }

    fn drag(cx: &mut VisualTestContext, from: (f32, f32), to: (f32, f32), held: Modifiers) {
        let (from, to) = (point(px(from.0), px(from.1)), point(px(to.0), px(to.1)));
        cx.simulate_mouse_down(from, MouseButton::Left, held);
        cx.simulate_mouse_move(to, MouseButton::Left, held);
        cx.simulate_mouse_up(to, MouseButton::Left, held);
        cx.run_until_parked();
    }

    fn click(cx: &mut VisualTestContext, name: &'static str) {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
        cx.simulate_click(at.center(), Modifiers::none());
        cx.run_until_parked();
    }

    fn shapes(board: &Entity<Board>, cx: &mut VisualTestContext) -> Vec<Shape> {
        board.read_with(cx, |board, _| {
            let marks = board.drawing.marks().iter();
            marks.map(|mark| mark.shape.clone()).collect()
        })
    }

    #[gpui::test]
    fn the_mouse_draws_and_the_keys_choose(cx: &mut TestAppContext) {
        let (_, board, cx) = open(cx);
        let at = geometry::point;
        let none = Modifiers::none();
        drag(cx, (100.0, 100.0), (200.0, 100.0), none);
        keys(cx, "a");
        drag(cx, (100.0, 200.0), (200.0, 250.0), none);
        keys(cx, "l");
        drag(cx, (100.0, 300.0), (200.0, 302.0), Modifiers::shift());
        keys(cx, "r");
        // Also where the bar is, if it started somewhere else.
        drag(cx, (100.0, 400.0), (640.0, 760.0), none);
        keys(cx, "n");
        drag(cx, (300.0, 300.0), (300.0, 300.0), none);
        let drawn = shapes(&board, cx);
        assert_eq!(drawn.len(), 5);
        assert_eq!(
            drawn[0],
            Shape::Pen(vec![at(100.0, 100.0), at(200.0, 100.0)])
        );
        assert_eq!(drawn[1], Shape::Arrow(at(100.0, 200.0), at(200.0, 250.0)));
        assert!(matches!(drawn[2], Shape::Line(_, to) if (to.y - 300.0).abs() < 0.01));
        assert_eq!(drawn[3], Shape::Box(at(100.0, 400.0), at(640.0, 760.0)));
        assert_eq!(drawn[4], Shape::Number(at(300.0, 300.0), 1));
        keys(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-z"
            } else {
                "ctrl-z"
            },
        );
        assert_eq!(shapes(&board, cx).len(), 4);
        keys(cx, "backspace");
        assert!(shapes(&board, cx).is_empty());
        click(cx, "Undo");
        assert_eq!(shapes(&board, cx).len(), 4);
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn the_bar_does_all_of_it_too(cx: &mut TestAppContext) {
        let (view, board, cx) = open(cx);
        check_controls(cx, 13);
        click(cx, "More");
        check_controls(cx, 19);
        for name in ["Number", "Blue", "Thick"] {
            click(cx, name);
        }
        // Clicks on the bar draw nothing.
        assert!(shapes(&board, cx).is_empty());
        drag(cx, (300.0, 300.0), (310.0, 300.0), Modifiers::none());
        board.read_with(cx, |board, _| {
            let mark = &board.drawing.marks()[0];
            assert_eq!((mark.color, mark.width), (COLORS[3].1, WIDTHS[2]));
        });
        let before = cx.debug_bounds("Done").unwrap();
        click(cx, TO_TOP);
        let after = cx.debug_bounds("Done").unwrap();
        assert!(before.top() > px(700.0) && after.bottom() < px(100.0));
        // What is finished keeps its paths.
        view.update(cx, |view, _| assert_eq!(view.ready.len(), 1));
        click(cx, CLEAR);
        view.update(cx, |view, _| assert!(view.ready.is_empty()));
        click(cx, "Done");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn another_display_shows_its_own_marks(cx: &mut TestAppContext) {
        let (view, board, cx) = open(cx);
        board.update(cx, |board, cx| {
            let at = geometry::point(5.0, 5.0);
            board.drawing.start(1, Tool::Number, at, COLORS[0].1, 6.0);
            board.drawing.finish();
            cx.notify();
        });
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(view.ready.is_empty()));
        // But the numbers go on.
        keys(cx, "n");
        drag(cx, (300.0, 300.0), (300.0, 300.0), Modifiers::none());
        assert!(matches!(shapes(&board, cx)[1], Shape::Number(_, 2)));
    }

    #[test]
    fn every_shape_can_be_painted() {
        let (a, b) = (geometry::point(10.0, 10.0), geometry::point(90.0, 40.0));
        for (shape, count) in [
            (Shape::Pen(vec![a]), 1),
            (Shape::Pen(vec![a, b]), 1),
            (Shape::Pen(vec![a, b, a, b]), 1),
            (Shape::Line(a, b), 1),
            (Shape::Arrow(a, b), 2),
            (Shape::Arrow(a, a), 0),
            (Shape::Box(a, b), 1),
            (Shape::Number(a, 1), 0),
        ] {
            let mark = Mark {
                display: 0,
                shape,
                color: [0; 3],
                width: 6.0,
            };
            assert_eq!(paths(&mark).len(), count, "{:?}", mark.shape);
        }
    }
}
