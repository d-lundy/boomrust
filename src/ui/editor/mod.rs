//! The editor window: draws on a picture, and copies or saves the result.

mod canvas;
mod field;
pub(super) mod panels;
#[cfg(test)]
mod tests;

mod typing;

use std::{cell::Cell, path::PathBuf, sync::Arc, time::Duration};

use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, MouseButton, MouseDownEvent, MouseMoveEvent,
    PathPromptOptions, Pixels, PromptButton, PromptLevel, RenderImage, ScrollHandle, SharedString,
    Task, UniformListScrollHandle, Window, prelude::*,
};

use self::{
    field::{ColorOf, Field, NumberOf},
    typing::Typing,
};
use super::{
    keys::{
        ActualSize, AddImage, Cancel, CloseWindow, Confirm, CopyPicture, CopyText, Delete,
        Duplicate, Fit, Larger, NextItem, Nudge, PasteImage, Pick, PickColor, PinPicture,
        PreviousItem, Redo, Reorder, ResetPicture, Save, SaveAs, ShowKeys, Smaller, TurnPicture,
        Undo, ZoomIn, ZoomOut,
    },
    outside::Shared,
};
use crate::{
    core::{
        document::{
            Color, Cover, Document, Font, Handle, Item, ItemId, MAX_NUMBER, MIN_MARKER, MIN_TEXT,
            Shape,
        },
        files::{self, Format, Target},
        frame::Frame,
        geometry::{Area, Point, Proportion, Side, point, shaped_drag, shaped_in_middle},
        message::FromWindow,
        picture::Picture,
        render::TextEngine,
        settings::{self, Change, Settings, ToolStyle, color_text},
        style::Part,
        tiles::Tiles,
        view::View,
    },
    platform::text::SystemText,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Draw(settings::Tool),
    Crop,
    /// Sets the background around the picture.
    Frame,
}

impl Tool {
    pub const PEN: Self = Self::Draw(settings::Tool::Pen);
    pub const HIGHLIGHTER: Self = Self::Draw(settings::Tool::Highlighter);
    pub const ARROW: Self = Self::Draw(settings::Tool::Arrow);
    pub const LINE: Self = Self::Draw(settings::Tool::Line);
    pub const RECTANGLE: Self = Self::Draw(settings::Tool::Rectangle);
    pub const TEXT: Self = Self::Draw(settings::Tool::Text);
    pub const HIDE: Self = Self::Draw(settings::Tool::Hide);
    pub const ELLIPSE: Self = Self::Draw(settings::Tool::Ellipse);
    pub const MARKER: Self = Self::Draw(settings::Tool::Marker);
    pub const SPOTLIGHT: Self = Self::Draw(settings::Tool::Spotlight);
}

/// What the mouse is doing while its button is down.
#[derive(Clone, Copy, Debug)]
enum Drag {
    Pan(gpui::Point<Pixels>),
    /// The last part is true once the item has moved.
    Move(ItemId, Point, bool),
    Resize(ItemId, Handle),
    Line(ItemId),
    /// Puts a new marker down. The point is where the pointer was last.
    Place(ItemId, Point),
    /// Draws a shape from the first point to the pointer, which was last at the second.
    Span(ItemId, Point, Point),
    /// Chooses the part to keep. The second part is true when dragging a corner of it, which may
    /// go past the edge.
    Crop(Point, bool),
    CropSide(Side),
    MoveCrop(Point),
    /// Selects letters in the text being typed.
    Letters,
}

/// What a click on an item would take.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    Handle(ItemId, Handle),
    Whole(ItemId),
}

/// The background as the window shows it, and what it was drawn for.
struct Backdrop {
    frame: Frame,
    size: (u32, u32),
    scale: f32,
    behind: Color,
    image: Arc<RenderImage>,
}

struct Status {
    text: SharedString,
    is_error: bool,
    /// Shows a check mark.
    is_done: bool,
    /// Takes a confirmation away again.
    _timer: Option<Task<()>>,
}

/// How many pixels the zoomed view shows across.
const LOUPE: u32 = 13;

/// The pixels around the pointer.
struct Loupe {
    at: gpui::Point<Pixels>,
    pixel: (i32, i32),
    pixels: std::rc::Rc<[u8]>,
}

impl Loupe {
    fn color(&self) -> Color {
        let middle = self.pixels.len() / 2 / 4 * 4;
        [
            self.pixels[middle],
            self.pixels[middle + 1],
            self.pixels[middle + 2],
        ]
    }
}

