//! Shows the picture, and what the user is doing to it.

use std::sync::Arc;

use gpui::{
    BorderStyle, Bounds, BoxShadow, Context, CursorStyle, Div, DragMoveEvent, ElementInputHandler,
    Entity, ExternalPaths, Hsla, KeyDownEvent, KeyUpEvent, MouseButton, MouseMoveEvent,
    MouseUpEvent, PinchEvent, Pixels, RenderImage, Role, ScrollDelta, ScrollEvent, Stateful,
    Window, canvas, div, fill, outline, prelude::*, px, quad, white,
};
use image::{Frame, RgbaImage};

use super::{Backdrop, Drag, Editor, Grab, Tool, panels::COVERED};
use crate::{
    core::{
        document::{Handle, Item, Shape},
        geometry::{Area, Point, Side, point},
        settings,
    },
    platform::text::SystemText,
    ui::controls::{Colors, shade},
};

const HANDLE: f32 = 10.0;

/// GPUI takes sRGB, like the picture has, but with blue first.
fn to_texture(width: u32, height: u32, rgba: &[u8]) -> Arc<RenderImage> {
    let mut pixels = rgba.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image = RgbaImage::from_raw(width, height, pixels).expect("tiles have four bytes a pixel");
    Arc::new(RenderImage::new([Frame::new(image)]))
}

struct Scene {
    /// The frame, with a hole for the picture.
    backdrop: Option<Arc<RenderImage>>,
    whole: Bounds<Pixels>,
    tiles: Vec<(Bounds<Pixels>, Arc<RenderImage>)>,
    picture: Bounds<Pixels>,
}