pub struct Editor {
    outside: Shared,
    settings: Settings,
    document: Document,
    tiles: Tiles<Arc<RenderImage>>,
    view: View,
    backdrop: Option<Backdrop>,
    /// Where the canvas is in the window, and how many device pixels a point has.
    place: Cell<(Bounds<Pixels>, f32)>,
    tool: Tool,
    cover: Cover,
    /// Hides everything around the area instead.
    hides_around: bool,
    /// The shape that a crop keeps, if any.
    proportion: Option<Proportion>,
    /// The color, number or font being typed.
    field: Option<Field>,
    field_focus: FocusHandle,
    fonts_scroll: UniformListScrollHandle,
    /// What the next marker counts, if the user said so.
    next_marker: Option<u32>,
    /// Shows the controls for a background of one's own.
    mixes_background: bool,
    selected: Option<ItemId>,
    drag: Option<Drag>,
    /// Files that are over the window.
    dragged_files: Vec<PathBuf>,
    /// What is under the pointer, for its shape.
    hover: Option<Grab>,
    typing: Option<Typing>,
    /// The next click takes the color under it.
    is_picking_color: bool,
    loupe: Option<Loupe>,
    shows_formats: bool,
    /// The part to keep when the crop is applied.
    crop: Option<Area>,
    status: Option<Status>,
    /// Saving or reading text, one at a time.
    is_saving: bool,
    is_reading_text: bool,
    is_asking_to_close: bool,
    shows_keys: bool,
    holds_space: bool,
    /// The keyboard moved to the picture, so it shows a ring like other controls.
    was_tabbed_to: bool,
    keys_focus: FocusHandle,
    keys_scroll: ScrollHandle,
    focus: FocusHandle,
}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Editor {
    pub fn new(
        picture: Picture,
        outside: Shared,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle().tab_stop(true);
        window.focus(&focus, cx);
        crate::ui::controls::keep_focus(&focus, window, cx);
        let editor = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            editor
                .update(cx, |editor, cx| editor.may_close(window, cx))
                .unwrap_or(true)
        });
        // Another app would get the event that the key went up.
        cx.observe_window_activation(window, |editor, _, cx| {
            editor.holds_space = false;
            cx.notify();
        })
        .detach();
        cx.on_focus(&focus, window, |editor, window, cx| {
            editor.was_tabbed_to = window.last_input_was_keyboard();
            cx.notify();
        })
        .detach();
        let field_focus = cx.focus_handle().tab_stop(true);
        // A click elsewhere ends typing in a field.
        cx.on_blur(&field_focus, window, |editor, _, cx| {
            editor.finish_field(cx);
        })
        .detach();
        let document = Document::new(picture);
        let settings = outside.settings_file().load().settings;
        Self {
            // Ready to draw, because that is why this window was opened.
            tool: Tool::Draw(settings.last_tool),
            settings,
            outside,
            view: View::new(document.state().crop),
            document,
            tiles: Tiles::default(),
            backdrop: None,
            place: Cell::new((Bounds::default(), 1.0)),
            cover: Cover::Solid,
            hides_around: false,
            proportion: None,
            field: None,
            field_focus,
            fonts_scroll: UniformListScrollHandle::new(),
            next_marker: None,
            mixes_background: false,
            selected: None,
            drag: None,
            dragged_files: Vec::new(),
            hover: None,
            typing: None,
            is_picking_color: false,
            loupe: None,
            shows_formats: false,
            crop: None,
            status: None,
            is_saving: false,
            is_reading_text: false,
            is_asking_to_close: false,
            shows_keys: false,
            holds_space: false,
            was_tabbed_to: false,
            keys_focus: cx.focus_handle().tab_stop(true),
            keys_scroll: ScrollHandle::new(),
            focus,
        }
    }

    /// Call after every change of the document.
    fn changed(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.selected
            && self.document.item(id).is_none()
        {
            self.selected = None;
        }
        // Cropping starts with everything, so there are corners to drag.
        let whole = self.document.state().crop;
        self.crop = (self.tool == Tool::Crop).then(|| self.crop.unwrap_or(whole));
        // While dragging, the picture must not move under the pointer.
        if self.crop.is_none() || self.drag.is_none() {
            self.view.set_picture(self.viewed_area());
        }
        self.hover = None;
        cx.notify();
    }

    /// The frame to show. Cropping is easier without it.
    fn shown_frame(&self) -> Option<Frame> {
        self.document
            .state()
            .frame
            .filter(|_| self.tool != Tool::Crop)
    }

    /// The picture with its frame.
    fn shown_area(&self) -> Area {
        let crop = self.document.state().crop;
        self.shown_frame().map_or(crop, |frame| frame.around(crop))
    }

    /// What fits into the window: also space that a crop would add.
    fn viewed_area(&self) -> Area {
        let shown = self.shown_area();
        self.crop.map_or(shown, |crop| crop.union(shown))
    }

    /// Ends whatever is half done, so that the next command sees a finished document.
    fn settle(&mut self, cx: &mut Context<Self>) {
        self.finish_field(cx);
        self.finish_typing(cx);
        if self.drag.take().is_some() {
            self.document.commit();
        }
        self.changed(cx);
    }

    // Tools and their style

    fn pick(&mut self, action: &Pick, window: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        self.tool = action.0;
        self.crop = None;
        self.is_picking_color = false;
        self.mixes_background = false;
        if self.tool != Tool::Select {
            self.selected = None;
        }
        if let Tool::Draw(tool) = self.tool
            && tool != self.settings.last_tool
        {
            let change = Change::LastTool(tool);
            self.settings.apply(&change);
            // Not worth a message: only the next window starts with another tool.
            let _ = self.outside.settings_file().save(&change);
        }
        window.focus(&self.focus, cx);
        self.changed(cx);
    }

    /// The item whose style the panel shows.
    fn styled_item(&self) -> Option<&Arc<Item>> {
        let id = self.typing.as_ref().map(|typing| typing.id);
        self.document.item(id.or(self.selected)?)
    }

    /// The kind of item that the panel sets the style for, if any.
    fn styled_tool(&self) -> Option<settings::Tool> {
        match self.styled_item() {
            Some(item) => tool_of(item),
            None => match self.tool {
                Tool::Draw(tool) => Some(tool),
                Tool::Select | Tool::Crop | Tool::Frame => None,
            },
        }
    }

    fn style(&self) -> Option<ToolStyle> {
        let tool = self.styled_tool()?;
        Some(match self.styled_item() {
            Some(item) => ToolStyle {
                color: item.color,
                size: item.size,
                style: item.style,
            },
            None => self.settings.tool(tool),
        })
    }

    fn styled_cover(&self) -> Cover {
        match self.styled_item().map(|item| &item.shape) {
            Some(Shape::Hide { cover, .. }) => *cover,
            _ => self.cover,
        }
    }

    /// Changes the selected item, and remembers the style for the next one.
    fn set_style(&mut self, style: ToolStyle, cx: &mut Context<Self>) {
        let Some(tool) = self.styled_tool() else {
            return;
        };
        let least = match tool {
            settings::Tool::Text => MIN_TEXT,
            settings::Tool::Marker => MIN_MARKER,
            _ => *settings::SIZES.start(),
        };
        let style = ToolStyle {
            size: style.size.clamp(least, *settings::SIZES.end()),
            ..style
        };
        if let Some(id) = self.styled_item().map(|item| item.id) {
            self.document.update(id, |item| {
                item.color = style.color;
                item.size = style.size;
                item.style = style.style;
                measure(item);
            });
        }
        // Only what changed, because another window may have changed the rest.
        let old = self.settings.tool(tool);
        let color = (old.color != style.color).then_some(Change::Color(tool, style.color));
        let size = (old.size != style.size).then_some(Change::Size(tool, style.size));
        for change in color.into_iter().chain(size) {
            self.settings.apply(&change);
            if let Err(reason) = self.outside.settings_file().save(&change) {
                self.complain(format!("The style could not be remembered: {reason}"), cx);
            }
        }
        self.changed(cx);
    }

    /// Changes one part of how the selected item looks, and remembers it for the next one.
    fn set_part(&mut self, part: Part, cx: &mut Context<Self>) {
        let Some(tool) = self.styled_tool() else {
            return;
        };
        if let Some(id) = self.styled_item().map(|item| item.id) {
            self.document.update(id, |item| item.style.set(part));
        }
        let before = self.settings.tool(tool);
        let change = Change::Style(tool, part);
        self.settings.apply(&change);
        if self.settings.tool(tool) != before
            && let Err(reason) = self.outside.settings_file().save(&change)
        {
            self.complain(format!("The style could not be remembered: {reason}"), cx);
        }
        self.changed(cx);
    }

    /// What Save writes from now on, here and everywhere else.
    fn set_format(&mut self, format: Format, cx: &mut Context<Self>) {
        self.shows_formats = false;
        let change = Change::Format(format);
        self.settings.apply(&change);
        if let Err(reason) = self.outside.settings_file().save(&change) {
            self.complain(format!("The format could not be remembered: {reason}"), cx);
        }
        cx.notify();
    }

    fn set_color(&mut self, color: Color, cx: &mut Context<Self>) {
        if let Some(style) = self.style() {
            self.set_style(ToolStyle { color, ..style }, cx);
        }
    }

    fn set_size(&mut self, size: f32, cx: &mut Context<Self>) {
        if let Some(style) = self.style() {
            self.set_style(ToolStyle { size, ..style }, cx);
        }
    }

    fn font(&self) -> Font {
        match self.styled_item().map(|item| &item.shape) {
            Some(Shape::Text { font, .. }) => font.clone(),
            _ => self.settings.font.clone(),
        }
    }

    /// Changes the selected text, and remembers the font for the next one.
    fn set_font(&mut self, new: Font, cx: &mut Context<Self>) {
        if let Some(id) = self.styled_item().map(|item| item.id) {
            self.document.update(id, |item| {
                if let Shape::Text { font, .. } = &mut item.shape {
                    *font = new.clone();
                }
                measure(item);
            });
        }
        if self.settings.font != new {
            let change = Change::Font(new);
            self.settings.apply(&change);
            if let Err(reason) = self.outside.settings_file().save(&change) {
                self.complain(format!("The font could not be remembered: {reason}"), cx);
            }
        }
        self.changed(cx);
    }

    /// What a field for a number shows.
    fn number(&self, of: NumberOf) -> Option<u32> {
        Some(match of {
            NumberOf::Size => self.style()?.size.round() as u32,
            NumberOf::Opacity => self.style()?.style.opacity.into(),
            NumberOf::Corners => self.style()?.style.corners.into(),
            NumberOf::Marker => match self.styled_item().map(|item| &item.shape) {
                Some(Shape::Marker { number, .. }) => *number,
                _ => self
                    .next_marker
                    .unwrap_or_else(|| self.document.next_number()),
            },
            NumberOf::CropWidth => self.crop?.width(),
            NumberOf::CropHeight => self.crop?.height(),
        })
    }

    /// Numbers that are too small or too large become the closest possible one.
    fn set_number(&mut self, of: NumberOf, new: u32, cx: &mut Context<Self>) {
        match of {
            NumberOf::Size => self.set_size(new as f32, cx),
            NumberOf::Opacity => {
                self.set_part(Part::Opacity(new.try_into().unwrap_or(u8::MAX)), cx);
            }
            NumberOf::Corners => {
                self.set_part(Part::Corners(new.try_into().unwrap_or(u16::MAX)), cx);
            }
            NumberOf::Marker => {
                let new = new.min(MAX_NUMBER);
                match self.styled_item().map(|item| item.id) {
                    Some(id) => self.document.update(id, |item| {
                        if let Shape::Marker { number, .. } = &mut item.shape {
                            *number = new;
                        }
                    }),
                    None => self.next_marker = Some(new),
                }
                self.changed(cx);
            }
            NumberOf::CropWidth | NumberOf::CropHeight => {
                if let Some(now) = self.crop {
                    let whole = self.document.state().crop.union(now);
                    let is_width = of == NumberOf::CropWidth;
                    self.crop = Some(sized(now, is_width, new, self.proportion, whole));
                }
                self.changed(cx);
            }
        }
    }

    fn step_size(&mut self, larger: bool, cx: &mut Context<Self>) {
        const STEPS: [f32; 20] = [
            1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 20.0, 24.0, 32.0, 40.0, 48.0, 64.0, 96.0,
            128.0, 192.0, 256.0, 320.0, 400.0,
        ];
        let Some(now) = self.style().map(|style| style.size) else {
            return;
        };
        let size = if larger {
            STEPS.into_iter().find(|step| *step > now)
        } else {
            STEPS.into_iter().rev().find(|step| *step < now)
        };
        if let Some(size) = size {
            self.set_size(size, cx);
        }
    }

    fn set_cover(&mut self, new: Cover, cx: &mut Context<Self>) {
        self.cover = new;
        if let Some(id) = self.styled_item().map(|item| item.id) {
            self.document.update(id, |item| {
                if let Shape::Hide { cover, .. } = &mut item.shape {
                    *cover = new;
                }
            });
        }
        self.changed(cx);
    }

    fn styled_around(&self) -> bool {
        match self.styled_item().map(|item| &item.shape) {
            Some(Shape::Hide { outside, .. }) => *outside,
            _ => self.hides_around,
        }
    }

    fn set_around(&mut self, new: bool, cx: &mut Context<Self>) {
        self.hides_around = new;
        if let Some(id) = self.styled_item().map(|item| item.id) {
            self.document.update(id, |item| {
                if let Shape::Hide { outside, .. } = &mut item.shape {
                    *outside = new;
                }
            });
        }
        self.changed(cx);
    }

    fn set_proportion(&mut self, new: Option<Proportion>, cx: &mut Context<Self>) {
        self.proportion = new;
        let whole = self.document.state().crop;
        if let Some(shape) = new {
            self.crop = shaped_in_middle(shape, whole);
        }
        self.changed(cx);
    }

    fn set_frame(&mut self, frame: Option<Frame>, cx: &mut Context<Self>) {
        self.settle(cx);
        if !self.document.set_frame(frame) {
            self.complain("With a frame, this picture would be too large to save.", cx);
        }
        self.changed(cx);
        self.view.fit();
    }

    fn pick_color(&mut self, _: &PickColor, _: &mut Window, cx: &mut Context<Self>) {
        self.is_picking_color = !self.is_picking_color;
        self.loupe = None;
        cx.notify();
    }

    /// Shows the pixels around the pointer.
    fn look_closer(&mut self, position: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let at = self.to_picture(position);
        let pixel = (at.x.floor() as i32, at.y.floor() as i32);
        let is_inside =
            self.document.state().crop.contains(at) && self.place.get().0.contains(&position);
        let kept = self.loupe.take();
        if is_inside {
            let pixels = match kept {
                Some(old) if old.pixel == pixel => old.pixels,
                _ => {
                    let around = Area::new(pixel.0, pixel.1, pixel.0 + 1, pixel.1 + 1)
                        .grow(LOUPE as i32 / 2);
                    self.tiles
                        .renderer()
                        .draw(&self.document, around, &SystemText)
                        .into()
                }
            };
            self.loupe = Some(Loupe {
                at: position,
                pixel,
                pixels,
            });
        }
        cx.notify();
    }

    /// Sets the color, or copies it if there is nothing to color.
    fn take_color(&mut self, at: Point, only_copy: bool, cx: &mut Context<Self>) {
        let (x, y) = (at.x.floor() as i32, at.y.floor() as i32);
        let pixel = Area::new(x, y, x.saturating_add(1), y.saturating_add(1));
        self.is_picking_color = false;
        cx.notify();
        if pixel.intersect(self.document.state().crop) != pixel {
            return;
        }
        let drawn = self
            .tiles
            .renderer()
            .draw(&self.document, pixel, &SystemText);
        let color = [drawn[0], drawn[1], drawn[2]];
        if !only_copy && self.styled_tool().is_some_and(has_color) {
            self.set_color(color, cx);
            return;
        }
        let name = color_text(color).to_uppercase();
        match self.outside.copy_text(&name) {
            Ok(()) => self.say(format!("Copied {name}"), cx),
            Err(reason) => self.complain(format!("The color could not be copied: {reason}"), cx),
        }
    }

    // Other pictures on top

    /// Adds a picture around this point, or in the middle, small enough to see all of it.
    fn insert(&mut self, picture: Picture, at: Option<Point>, cx: &mut Context<Self>) {
        const MOST: f32 = 0.8;
        self.settle(cx);
        let whole = self.document.state().crop;
        let (width, height) = picture.size();
        let (width, height) = (width as f32, height as f32);
        let factor = (whole.width() as f32 * MOST / width)
            .min(whole.height() as f32 * MOST / height)
            .min(1.0);
        let (width, height) = ((width * factor).max(1.0), (height * factor).max(1.0));
        let (low, high) = whole.corners();
        let middle = at
            .filter(|at| whole.contains(*at))
            .unwrap_or_else(|| point(f32::midpoint(low.x, high.x), f32::midpoint(low.y, high.y)));
        let from = point(
            (middle.x - width / 2.0).round(),
            (middle.y - height / 2.0).round(),
        );
        let shape = Shape::Image {
            from,
            to: point(from.x + width.round(), from.y + height.round()),
            picture: Arc::new(picture),
            turned: Default::default(),
        };
        self.selected = Some(self.document.add(shape, [0; 3], 1.0));
        self.tool = Tool::Select;
        self.changed(cx);
    }

    fn paste_image(&mut self, _: &PasteImage, _: &mut Window, cx: &mut Context<Self>) {
        if self.field.is_some() {
            return self.paste_in_field(cx);
        }
        match self.outside.paste_picture() {
            Ok(picture) => self.insert(picture, None, cx),
            Err(reason) => self.complain(reason, cx),
        }
    }

    fn add_image(&mut self, _: &AddImage, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Add".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await {
                let _ = this.update_in(cx, |editor, window, cx| {
                    editor.insert_files(paths, None, window, cx);
                });
            }
        })
        .detach();
    }

    fn insert_files(
        &mut self,
        paths: Vec<PathBuf>,
        at: Option<Point>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths {
            let picture = cx
                .background_executor()
                .spawn(async move { files::open(&path) });
            cx.spawn_in(window, async move |this, cx| {
                let picture = picture.await;
                let _ = this.update(cx, |editor, cx| match picture {
                    Ok(picture) => editor.insert(picture, at, cx),
                    Err(reason) => {
                        editor.complain(format!("The picture could not be opened: {reason}"), cx);
                    }
                });
            })
            .detach();
        }
    }

    // The mouse

    fn to_picture(&self, at: gpui::Point<Pixels>) -> Point {
        let (place, ratio) = self.place.get();
        self.view.to_picture(point(
            f32::from(at.x - place.origin.x) * ratio,
            f32::from(at.y - place.origin.y) * ratio,
        ))
    }

    fn to_window(&self, at: Point) -> gpui::Point<Pixels> {
        let (place, ratio) = self.place.get();
        let at = self.view.to_canvas(at);
        gpui::point(
            place.origin.x + gpui::px(at.x / ratio),
            place.origin.y + gpui::px(at.y / ratio),
        )
    }

    /// This many points on the screen, in pixels of the picture.
    fn slack(&self, points: f32) -> f32 {
        points * self.place.get().1 / self.view.scale()
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        if self.drag.is_some() {
            return;
        }
        if event.button == MouseButton::Middle || self.holds_space {
            self.drag = Some(Drag::Pan(event.position));
            return;
        }
        let at = self.to_picture(event.position);
        if self.is_picking_color {
            return self.take_color(at, event.modifiers.alt, cx);
        }
        if self.click_in_typing(at, event, window) {
            self.drag = Some(Drag::Letters);
            cx.notify();
            return;
        }
        let was_typing = self.typing.is_some();
        self.settle(cx);
        match self.tool {
            // The shape just drawn can be adjusted without changing the tool.
            Tool::Draw(tool) if tool != settings::Tool::Text && self.grab(at).is_some() => {
                self.take(self.grab(at), at);
            }
            Tool::Select | Tool::Frame => self.select_at(at, event, window, cx),
            // A click next to a text ends it. The next click starts another one.
            Tool::Draw(settings::Tool::Text) if was_typing => {}
            Tool::Draw(settings::Tool::Text) => {
                let text = self
                    .document
                    .item_at(at, 0.0)
                    .and_then(|id| self.document.item(id))
                    .filter(|item| matches!(item.shape, Shape::Text { .. }))
                    .map(|item| item.id);
                match text {
                    Some(id) => self.edit_text(id, Some(at), window, cx),
                    None => self.start_typing(at, window, cx),
                }
            }
            Tool::Draw(tool) => self.start_drawing(tool, at),
            Tool::Crop => {
                self.drag = Some(match self.crop {
                    Some(area) => match corner_at(area, at, self.slack(8.0)) {
                        Some(opposite) => Drag::Crop(opposite, true),
                        // Moving one side would lose a chosen shape.
                        None if self.proportion.is_none()
                            && let Some(side) = area.side_at(at, self.slack(8.0)) =>
                        {
                            Drag::CropSide(side)
                        }
                        // With everything chosen there is nowhere to move it.
                        None if area.contains(at) && area != self.document.state().crop => {
                            Drag::MoveCrop(at)
                        }
                        None => Drag::Crop(at, false),
                    },
                    None => Drag::Crop(at, false),
                });
            }
        }
        cx.notify();
    }

    fn select_at(
        &mut self,
        at: Point,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let hit = self.document.item_at(at, self.slack(4.0));
        let text = hit
            .and_then(|id| self.document.item(id))
            .filter(|item| matches!(item.shape, Shape::Text { .. }));
        if event.click_count == 2
            && let Some(id) = text.map(|item| item.id)
        {
            self.edit_text(id, Some(at), window, cx);
            return;
        }
        let grab = self.grab(at);
        if grab.is_some() {
            self.tool = Tool::Select;
        }
        self.selected = match grab {
            Some(Grab::Handle(id, _) | Grab::Whole(id)) => Some(id),
            None => None,
        };
        if grab.is_none() {
            self.drag = Some(Drag::Pan(event.position));
        }
        self.take(grab, at);
    }

    fn take(&mut self, grab: Option<Grab>, at: Point) {
        self.drag = Some(match grab {
            Some(Grab::Handle(id, handle)) => Drag::Resize(id, handle),
            Some(Grab::Whole(id)) => Drag::Move(id, at, false),
            None => return,
        });
        self.document.begin();
    }

    /// What a click at this point would take: a handle of the selected item or an item. A
    /// drawing tool takes only the selected item, because a drag elsewhere draws.
    fn grab(&self, at: Point) -> Option<Grab> {
        if let Some(item) = self.selected.and_then(|id| self.document.item(id)) {
            let slack = handle_reach(item, self.slack(8.0), self.slack(2.0));
            let handle = item
                .handles()
                .into_iter()
                .find(|(_, place)| (place.x - at.x).hypot(place.y - at.y) <= slack);
            if let Some((handle, _)) = handle {
                return Some(Grab::Handle(item.id, handle));
            }
        }
        let hit = self.document.item_at(at, self.slack(4.0))?;
        (matches!(self.tool, Tool::Select | Tool::Frame) || self.selected == Some(hit))
            .then_some(Grab::Whole(hit))
    }

    fn start_drawing(&mut self, tool: settings::Tool, at: Point) {
        self.selected = None;
        self.document.begin();
        let (id, is_line) = self.add(tool, at, at);
        self.drag = Some(if tool == settings::Tool::Marker {
            Drag::Place(id, at)
        } else if is_line {
            Drag::Line(id)
        } else {
            Drag::Span(id, at, at)
        });
    }

    /// Adds an item of this kind. The second part is true for freehand lines.
    fn add(&mut self, tool: settings::Tool, from: Point, to: Point) -> (ItemId, bool) {
        let points = || Arc::new(vec![from]);
        let (shape, is_line) = match tool {
            settings::Tool::Pen => (Shape::Pen { points: points() }, true),
            settings::Tool::Highlighter => (Shape::Highlighter { points: points() }, true),
            settings::Tool::Arrow | settings::Tool::Line => (
                Shape::Arrow {
                    from,
                    to,
                    bend: None,
                },
                false,
            ),
            settings::Tool::Rectangle => (Shape::Rectangle { from, to }, false),
            settings::Tool::Ellipse => (Shape::Ellipse { from, to }, false),
            settings::Tool::Marker => (
                Shape::Marker {
                    at: point(f32::midpoint(from.x, to.x), f32::midpoint(from.y, to.y)),
                    number: self
                        .next_marker
                        .take()
                        .unwrap_or_else(|| self.document.next_number()),
                },
                false,
            ),
            settings::Tool::Spotlight => (
                Shape::Spotlight {
                    area: Area::around(from, to),
                },
                false,
            ),
            settings::Tool::Hide => (
                Shape::Hide {
                    area: Area::around(from, to),
                    cover: self.cover,
                    outside: self.hides_around,
                },
                false,
            ),
            settings::Tool::Text => (
                Shape::Text {
                    at: from,
                    text: "".into(),
                    size: (0.0, 0.0),
                    turned: Default::default(),
                    font: self.settings.font.clone(),
                },
                false,
            ),
        };
        let style = self.settings.tool(tool);
        {
            let id = self
                .document
                .add_styled(shape, style.color, style.size, style.style);
            (id, is_line)
        }
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = self.to_picture(event.position);
        let Some(drag) = self.drag else {
            if self.is_picking_color {
                self.look_closer(event.position, cx);
            }
            let can_grab = !matches!(self.tool, Tool::Crop | Tool::TEXT) && !self.is_picking_color;
            let hover = can_grab.then(|| self.grab(at)).flatten();
            // Moving the pointer alone must not draw the window again.
            if hover != self.hover {
                self.hover = hover;
                cx.notify();
            }
            return;
        };
        match drag {
            Drag::Pan(last) => {
                let ratio = self.place.get().1;
                self.view.pan_by(
                    f32::from(event.position.x - last.x) * ratio,
                    f32::from(event.position.y - last.y) * ratio,
                );
                self.drag = Some(Drag::Pan(event.position));
            }
            Drag::Move(id, last, _) => {
                // Whole pixels keep boxes sharp, and match what the arrow keys do.
                let (x, y) = ((at.x - last.x).round(), (at.y - last.y).round());
                if x != 0.0 || y != 0.0 {
                    self.document.update(id, |item| item.move_by(x, y));
                    self.drag = Some(Drag::Move(id, point(last.x + x, last.y + y), true));
                }
            }
            Drag::Resize(id, handle) => {
                self.document.update(id, |item| item.resize(handle, at));
            }
            Drag::Line(id) => self.document.extend_line(id, at),
            Drag::Place(id, last) => {
                let (x, y) = (at.x - last.x, at.y - last.y);
                self.document.update(id, |item| item.move_by(x, y));
                self.drag = Some(Drag::Place(id, at));
            }
            Drag::Span(id, start, _) => {
                let is_arrow = self
                    .document
                    .item(id)
                    .is_some_and(|item| matches!(item.shape, Shape::Arrow { .. }));
                let at = if event.modifiers.shift {
                    straight(start, at, is_arrow)
                } else {
                    at
                };
                self.document.update(id, |item| match &mut item.shape {
                    Shape::Arrow { to, .. }
                    | Shape::Rectangle { to, .. }
                    | Shape::Ellipse { to, .. } => *to = at,
                    Shape::Hide { area, .. } | Shape::Spotlight { area } => {
                        *area = Area::around(start, at)
                    }
                    _ => {}
                });
                self.drag = Some(Drag::Span(id, start, at));
            }
            Drag::Crop(start, may_leave) => {
                let whole = self.document.state().crop;
                let limit = if may_leave {
                    self.document.crop_limit()
                } else {
                    whole
                };
                let square = event.modifiers.shift.then_some((1, 1));
                self.crop = match square.or(self.proportion) {
                    Some(shape) => shaped_drag(shape, start, at, limit),
                    None => {
                        let area = Area::around(start, at).snapped_to(whole, self.slack(6.0));
                        Some(area.intersect(limit))
                    }
                }
                .filter(|area| !area.is_empty());
            }
            Drag::CropSide(side) => {
                let whole = self.document.state().crop;
                let limit = self.document.crop_limit();
                let slack = self.slack(6.0);
                if let Some(area) = &mut self.crop {
                    let new = area.with_side(side, at).snapped_to(whole, slack);
                    *area = new.intersect(limit);
                }
            }
            Drag::MoveCrop(last) => {
                let (x, y) = ((at.x - last.x).round(), (at.y - last.y).round());
                self.move_crop(x as i32, y as i32);
                self.drag = Some(Drag::MoveCrop(point(last.x + x, last.y + y)));
            }
            Drag::Letters => self.drag_in_typing(at),
        }
        self.changed(cx);
    }

    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        match drag {
            Drag::Span(id, start, end) => {
                // A click without a drag draws nothing. It selects what is there.
                self.selected = if (end.x - start.x).hypot(end.y - start.y) < self.slack(3.0) {
                    self.document.cancel();
                    let hit = self.document.item_at(start, self.slack(4.0));
                    if hit.is_some() {
                        self.tool = Tool::Select;
                    }
                    hit
                } else {
                    Some(id)
                };
            }
            Drag::Place(id, _) => self.selected = Some(id),
            // A click on the shape just drawn picks it, like a click on any other.
            Drag::Move(_, _, false) => self.tool = Tool::Select,
            Drag::Resize(id, _) => self.document.update(id, measure),
            _ => {}
        }
        if self.typing.is_none() {
            self.document.commit();
        }
        self.changed(cx);
    }

    fn move_crop(&mut self, x: i32, y: i32) {
        let now = self.document.state().crop;
        if let Some(area) = &mut self.crop {
            let whole = now.union(*area);
            let x = x.clamp(whole.left - area.left, whole.right - area.right);
            let y = y.clamp(whole.top - area.top, whole.bottom - area.bottom);
            *area = Area::new(area.left + x, area.top + y, area.right + x, area.bottom + y);
        }
    }

    // Commands

    fn confirm(&mut self, _: &Confirm, window: &mut Window, cx: &mut Context<Self>) {
        let whole = self.document.state().crop;
        let part = |a: f32, b: f32| {
            point(
                whole.left as f32 + whole.width() as f32 * a,
                whole.top as f32 + whole.height() as f32 * b,
            )
        };
        match self.tool {
            Tool::Crop => {
                if let Some(area) = self.crop.take_if(|area| *area != whole) {
                    self.document.crop(area);
                    self.view.fit();
                    self.tool = Tool::Select;
                }
            }
            Tool::Draw(settings::Tool::Text) => {
                self.start_typing(part(0.4, 0.45), window, cx);
            }
            Tool::Draw(tool) => {
                let (from, to) = (part(0.35, 0.35), part(0.65, 0.65));
                self.document.begin();
                let (id, is_line) = self.add(tool, from, to);
                if is_line {
                    self.document.extend_line(id, part(0.65, 0.35));
                }
                self.document.commit();
                self.tool = Tool::Select;
                self.selected = Some(id);
            }
            Tool::Frame => {
                let frame = match self.document.state().frame {
                    Some(_) => None,
                    None => Some(Frame::default()),
                };
                self.set_frame(frame, cx);
            }
            Tool::Select => {
                let text = self
                    .styled_item()
                    .filter(|item| matches!(item.shape, Shape::Text { .. }));
                if let Some(id) = text.map(|item| item.id) {
                    self.edit_text(id, None, window, cx);
                }
            }
        }
        self.changed(cx);
    }

    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        if self.shows_keys {
            self.shows_keys = false;
        } else if std::mem::take(&mut self.shows_formats) {
            // Only the list closes.
        } else if self.field.take().is_some() {
            // It keeps the color from before.
        } else if self.is_picking_color {
            self.is_picking_color = false;
        } else if self.typing.is_some() {
            self.finish_typing(cx);
        } else if self.drag.take().is_some() {
            self.document.cancel();
        } else if self
            .crop
            .is_some_and(|area| area != self.document.state().crop)
        {
            self.crop = None;
        } else if self.selected.take().is_none() {
            self.tool = Tool::Select;
        }
        window.focus(&self.focus, cx);
        self.changed(cx);
    }

    fn nudge(&mut self, nudge: &Nudge, _: &mut Window, cx: &mut Context<Self>) {
        let (x, y) = (i32::from(nudge.x), i32::from(nudge.y));
        if let Some(area) = self.crop {
            if nudge.resize {
                let whole = self.document.crop_limit();
                if let Some(shape) = self.proportion {
                    self.crop = resized_in_shape(area, x + y, shape, whole).or(self.crop);
                    return self.changed(cx);
                }
                let right = (area.right + x).clamp(area.left + 1, whole.right);
                let bottom = (area.bottom + y).clamp(area.top + 1, whole.bottom);
                self.crop = Some(Area::new(area.left, area.top, right, bottom));
            } else {
                self.move_crop(x, y);
            }
        } else if let Some(id) = self.selected {
            let (x, y) = (x as f32, y as f32);
            self.document.update(id, |item| {
                if nudge.resize {
                    let handle = match item.shape {
                        Shape::Arrow { .. } => Handle::End,
                        _ => Handle::BottomRight,
                    };
                    let place = item.handles().into_iter().find(|(h, _)| *h == handle);
                    if let Some((_, at)) = place {
                        item.resize(handle, point(at.x + x, at.y + y));
                        measure(item);
                    }
                } else {
                    item.move_by(x, y);
                }
            });
        } else {
            // Nothing is selected, so look around.
            self.view.pan_by(x as f32 * -20.0, y as f32 * -20.0);
        }
        self.changed(cx);
    }

    fn step_item(&mut self, forward: bool, cx: &mut Context<Self>) {
        self.settle(cx);
        let items = &self.document.state().items;
        if items.is_empty() {
            return;
        }
        let now = self
            .selected
            .and_then(|id| items.iter().position(|item| item.id == id));
        let next = match (now, forward) {
            (None, true) => 0,
            (None, false) => items.len() - 1,
            (Some(at), true) => (at + 1) % items.len(),
            (Some(at), false) => (at + items.len() - 1) % items.len(),
        };
        self.tool = Tool::Select;
        self.crop = None;
        self.selected = Some(items[next].id);
        cx.notify();
    }

    fn duplicate(&mut self, _: &Duplicate, _: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        if let Some(id) = self.selected {
            self.selected = self.document.duplicate(id);
        }
        self.changed(cx);
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        if let Some(id) = self.selected.take() {
            self.document.delete(id);
        }
        self.changed(cx);
    }

    fn reorder(&mut self, action: &Reorder, _: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        if let Some(id) = self.selected {
            self.document.reorder(id, action.0);
        }
        self.changed(cx);
    }

    fn turn(&mut self, action: &TurnPicture, _: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        self.crop = None;
        self.document.turn(action.0);
        self.changed(cx);
    }

    fn reset(&mut self, _: &ResetPicture, _: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        self.crop = None;
        self.document.reset();
        self.changed(cx);
        self.view.fit();
    }

    fn undo(&mut self, _: &Undo, _: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        self.crop = None;
        self.document.undo();
        self.changed(cx);
    }

    fn redo(&mut self, _: &Redo, _: &mut Window, cx: &mut Context<Self>) {
        self.settle(cx);
        self.crop = None;
        self.document.redo();
        self.changed(cx);
    }

    fn show_keys(&mut self, _: &ShowKeys, window: &mut Window, cx: &mut Context<Self>) {
        self.shows_keys = !self.shows_keys;
        let focus = if self.shows_keys {
            &self.keys_focus
        } else {
            &self.focus
        };
        window.focus(focus, cx);
        cx.notify();
    }

    // Output

    /// Confirms that something is done, unless the user turned that off.
    fn say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        if self.settings.confirmations {
            self.show(text.into(), true, cx);
        } else {
            // The last message is out of date.
            self.status = None;
            cx.notify();
        }
    }

    fn show(&mut self, text: SharedString, is_done: bool, cx: &mut Context<Self>) {
        const SHOWN_FOR: Duration = Duration::from_secs(3);
        let timer = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN_FOR).await;
            let _ = this.update(cx, |editor, cx| {
                editor.status = None;
                cx.notify();
            });
        });
        self.status = Some(Status {
            text,
            is_error: false,
            is_done,
            _timer: Some(timer),
        });
        cx.notify();
    }

    /// Stays until the next message.
    fn complain(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.status = Some(Status {
            text: text.into(),
            is_error: true,
            is_done: false,
            _timer: None,
        });
        cx.notify();
    }

    fn export(&mut self, cx: &mut Context<Self>) -> Picture {
        self.settle(cx);
        self.tiles.renderer().export(&self.document, &SystemText)
    }

    fn copy(&mut self, _: &CopyPicture, _: &mut Window, cx: &mut Context<Self>) {
        let picture = self.export(cx);
        match self.outside.copy_picture(&picture) {
            Ok(()) => {
                self.outside.send(FromWindow::Copied);
                self.document.mark_saved(self.document.state().clone());
                self.say("Copied", cx);
            }
            Err(reason) => self.complain(format!("The picture could not be copied: {reason}"), cx),
        }
    }

    /// Keeps the picture on top of all windows. The editor stays open.
    fn pin(&mut self, _: &PinPicture, _: &mut Window, cx: &mut Context<Self>) {
        let picture = self.export(cx);
        match self.outside.pin(&picture) {
            Ok(()) => self.say("Pinned", cx),
            Err(reason) => self.complain(format!("The picture could not be pinned: {reason}"), cx),
        }
    }

    fn copy_text(&mut self, _: &CopyText, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_reading_text {
            return;
        }
        self.is_reading_text = true;
        let picture = self.export(cx);
        let recognize = self.outside.recognize();
        self.show("Reading the text…".into(), false, cx);
        let result = cx
            .background_executor()
            .spawn(async move { recognize(&picture) });
        cx.spawn_in(window, async move |this, cx| {
            let result = result.await;
            let _ = this.update(cx, |editor, cx| {
                editor.is_reading_text = false;
                match result {
                    Ok(text) if text.trim().is_empty() => {
                        editor.show("No text found".into(), false, cx)
                    }
                    Ok(text) => match editor.outside.copy_text(&text) {
                        Ok(()) => editor.say("Text copied", cx),
                        Err(reason) => {
                            editor.complain(format!("The text could not be copied: {reason}"), cx);
                        }
                    },
                    Err(reason) => {
                        editor.complain(format!("The text could not be read: {reason}"), cx);
                    }
                }
            });
        })
        .detach();
    }

    fn save(&mut self, ask: bool, then_close: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_saving {
            return;
        }
        self.is_saving = true;
        let picture = self.export(cx);
        let state = self.document.state().clone();
        let outside = self.outside.clone();
        // The settings may have changed since this window opened.
        let settings = outside.settings_file().load().settings;
        let time = outside.local_time();
        self.settings.confirmations = settings.confirmations;
        cx.spawn_in(window, async move |this, cx| {
            let target = match &settings.folder {
                Some(folder) if !ask => Some(Target::Folder(folder.clone(), time)),
                // The dialog can run its own event loop, so nothing may be borrowed here.
                _ => outside
                    .ask_where_to_save(
                        &files::name_for(time),
                        settings.format,
                        settings.last_folder.as_deref(),
                    )
                    .await
                    .map(Target::File),
            };
            if let Some(Target::File(path)) = &target {
                outside.settings_file().remember_choice(path, &settings);
            }
            let result = match target {
                Some(target) => {
                    let write = cx.background_executor().spawn(async move {
                        files::save(&picture, &target, settings.format, settings.jpeg_quality)
                    });
                    Some(write.await)
                }
                None => None,
            };
            let _ = this.update_in(cx, |editor, window, cx| {
                editor.is_saving = false;
                match result {
                    Some(Ok(path)) => {
                        editor.outside.send(FromWindow::Saved(path));
                        editor.document.mark_saved(state);
                        editor.say("Saved", cx);
                        if then_close && !editor.document.has_unsaved_changes() {
                            window.remove_window();
                        }
                    }
                    Some(Err(reason)) => {
                        editor.complain(format!("The picture could not be saved: {reason}"), cx);
                    }
                    None => {}
                }
            });
        })
        .detach();
    }

    fn close(&mut self, _: &CloseWindow, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            window.remove_window();
        }
    }

    /// Asks about unsaved changes. Returns true if there are none.
    fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.settle(cx);
        if !self.document.has_unsaved_changes() && !self.is_saving {
            return true;
        }
        if self.is_asking_to_close || self.is_saving {
            return false;
        }
        self.is_asking_to_close = true;
        let answer = window.prompt(
            PromptLevel::Warning,
            "Save your changes?",
            Some("They are lost if you close the window without saving or copying the picture."),
            &[
                PromptButton::ok("Save"),
                PromptButton::new("Don't Save"),
                PromptButton::cancel("Cancel"),
            ],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            let _ = this.update_in(cx, |editor, window, cx| {
                editor.is_asking_to_close = false;
                match answer {
                    Ok(0) => editor.save(false, true, window, cx),
                    Ok(1) => window.remove_window(),
                    _ => {}
                }
            });
        })
        .detach();
        false
    }

    /// Connects the commands to the window.
    fn with_commands(element: gpui::Div, cx: &mut Context<Self>) -> gpui::Div {
        element
            .on_action(cx.listener(Self::pick))
            .on_action(cx.listener(Self::confirm))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::nudge))
            .on_action(cx.listener(Self::duplicate))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::reorder))
            .on_action(cx.listener(Self::turn))
            .on_action(cx.listener(Self::reset))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_action(cx.listener(Self::show_keys))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::pin))
            .on_action(cx.listener(Self::copy_text))
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::pick_color))
            .on_action(cx.listener(Self::paste_image))
            .on_action(cx.listener(Self::add_image))
            .on_action(
                cx.listener(|this, _: &Save, window, cx| this.save(false, false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &SaveAs, window, cx| this.save(true, false, window, cx)),
            )
            .on_action(cx.listener(|this, _: &Larger, _, cx| this.step_size(true, cx)))
            .on_action(cx.listener(|this, _: &Smaller, _, cx| this.step_size(false, cx)))
            .on_action(cx.listener(|this, _: &NextItem, _, cx| this.step_item(true, cx)))
            .on_action(cx.listener(|this, _: &PreviousItem, _, cx| this.step_item(false, cx)))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.view.step(true);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.view.step(false);
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &Fit, _, cx| {
                this.view.fit();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &ActualSize, _, cx| {
                this.view.zoom_to(1.0, this.view.middle());
                cx.notify();
            }))
    }
}