impl Editor {
    pub(super) fn canvas(&self, colors: Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let (width, height) = self.document.state().crop.size();
        let count = self.document.state().items.len();
        let selected = match self.styled_item() {
            Some(item) => format!("{} selected", name_of(item)),
            None => "nothing selected".into(),
        };
        let editor = cx.entity();
        div()
            .id("canvas")
            .role(Role::Canvas)
            .aria_label(format!("Picture, {width} by {height} pixels"))
            .aria_description(format!("{count} items, {selected}"))
            .key_context(if self.typing.is_some() {
                "Canvas"
            } else {
                "Canvas Resting"
            })
            .track_focus(&self.focus)
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            // GPUI ignores a drop if a key was the last thing before it, so `listen` takes it.
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    this.dragged_files = event.drag(cx).paths().to_vec();
                }),
            )
            .border_2()
            .border_color(gpui::transparent_black())
            .when(self.was_tabbed_to, |canvas| {
                canvas.focus_visible(|style| style.border_color(colors.focus))
            })
            .cursor(self.cursor())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::mouse_down))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(|this, event: &PinchEvent, _, cx| {
                this.zoom_at(1.0 + event.delta, event.position);
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "space" && this.typing.is_none() {
                    this.holds_space = true;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" && this.holds_space {
                    this.holds_space = false;
                    cx.notify();
                }
            }))
            .child(
                canvas(
                    {
                        let editor = editor.clone();
                        move |place, window, cx| {
                            editor
                                .update(cx, |editor, cx| editor.prepare(place, colors, window, cx))
                        }
                    },
                    move |place, scene, window, cx| {
                        listen(&editor, window);
                        editor.update(cx, |editor, _| editor.paint(&scene, colors, window));
                        let this = editor.read(cx);
                        if this.typing.is_some() {
                            let focus = this.focus.clone();
                            let input = ElementInputHandler::new(place, editor.clone());
                            window.handle_input(&focus, input, cx);
                        }
                    },
                )
                .size_full(),
            )
    }

    fn cursor(&self) -> CursorStyle {
        match (self.drag, self.tool) {
            (Some(Drag::Pan(_)), _) => CursorStyle::ClosedHand,
            _ if self.holds_space => CursorStyle::OpenHand,
            _ if self.is_picking_color => CursorStyle::Crosshair,
            (Some(Drag::Resize(_, handle)), _) => resize_cursor(handle),
            (Some(Drag::CropSide(Side::Left | Side::Right)), _) => CursorStyle::ResizeLeftRight,
            (Some(Drag::CropSide(_)), _) => CursorStyle::ResizeUpDown,
            (Some(Drag::Move(..)), _) => CursorStyle::PointingHand,
            (None, _) if let Some(grab) = self.hover => match grab {
                Grab::Handle(_, handle) => resize_cursor(handle),
                Grab::Whole(_) => CursorStyle::PointingHand,
            },
            (_, Tool::Select | Tool::Frame) => CursorStyle::Arrow,
            (_, Tool::Draw(settings::Tool::Text)) => CursorStyle::IBeam,
            _ => CursorStyle::Crosshair,
        }
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        const LINE: f32 = 20.0;
        let (x, y) = match event.delta {
            ScrollDelta::Pixels(by) => (f32::from(by.x), f32::from(by.y)),
            ScrollDelta::Lines(by) => (by.x * LINE, by.y * LINE),
        };
        if event.modifiers.secondary(cx) {
            self.zoom_at((y / 200.0).exp(), event.position);
        } else {
            let ratio = self.place.get().1;
            self.view.pan_by(x * ratio, y * ratio);
        }
        cx.notify();
    }

    fn zoom_at(&mut self, factor: f32, at: gpui::Point<Pixels>) {
        let (place, ratio) = self.place.get();
        let at = point(
            f32::from(at.x - place.origin.x) * ratio,
            f32::from(at.y - place.origin.y) * ratio,
        );
        self.view.zoom_by(factor, at);
    }

    fn prepare(
        &mut self,
        place: Bounds<Pixels>,
        colors: Colors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Scene {
        let ratio = window.scale_factor();
        if self.place.replace((place, ratio)) != (place, ratio) {
            self.view.set_covered(0.0, COVERED * ratio);
            self.view.set_canvas(
                f32::from(place.size.width) * ratio,
                f32::from(place.size.height) * ratio,
            );
            // The zoom shown in the bar was worked out before this.
            cx.defer_in(window, |_, _, cx| cx.notify());
        }
        let shown = self.tiles.show(
            &self.document,
            self.view.on_canvas(),
            self.view.scale(),
            &SystemText,
            |width, height, rgba| to_texture(width, height, &rgba),
        );
        for old in self.tiles.take_old() {
            // The texture is freed even if this reports that it was never shown.
            let _ = window.drop_image(old);
        }
        let backdrop = self.backdrop(colors, window);
        Scene {
            backdrop,
            whole: self.on_screen(self.shown_area()),
            tiles: shown
                .into_iter()
                .map(|(area, image)| (self.on_screen(area), image))
                .collect(),
            picture: self.on_screen(match self.crop {
                Some(crop) => crop.union(self.document.state().crop),
                None => self.document.state().crop,
            }),
        }
    }

    fn backdrop(&mut self, colors: Colors, window: &mut Window) -> Option<Arc<RenderImage>> {
        const LARGEST: f32 = 2048.0;
        let canvas = gpui::Rgba::from(colors.window);
        let behind = [canvas.r, canvas.g, canvas.b].map(|channel| (channel * 255.0).round() as u8);
        let shown = self.shown_frame().map(|frame| {
            let size = self.document.state().crop.size();
            let (width, height) = frame.around(self.document.state().crop).size();
            // In steps, so that zooming does not draw it again each time.
            let scale = 2f32.powf(self.view.scale().min(1.0).log2().ceil());
            (frame, size, scale.min(LARGEST / width.max(height) as f32))
        });
        let kept = self.backdrop.take_if(|old| {
            shown.is_some_and(|new| new == (old.frame, old.size, old.scale)) && old.behind == behind
        });
        if let Some(old) = self.backdrop.take() {
            let _ = window.drop_image(old.image);
        }
        self.backdrop = kept.or_else(|| {
            let (frame, size, scale) = shown?;
            let (width, height, rgba) = frame.draw(size, scale, behind);
            Some(Backdrop {
                frame,
                size,
                scale,
                behind,
                image: to_texture(width, height, &rgba),
            })
        });
        self.backdrop
            .as_ref()
            .map(|backdrop| backdrop.image.clone())
    }

    /// An area of the picture in the window, on whole device pixels so that neighbors meet.
    fn on_screen(&self, area: Area) -> Bounds<Pixels> {
        let (place, ratio) = self.place.get();
        let (low, high) = area.corners();
        let corner = |at: Point| {
            let at = self.view.to_canvas(at);
            gpui::point(
                place.origin.x + px(at.x.round() / ratio),
                place.origin.y + px(at.y.round() / ratio),
            )
        };
        Bounds::from_corners(corner(low), corner(high))
    }

    fn paint(&self, scene: &Scene, colors: Colors, window: &mut Window) {
        window.paint_drop_shadows(
            scene.whole,
            Default::default(),
            &[BoxShadow {
                color: gpui::black().opacity(0.35),
                offset: gpui::point(px(0.0), px(6.0)),
                blur_radius: px(24.0),
                spread_radius: px(0.0),
                inset: false,
            }],
        );
        // Behind clear parts of the picture.
        window.paint_quad(fill(scene.picture, white()));
        for (bounds, image) in &scene.tiles {
            let painted = window.paint_image(
                *bounds,
                *bounds,
                Default::default(),
                image.clone(),
                0,
                false,
            );
            debug_assert!(painted.is_ok());
        }

        if let Some(image) = &scene.backdrop {
            let painted = window.paint_image(
                scene.whole,
                scene.whole,
                Default::default(),
                image.clone(),
                0,
                false,
            );
            debug_assert!(painted.is_ok());
        }

        let boxed = |(a, b): (Point, Point)| {
            let (a, b) = (self.to_window(a), self.to_window(b));
            Bounds::from_corners(
                gpui::point(a.x.min(b.x), a.y.min(b.y)),
                gpui::point(a.x.max(b.x), a.y.max(b.y)),
            )
        };
        if let Some(typing) = &self.typing {
            if let Some(item) = self.document.item(typing.id) {
                frame(boxed(item.bounds()).dilate(px(4.0)), colors.accent, window);
            }
            for letters in self.selected_letters() {
                window.paint_quad(fill(boxed(letters), colors.accent.opacity(0.35)));
            }
            for letters in self.unfinished_letters() {
                let bounds = boxed(letters);
                let line = Bounds::from_corners(
                    gpui::point(bounds.left(), bounds.bottom() - px(2.0)),
                    bounds.bottom_right(),
                );
                window.paint_quad(fill(line, colors.accent));
            }
            if let Some(caret) = self.caret() {
                let bounds = boxed(caret);
                // One of the sides has no width, so give it one.
                let bounds = Bounds::from_corners(
                    bounds.origin,
                    gpui::point(
                        bounds.right().max(bounds.left() + px(2.0)),
                        bounds.bottom().max(bounds.top() + px(2.0)),
                    ),
                );
                window.paint_quad(fill(bounds.dilate(px(1.0)), colors.on_accent));
                window.paint_quad(fill(bounds, colors.accent));
            }
        } else if let Some(item) = self.selected.and_then(|id| self.document.item(id)) {
            // An outline would hide the line of a rectangle.
            if !matches!(item.shape, Shape::Arrow { .. } | Shape::Rectangle { .. }) {
                frame(boxed(item.bounds()), colors.accent, window);
            }
            for (_, at) in item.handles() {
                self.paint_handle(at, colors, window);
            }
        }
        if self.tool == Tool::Crop {
            self.paint_crop(scene.picture, colors, window);
        }
    }

    fn paint_handle(&self, at: Point, colors: Colors, window: &mut Window) {
        let half = px(HANDLE / 2.0);
        let at = self.to_window(at);
        window.paint_quad(quad(
            Bounds::from_corners(
                gpui::point(at.x - half, at.y - half),
                gpui::point(at.x + half, at.y + half),
            ),
            px(HANDLE / 2.0),
            white(),
            px(2.0),
            colors.accent,
            BorderStyle::Solid,
        ));
    }

    fn paint_crop(&self, picture: Bounds<Pixels>, colors: Colors, window: &mut Window) {
        let Some(area) = self.crop else {
            frame(picture, colors.accent, window);
            return;
        };
        let keep = self.on_screen(area);
        let shaded = [
            (picture.origin, gpui::point(picture.right(), keep.top())),
            (
                gpui::point(picture.left(), keep.bottom()),
                picture.bottom_right(),
            ),
            (gpui::point(picture.left(), keep.top()), keep.bottom_left()),
            (
                keep.top_right(),
                gpui::point(picture.right(), keep.bottom()),
            ),
        ];
        for (from, to) in shaded {
            window.paint_quad(fill(Bounds::from_corners(from, to), shade()));
        }
        frame(keep, colors.accent, window);
        let (low, high) = area.corners();
        for at in corners(low, high) {
            self.paint_handle(at, colors, window);
        }
        if self.proportion.is_none() {
            for side in Side::ALL {
                self.paint_handle(area.middle_of(side), colors, window);
            }
        }
    }
}

fn resize_cursor(handle: Handle) -> CursorStyle {
    match handle {
        Handle::TopLeft | Handle::BottomRight => CursorStyle::ResizeUpLeftDownRight,
        Handle::TopRight | Handle::BottomLeft => CursorStyle::ResizeUpRightDownLeft,
        Handle::Start | Handle::Middle | Handle::End => CursorStyle::PointingHand,
    }
}

fn corners(low: Point, high: Point) -> [Point; 4] {
    [low, point(high.x, low.y), point(low.x, high.y), high]
}

/// A line that shows up on any picture.
fn frame(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    window.paint_quad(outline(
        bounds.dilate(px(1.0)),
        white().opacity(0.9),
        BorderStyle::Solid,
    ));
    window.paint_quad(outline(bounds, color, BorderStyle::Solid));
}

/// Follows a drag even outside the canvas.
fn listen(editor: &Entity<Editor>, window: &mut Window) {
    let this = editor.downgrade();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase.bubble() {
            let _ = this.update(cx, |editor, cx| {
                // The button may have been let go where this window could not see it.
                if event.pressed_button.is_none() && editor.drag.is_some() {
                    editor.mouse_up(cx);
                }
                editor.mouse_move(event, cx);
            });
        }
    });
    let this = editor.downgrade();
    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
        if phase.bubble() {
            let is_dropping = cx.has_active_drag();
            let _ = this.update(cx, |editor, cx| {
                let files = std::mem::take(&mut editor.dragged_files);
                if is_dropping && editor.place.get().0.contains(&event.position) {
                    let at = editor.to_picture(event.position);
                    editor.insert_files(files, Some(at), window, cx);
                }
                editor.mouse_up(cx);
            });
        }
    });
}

fn name_of(item: &Item) -> &'static str {
    match item.shape {
        Shape::Arrow { .. } if item.is_plain_line() => "Line",
        Shape::Pen { .. } => "Pen line",
        Shape::Highlighter { .. } => "Highlighter line",
        Shape::Arrow { .. } => "Arrow",
        Shape::Rectangle { .. } => "Rectangle",
        Shape::Text { .. } => "Text",
        Shape::Hide { .. } => "Hidden area",
        Shape::Ellipse { .. } => "Ellipse",
        Shape::Marker { .. } => "Number",
        Shape::Spotlight { .. } => "Spotlight",
        Shape::Image { .. } => "Image",
    }
}