/// Pictures on top have no style.
fn tool_of(item: &Item) -> Option<settings::Tool> {
    Some(match item.shape {
        Shape::Arrow { .. } if item.is_plain_line() => settings::Tool::Line,
        Shape::Pen { .. } => settings::Tool::Pen,
        Shape::Highlighter { .. } => settings::Tool::Highlighter,
        Shape::Arrow { .. } => settings::Tool::Arrow,
        Shape::Rectangle { .. } => settings::Tool::Rectangle,
        Shape::Text { .. } => settings::Tool::Text,
        Shape::Hide { .. } => settings::Tool::Hide,
        Shape::Ellipse { .. } => settings::Tool::Ellipse,
        Shape::Marker { .. } => settings::Tool::Marker,
        Shape::Spotlight { .. } => settings::Tool::Spotlight,
        Shape::Image { .. } => return None,
    })
}

fn has_color(tool: settings::Tool) -> bool {
    tool != settings::Tool::Spotlight
}

/// With Shift, arrows point in one of eight directions, and other shapes are as wide as high.
fn straight(start: Point, at: Point, is_arrow: bool) -> Point {
    let (x, y) = (at.x - start.x, at.y - start.y);
    if is_arrow {
        let step = std::f32::consts::FRAC_PI_4;
        let (sin, cos) = ((y.atan2(x) / step).round() * step).sin_cos();
        let length = x * cos + y * sin;
        point(start.x + length * cos, start.y + length * sin)
    } else {
        let side = x.abs().max(y.abs());
        point(start.x + side.copysign(x), start.y + side.copysign(y))
    }
}

/// Text is as large as its letters, so measure it after each change.
fn measure(item: &mut Item) {
    if let Shape::Text {
        text, size, font, ..
    } = &mut item.shape
    {
        *size = SystemText.measure(text, item.size, font);
    }
}

/// How far from a handle a click still takes it. Less on a small item, so that its middle
/// stays free for moving it.
fn handle_reach(item: &Item, most: f32, least: f32) -> f32 {
    let (low, high) = item.bounds();
    let side = if matches!(item.shape, Shape::Arrow { .. }) {
        // It has a third one in its middle.
        (high.x - low.x).hypot(high.y - low.y) / 2.0
    } else {
        (high.x - low.x).min(high.y - low.y)
    };
    (side / 3.0).clamp(least, most)
}

/// Makes an area larger or smaller by whole steps of its shape.
fn resized_in_shape(area: Area, by: i32, shape: Proportion, whole: Area) -> Option<Area> {
    let (width, height) = area.size();
    let (long, short) = (shape.0.max(shape.1), shape.0.min(shape.1));
    let (across, down) = if height > width {
        (short, long)
    } else {
        (long, short)
    };
    let (low, high) = area.corners();
    let to = point(
        high.x + (by * i32::from(across)) as f32,
        high.y + (by * i32::from(down)) as f32,
    );
    // Smaller than nothing would grow on the other side.
    if to.x <= low.x || to.y <= low.y {
        return None;
    }
    shaped_drag(shape, low, to, whole)
}

/// The area with another width or height. It keeps its place if there is room, and its shape
/// if one was chosen.
fn sized(now: Area, is_width: bool, new: u32, shape: Option<Proportion>, whole: Area) -> Area {
    let (most_wide, most_high) = (whole.width() as f32, whole.height() as f32);
    let new = new.max(1) as f32;
    let (mut width, mut height) = if is_width {
        (new.min(most_wide), now.height() as f32)
    } else {
        (now.width() as f32, new.min(most_high))
    };
    if let Some((a, b)) = shape {
        let (long, short) = (a.max(b) as f32, a.min(b) as f32);
        let ratio = if now.height() > now.width() {
            short / long
        } else {
            long / short
        };
        if is_width {
            height = width / ratio;
        } else {
            width = height * ratio;
        }
        let shrink = (most_wide / width).min(most_high / height).min(1.0);
        (width, height) = (width * shrink, height * shrink);
    }
    let (width, height) = (
        (width.round() as i32).max(1),
        (height.round() as i32).max(1),
    );
    let left = now.left.min(whole.right - width).max(whole.left);
    let top = now.top.min(whole.bottom - height).max(whole.top);
    Area::new(left, top, left + width, top + height)
}

/// If a corner is at this point, returns the opposite one.
fn corner_at(area: Area, at: Point, slack: f32) -> Option<Point> {
    let (low, high) = area.corners();
    [
        (low, high),
        (high, low),
        (point(low.x, high.y), point(high.x, low.y)),
        (point(high.x, low.y), point(low.x, high.y)),
    ]
    .into_iter()
    .find(|(corner, _)| (corner.x - at.x).hypot(corner.y - at.y) <= slack)
    .map(|(_, opposite)| opposite)
}
