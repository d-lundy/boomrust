//! Everything around the picture: undo, zoom and output in the title bar, a dock that floats
//! above the canvas with the tools and the chosen tool's options, and a small bar next to the
//! selected item.

use gpui::{
    Action, AnyElement, Bounds, Context, Div, FontWeight, KeyDownEvent, Pixels, Role, SharedString,
    Stateful, Window, div, linear_color_stop, linear_gradient, point, prelude::*, px,
};

use super::{ColorOf, Editor, LOUPE, NumberOf, Tool, has_color};
use crate::{
    core::{
        document::{Color, Cover, Order},
        files::Format,
        frame::{BACKGROUNDS, Background, Frame, Padding},
        geometry::{Proportion, Turn},
        settings::{self, color_text},
        style::{Dash, Heads, Part},
        words as names,
    },
    ui::{
        controls::{
            BAR, BODY, CARD_CORNER, CONTROL, Choice, Colors, HERO, INNER_CORNER, Look, SMALL,
            STATUS_ICON, TINY_ICON, TITLE, Urgency, button, check, choices, dimmed, floating,
            heading, icon_button, main_button, message, pressable, root, spoken, tip, title_bar,
            toggled, window_buttons, window_buttons_width, words,
        },
        frame, icons,
        keys::{
            ActualSize, AddImage, COMMANDS, Command, Confirm, CopyPicture, CopyText, Delete,
            Duplicate, Fit, NextControl, PATTERNS, Pick, PickColor, PinPicture, PreviousControl,
            Redo, Reorder, ResetPicture, Save, SaveAs, ShowKeys, TurnPicture, Undo, ZoomIn,
            ZoomOut, hint, pattern, symbols,
        },
        motion::{fade, rise},
    },
};

/// The names are those of the commands.
const TOOLS: [(Tool, &str, &str); 13] = [
    (Tool::Select, "Select and move", icons::SELECT),
    (Tool::ARROW, "Arrow", icons::ARROW),
    (Tool::LINE, "Line", icons::LINE),
    (Tool::RECTANGLE, "Rectangle", icons::RECTANGLE),
    (Tool::ELLIPSE, "Ellipse", icons::ELLIPSE),
    (Tool::TEXT, "Text", icons::TEXT),
    (Tool::PEN, "Pen", icons::PEN),
    (Tool::HIGHLIGHTER, "Highlighter", icons::HIGHLIGHTER),
    (Tool::MARKER, "Number", icons::MARKER),
    (Tool::SPOTLIGHT, "Spotlight", icons::SPOTLIGHT),
    (Tool::HIDE, "Hide", icons::HIDE),
    (Tool::Crop, "Crop and rotate", icons::CROP),
    (Tool::Frame, "Frame", icons::FRAME),
];

const TURNS: [(Turn, &str, &str); 4] = [
    (Turn::Left, "Rotate left", icons::TURN_LEFT),
    (Turn::Right, "Rotate right", icons::TURN_RIGHT),
    (
        Turn::FlipHorizontal,
        "Flip left to right",
        icons::FLIP_ACROSS,
    ),
    (Turn::FlipVertical, "Flip top to bottom", icons::FLIP_DOWN),
];

const SWATCHES: [(&str, Color); 10] = [
    ("Red", [255, 59, 48]),
    ("Orange", [255, 149, 0]),
    ("Yellow", [255, 204, 0]),
    ("Green", [52, 199, 89]),
    ("Blue", [0, 122, 255]),
    ("Purple", [175, 82, 222]),
    ("Pink", [255, 45, 85]),
    ("Black", [0, 0, 0]),
    ("Gray", [142, 142, 147]),
    ("White", [255, 255, 255]),
];

const COVERS: [(Cover, &str); 3] = [
    (Cover::Solid, "Solid box"),
    (Cover::Blur, "Blur"),
    (Cover::Pixelate, "Pixels"),
];

const PROPORTIONS: [(Option<Proportion>, &str, &str); 5] = [
    (None, "Any shape", "Free"),
    (Some((1, 1)), "Square", "1:1"),
    (Some((4, 3)), "4 to 3", "4:3"),
    (Some((3, 2)), "3 to 2", "3:2"),
    (Some((16, 9)), "16 to 9", "16:9"),
];

/// The sizes to click. The keys `[` and `]` reach more.
fn sizes(tool: settings::Tool) -> (&'static str, [f32; 4]) {
    match tool {
        settings::Tool::Text => ("Text size", [16.0, 24.0, 32.0, 48.0]),
        settings::Tool::Highlighter => ("Line width", [12.0, 24.0, 40.0, 64.0]),
        settings::Tool::Hide => ("Strength", [4.0, 8.0, 16.0, 32.0]),
        settings::Tool::Marker => ("Number size", [24.0, 36.0, 48.0, 72.0]),
        _ => ("Line width", [2.0, 4.0, 8.0, 16.0]),
    }
}

/// The bar next to the selected item.
const ITEM_BAR: (f32, f32) = (144.0, 42.0);
/// Space between a floating panel and the edge of the canvas.
const EDGE: Pixels = px(12.0);
/// The three buttons of the window.
const TRAFFIC_LIGHTS: f32 = if cfg!(target_os = "macos") {
    86.0
} else {
    12.0
};
/// The zoom in the title bar, and each of its two buttons.
const ZOOM: f32 = 94.0;
const ZOOM_STEP: f32 = 24.0;
/// boomrust's mark, with 4 on both sides.
const MARK: f32 = 32.0;
/// What the title bar keeps free at its end.
fn bar_end(window: &Window, cx: &gpui::App) -> f32 {
    match window_buttons_width(window, cx) {
        0.0 => 16.0,
        buttons => buttons + 8.0,
    }
}
/// Between the picture's size and the controls next to it.
const SIZE_GAP: f32 = 12.0;
/// How high a row of options in the dock is.
const STRIP: f32 = 40.0;
/// How much of the bottom of the canvas the dock covers, with two rows of options.
pub const COVERED: f32 = 152.0;

/// What the title bar has room for besides its controls. Later ones go first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Room {
    Controls,
    /// boomrust's mark.
    Mark,
    /// The picture's size.
    Size,
    /// The keys on "Save" and "Copy".
    Keys,
}

/// How wide a text in a control is.
fn text_width(text: SharedString, size: f32, weight: FontWeight, window: &Window) -> f32 {
    let mut style = window.text_style();
    style.font_weight = weight;
    let run = style.to_run(text.len());
    let line = window
        .text_system()
        .shape_line(text, px(size), &[run], None);
    f32::from(line.width()).ceil()
}

/// Runs a command as if its key was pressed.
fn runs(action: impl Action + Clone) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) {
    move |_, window, cx| window.dispatch_action(Box::new(action.clone()), cx)
}

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        crate::platform::graphics::tidy_soon();
        let colors = Colors::of(window);
        // Another control would get the event that the key went up.
        self.holds_space &= self.focus.is_focused(window);
        window.set_window_edited(self.document.has_unsaved_changes());
        // GPUI can put the question below the editor, so keys would come here from there.
        let is_asking = window.has_active_prompt();
        let element = match is_asking {
            true => root(colors),
            false => Self::with_typing(Self::with_commands(root(colors), cx), cx),
        };
        let element = element
            .key_context(if is_asking {
                "Asking"
            } else if self.shows_keys {
                // No key may change the picture behind the panel.
                "Keys"
            } else if self.field.is_some() {
                // Letters belong to the field.
                "Editor"
            } else if self.typing.is_some() {
                "Editor Typing"
            } else {
                "Editor Idle"
            })
            .flex()
            .flex_col()
            .child(self.top(colors, window, cx))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.canvas(colors, cx))
                    .children(self.item_bar(colors))
                    .children(self.loupe(colors))
                    .child(
                        // One panel, so that the options clearly belong to the tool below.
                        centered().bottom(EDGE).child(
                            floating(colors)
                                .flex_col()
                                .p_0()
                                .gap_0()
                                .children(self.font_list(colors, cx))
                                .children(self.background_options(colors, cx))
                                .children(self.item_options(colors, cx))
                                .children(self.options(colors, cx))
                                .child(self.dock(colors)),
                        ),
                    )
                    .children(
                        self.toast(colors)
                            .map(|toast| centered().top(EDGE).child(rise(toast, "toast", -14.0))),
                    ),
            )
            .children(self.formats(colors, cx))
            .when(self.shows_keys, |element| {
                element.child(fade(self.keys(colors, window, cx), "keys-fade"))
            })
            .children(window_buttons(colors, window, cx));
        frame::around(element, colors, window)
    }
}

impl Editor {
    /// Finds what fits next to the controls, by the width of the texts as they are now.
    fn room(&self, size: &SharedString, window: &Window, cx: &gpui::App) -> Room {
        const GAP: f32 = 4.0;
        const PADDING: f32 = 2.0 * (12.0 + 2.0);
        let label = |text: &'static str| {
            PADDING + text_width(text.into(), BODY, FontWeight::MEDIUM, window)
        };
        let key = |name| {
            let keys = keys_text(name).unwrap_or_default();
            8.0 + text_width(keys, SMALL, FontWeight::MEDIUM, window)
        };
        let normal = FontWeight::NORMAL;
        let format = text_width(self.settings.format.name().into(), BODY, normal, window);
        // Undo and redo, then the zoom with 8 before it.
        let left = 2.0 * (CONTROL + GAP) + 8.0 + ZOOM;
        // Three icons, "Save" with 4 before it, and the format with its arrow.
        let mut right = 3.0 * (CONTROL + GAP) + 4.0 + label("Save") + GAP;
        right += 2.0 * (6.0 + 2.0) + format + 4.0 + TINY_ICON + GAP + label("Copy");
        if self.settings.folder.is_some() {
            right += label("Save As…") + GAP;
        }
        let mut needed = TRAFFIC_LIGHTS + left + right + bar_end(window, cx);
        let steps = [
            (Room::Mark, MARK + GAP),
            (
                Room::Size,
                text_width(size.clone(), BODY, normal, window) + 2.0 * SIZE_GAP,
            ),
            (Room::Keys, key("Save") + key("Copy picture")),
        ];
        let available = f32::from(frame::width(window));
        let mut room = Room::Controls;
        for (step, width) in steps {
            needed += width;
            if needed > available {
                break;
            }
            room = step;
        }
        room
    }

    /// The title bar. The three buttons of the window are on its left.
    fn top(&self, colors: Colors, window: &Window, cx: &mut Context<Self>) -> Div {
        let step = |shape, name, works: bool| {
            dimmed(!works, colors, |colors| {
                icon_button(name, shape, name, Look::Bare, colors)
            })
        };
        let (width, height) = self.shown_area().size();
        let size = SharedString::from(format!("{width} × {height}"));
        let room = self.room(&size, window, cx);
        // Both sides are equally wide if they can be, so the size is in the middle.
        let side = || div().flex().flex_1().items_center();
        // The controls must not move the window.
        let controls = || {
            div()
                .occlude()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
        };
        title_bar()
            .h(px(BAR))
            .pl(px(TRAFFIC_LIGHTS))
            .pr(px(bar_end(window, cx)))
            .child(
                side().child(
                    controls()
                        // Says whose window this is, next to the ones of other apps.
                        .children((room >= Room::Mark).then(|| {
                            div()
                                .id("boomrust")
                                .debug_selector(|| "boomrust".into())
                                .role(Role::Image)
                                .aria_label("boomrust")
                                .flex()
                                .flex_none()
                                .items_center()
                                .justify_center()
                                .size(px(24.0))
                                .ml(px(4.0))
                                .mr(px(4.0))
                                .rounded(px(INNER_CORNER))
                                .bg(colors.brand().0)
                                .child(icons::icon(icons::BOOMRUST, colors.brand().1))
                        }))
                        .child(
                            step(icons::UNDO, "Undo", self.document.can_undo())
                                .on_click(runs(Undo)),
                        )
                        .child(
                            step(icons::REDO, "Redo", self.document.can_redo())
                                .on_click(runs(Redo)),
                        )
                        .child(self.zoom(colors).ml(px(8.0))),
                ),
            )
            .children((room >= Room::Size).then(|| {
                words("dimensions", size)
                    .debug_selector(|| "dimensions".into())
                    .flex_none()
                    .px(px(SIZE_GAP))
                    .text_color(colors.quiet)
            }))
            .child(
                side().justify_end().child(
                    controls()
                        .child(
                            icon_button("keys", icons::HELP, "Show all keys", Look::Bare, colors)
                                .on_click(runs(ShowKeys)),
                        )
                        .child(
                            icon_button(
                                "copy-text",
                                icons::READ_TEXT,
                                "Copy text in the picture",
                                Look::Bare,
                                colors,
                            )
                            .on_click(runs(CopyText)),
                        )
                        .child(
                            icon_button("pin", icons::PIN, "Pin on top", Look::Bare, colors)
                                .on_click(runs(PinPicture)),
                        )
                        .child(
                            button("save", "Save", colors)
                                .gap(px(8.0))
                                .ml(px(4.0))
                                .when(room >= Room::Keys, |button| {
                                    button.child(key_of("Save").text_color(colors.quiet))
                                })
                                .tooltip(tip(hint("Save")))
                                .on_click(runs(Save)),
                        )
                        .child(self.format_menu(colors, cx))
                        // Without a folder, saving always asks.
                        .when(self.settings.folder.is_some(), |buttons| {
                            buttons.child(
                                button("save-as", "Save As…", colors)
                                    .tooltip(tip(hint("Save as")))
                                    .on_click(runs(SaveAs)),
                            )
                        })
                        .child(
                            main_button("copy", "Copy", colors)
                                .gap(px(8.0))
                                // Not paler than the name: that would be hard to read.
                                .when(room >= Room::Keys, |button| {
                                    button.child(key_of("Copy picture"))
                                })
                                .tooltip(tip(hint("Copy picture")))
                                .on_click(runs(CopyPicture)),
                        ),
                ),
            )
    }

    /// What Save writes, and a list to change it.
    fn format_menu(&self, colors: Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let format = self.settings.format.name();
        pressable("format", "Format", Look::Bare, colors)
            .role(Role::Button)
            .aria_expanded(self.shows_formats)
            .aria_description(format)
            .px(px(6.0))
            .gap(px(4.0))
            .tooltip(tip("Format to save in"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.shows_formats = !this.shows_formats;
                cx.notify();
            }))
            .child(format)
            .child(icons::icon(icons::CHEVRON, colors.quiet).size(px(TINY_ICON)))
    }

    fn formats(&self, colors: Colors, cx: &mut Context<Self>) -> Option<Div> {
        if !self.shows_formats {
            return None;
        }
        let choices = [
            (Format::Png, "Exact, for text and windows"),
            (Format::Jpeg, "Small, for photos"),
            (Format::WebP, "Exact and smaller, not for every app"),
        ]
        .map(|(format, about)| {
            let chosen = self.settings.format == format;
            pressable(format.name(), format.name(), look(chosen), colors)
                .role(Role::RadioButton)
                .aria_toggled(toggled(chosen))
                .aria_description(about)
                .w_full()
                .h(px(28.0))
                .px(px(6.0))
                .gap(px(8.0))
                .justify_start()
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.set_format(format, cx);
                    window.focus(&this.focus, cx);
                }))
                .child(div().w(px(42.0)).child(format.name()))
                .child(
                    div()
                        .text_color(colors.on_marked(chosen).quiet)
                        .child(about),
                )
        });
        let list = floating(colors)
            .flex_col()
            .gap_0()
            .id("formats")
            .role(Role::RadioGroup)
            .aria_label("Format to save in")
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.shows_formats = false;
                cx.notify();
            }))
            .children(choices);
        Some(
            div()
                .absolute()
                .top(px(BAR - 2.0))
                .right(px(16.0))
                .child(rise(list, "formats-rise", -6.0)),
        )
    }

    fn dock(&self, colors: Colors) -> Stateful<Div> {
        let mut buttons: Vec<AnyElement> = Vec::new();
        for (tool, name, shape) in TOOLS {
            let chosen = self.tool == tool;
            // Tools that add something, and those for the picture as a whole.
            if matches!(tool, Tool::ARROW | Tool::Crop) {
                buttons.push(
                    div()
                        .w(px(1.0))
                        .h(px(20.0))
                        .mx(px(4.0))
                        .bg(colors.line)
                        .into_any_element(),
                );
            }
            if tool == Tool::Crop {
                buttons.push(
                    icon_button(
                        "add-image",
                        icons::IMAGE,
                        "Add an image",
                        Look::Bare,
                        colors,
                    )
                    .on_click(runs(AddImage))
                    .into_any_element(),
                );
            }
            buttons.push(
                icon_button(name, shape, name, look(chosen), colors)
                    .role(Role::RadioButton)
                    .aria_toggled(toggled(chosen))
                    .on_click(runs(Pick(tool)))
                    .into_any_element(),
            );
        }
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(4.0))
            .id("tools")
            .role(Role::RadioGroup)
            .aria_label("Tools")
            .children(buttons)
    }

    /// What can be set for the chosen tool or the selected item.
    fn options(&self, colors: Colors, cx: &mut Context<Self>) -> Option<Div> {
        let row = strip(colors);
        if self.is_picking_color {
            return Some(row.child(advice(
                format!(
                    "Click a color in the picture to use it. {} click copies it.",
                    names::OPTION
                ),
                colors,
            )));
        }
        match self.tool {
            Tool::Crop => return Some(row.children(self.crop_options(colors, cx))),
            Tool::Frame => return Some(row.children(self.frame_options(colors, cx))),
            _ => {}
        }
        let (tool, style) = (self.styled_tool()?, self.style()?);
        if !has_color(tool) {
            let text = "Drag over what matters. The rest gets darker.";
            return Some(row.child(advice(text, colors)));
        }
        let cover = (tool == settings::Tool::Hide).then(|| self.styled_cover());
        Some(
            row.children(cover.map(|cover| self.cover_options(cover, colors, cx)))
                .when(cover.is_none_or(|cover| cover == Cover::Solid), |row| {
                    row.child(color_options(style.color, colors, cx))
                        .child(self.color_field(ColorOf::Item, style.color, colors, cx))
                })
                .when(cover != Some(Cover::Solid), |row| {
                    row.child(
                        size_options(tool, style.size, colors, cx).child(self.number_field(
                            NumberOf::Size,
                            colors,
                            cx,
                        )),
                    )
                })
                .when(cover.is_some_and(|cover| cover != Cover::Solid), |row| {
                    row.child(advice("Not safe for secrets", colors))
                }),
        )
    }

    /// A second row for what goes beyond a color and a size.
    fn item_options(&self, colors: Colors, cx: &mut Context<Self>) -> Option<Div> {
        if self.is_picking_color || matches!(self.tool, Tool::Crop | Tool::Frame) {
            return None;
        }
        let tool = self.styled_tool()?;
        let style = self.style()?.style;
        let switch = |name: &'static str, label: &'static str, on: bool, part: Part| {
            check(name, label, on, colors)
                .tooltip(tip(name))
                .on_click(cx.listener(move |this, _, _, cx| this.set_part(part, cx)))
        };
        let dashes = [
            (Dash::Solid, "Solid line", icons::SOLID_LINE),
            (Dash::Dashed, "Dashed line", icons::DASHED_LINE),
            (Dash::Dotted, "Dotted line", icons::DOTTED_LINE),
        ]
        .map(|(dash, name, shape)| {
            icon_button(name, shape, name, look(style.dash == dash), colors)
                .role(Role::RadioButton)
                .aria_toggled(toggled(style.dash == dash))
                .on_click(cx.listener(move |this, _, _, cx| this.set_part(Part::Dash(dash), cx)))
        });
        let dashes = group("Line").children(dashes);
        let filled = |name| {
            switch(
                name,
                "Filled",
                style.is_filled,
                Part::Filled(!style.is_filled),
            )
        };
        let named = |label: &'static str, of: NumberOf, cx: &mut Context<Self>| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(4.0))
                .child(div().text_color(colors.quiet).child(label))
                .child(self.number_field(of, colors, cx))
        };
        let row = strip(colors);
        let row = match tool {
            settings::Tool::Spotlight | settings::Tool::Hide => return None,
            settings::Tool::Highlighter => row,
            settings::Tool::Pen | settings::Tool::Line => row.child(dashes),
            settings::Tool::Arrow => {
                let has_both = style.heads == Heads::Both;
                row.child(dashes)
                    .child(switch(
                        "Tip of two lines",
                        "Open tip",
                        style.is_open,
                        Part::Open(!style.is_open),
                    ))
                    .child(switch(
                        "A tip at both ends",
                        "Both ends",
                        has_both,
                        Part::Both(!has_both),
                    ))
            }
            settings::Tool::Ellipse => row
                .child(filled("Color inside"))
                .when(!style.is_filled, |row| row.child(dashes)),
            settings::Tool::Rectangle => row
                .child(filled("Color inside"))
                .when(!style.is_filled, |row| row.child(dashes))
                .child(named("Corners", NumberOf::Corners, cx)),
            settings::Tool::Text => {
                let box_behind = switch(
                    "Box behind the text",
                    "Box",
                    style.is_filled,
                    Part::Filled(!style.is_filled),
                );
                row.child(self.font_options(colors, cx)).child(box_behind)
            }
            settings::Tool::Marker => {
                let label = if self.styled_item().is_some() {
                    "Number"
                } else {
                    "Next number"
                };
                row.child(named(label, NumberOf::Marker, cx))
            }
        };
        Some(row.child(named("Opacity", NumberOf::Opacity, cx)))
    }

    fn frame_options(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let now = self.document.state().frame;
        let base = now.unwrap_or_default();
        let editor = cx.weak_entity();
        let choose = |new: Option<Frame>| {
            let editor = editor.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                let _ = editor.update(cx, |this, cx| this.set_frame(new, cx));
            }
        };
        let mut all = vec![
            text_choice("No frame", "None", now.is_none(), colors)
                .on_click(choose(None))
                .into_any_element(),
        ];
        let mut backgrounds = group("Background");
        let clear = Frame {
            background: Background::Clear,
            ..base
        };
        backgrounds = backgrounds.child(
            text_choice("No background", "Clear", now == Some(clear), colors)
                .on_click(choose(Some(clear))),
        );
        for (name, background) in BACKGROUNDS {
            let chosen = now.is_some_and(|frame| frame.background == background);
            backgrounds = backgrounds.child(
                swatch(name, fill_of(background), chosen, colors)
                    .tooltip(tip(name))
                    .on_click(choose(Some(Frame { background, ..base }))),
            );
        }
        let is_own = now.is_some_and(|frame| {
            frame.background != Background::Clear
                && !BACKGROUNDS
                    .iter()
                    .any(|(_, known)| *known == frame.background)
        });
        let look = look(is_own || self.mixes_background);
        backgrounds = backgrounds.child(
            pressable("own-background", "Your own background", look, colors)
                .role(Role::Button)
                .aria_expanded(self.mixes_background)
                .px(px(6.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.mixes_background = !this.mixes_background;
                    let is_clear = base.background == Background::Clear;
                    if this.mixes_background && (now.is_none() || is_clear) {
                        let background = Frame::default().background;
                        this.set_frame(Some(Frame { background, ..base }), cx);
                    }
                    cx.notify();
                }))
                .child("Custom"),
        );
        all.push(backgrounds.into_any_element());
        if now.is_none() {
            return all;
        }
        let paddings = [
            (Padding::ALL[0], "Small padding", "S"),
            (Padding::ALL[1], "Medium padding", "M"),
            (Padding::ALL[2], "Large padding", "L"),
        ]
        .map(|(padding, name, label)| {
            let new = Some(Frame { padding, ..base });
            Choice::new(
                label,
                name,
                base.padding == padding,
                cx.listener(move |this, _, _, cx| this.set_frame(new, cx)),
            )
        });
        all.push(choices("Padding", paddings.into(), colors).into_any_element());
        let rounded = Frame {
            is_rounded: !base.is_rounded,
            ..base
        };
        let shadow = Frame {
            has_shadow: !base.has_shadow,
            ..base
        };
        all.push(
            div()
                .flex()
                .flex_none()
                .gap(px(2.0))
                .child(
                    check("Rounded corners", "Rounded", base.is_rounded, colors)
                        .on_click(choose(Some(rounded))),
                )
                .child(
                    check("Shadow", "Shadow", base.has_shadow, colors)
                        .on_click(choose(Some(shadow))),
                )
                .into_any_element(),
        );
        all
    }

    /// A second row, for a background of one's own.
    fn background_options(&self, colors: Colors, cx: &mut Context<Self>) -> Option<Div> {
        if self.tool != Tool::Frame || !self.mixes_background || self.is_picking_color {
            return None;
        }
        let frame = self.document.state().frame?;
        let (from, to, angle, is_even) = match frame.background {
            Background::Clear => return None,
            Background::Plain(color) => (color, color, 135, true),
            Background::Gradient { from, to, angle } => (from, to, angle, false),
        };
        let editor = cx.weak_entity();
        let choose = |background: Background| {
            let editor = editor.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                let new = Some(Frame {
                    background,
                    ..frame
                });
                let _ = editor.update(cx, |this, cx| this.set_frame(new, cx));
            }
        };
        let pick = |background: Background| {
            let editor = editor.clone();
            move |_: &(), _: &mut Window, cx: &mut gpui::App| {
                let new = Some(Frame {
                    background,
                    ..frame
                });
                let _ = editor.update(cx, |this, cx| this.set_frame(new, cx));
            }
        };
        let gradient = |angle: u16| Background::Gradient { from, to, angle };
        // Two equal colors would look as if nothing happened.
        let first_gradient = Background::Gradient {
            from,
            to: from.map(|channel| channel / 2 + if channel < 128 { 110 } else { 0 }),
            angle,
        };
        let second = if is_even {
            first_gradient
        } else {
            frame.background
        };
        let plain = Background::Plain(from);
        let kinds = vec![
            Choice::new("Solid", "One color", is_even, pick(plain)),
            Choice::new("Gradient", "Two colors", !is_even, pick(second)),
        ];
        let kinds = choices("Kind of background", kinds, colors);
        let row =
            strip(colors)
                .child(kinds)
                .child(self.color_field(ColorOf::From, from, colors, cx));
        if is_even {
            return Some(row);
        }
        let turn = |by: u16| choose(gradient((angle + by) % 360));
        Some(
            row.child(self.color_field(ColorOf::To, to, colors, cx))
                .child(
                    group("Angle")
                        .child(
                            icon_button(
                                "less-angle",
                                icons::MINUS,
                                "Turn left",
                                Look::Bare,
                                colors,
                            )
                            .on_click(turn(345)),
                        )
                        .child(
                            words("angle", format!("{angle}°"))
                                .min_w(px(34.0))
                                .text_center(),
                        )
                        .child(
                            icon_button(
                                "more-angle",
                                icons::PLUS,
                                "Turn right",
                                Look::Bare,
                                colors,
                            )
                            .on_click(turn(15)),
                        ),
                ),
        )
    }

    fn cover_options(&self, now: Cover, colors: Colors, cx: &mut Context<Self>) -> Div {
        let around = self.styled_around();
        let covers = COVERS.map(|(cover, name)| {
            Choice::new(
                name,
                name,
                cover == now,
                cx.listener(move |this, _, _, cx| this.set_cover(cover, cx)),
            )
        });
        let covers = choices("Hide with", covers.into(), colors);
        // It goes together with each of them.
        div().flex().flex_none().gap(px(12.0)).child(covers).child(
            check("Hide everything around it", "Around", around, colors)
                .tooltip(tip("Hide everything around the area instead"))
                .on_click(cx.listener(move |this, _, _, cx| this.set_around(!around, cx))),
        )
    }

    fn crop_options(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let shapes = PROPORTIONS.map(|(shape, name, label)| {
            Choice::new(
                label,
                name,
                self.proportion == shape,
                cx.listener(move |this, _, _, cx| this.set_proportion(shape, cx)),
            )
        });
        let is_whole = !self.document.is_cropped_or_turned();
        let reset = dimmed(is_whole, colors, |colors| {
            pressable("reset", "Reset", Look::Bare, colors)
                .role(Role::Button)
                .px(px(6.0))
                .tooltip(tip(hint("Reset crop, rotation and flip")))
                .on_click(runs(ResetPicture))
                .child("Reset")
        });
        let turns = TURNS.map(|(turn, name, shape)| {
            icon_button(name, shape, name, Look::Bare, colors).on_click(runs(TurnPicture(turn)))
        });
        let whole = self.document.state().crop;
        let part = self.crop.filter(|part| *part != whole);
        let apply = if part.is_some() { main_button } else { button };
        let apply = dimmed(part.is_none(), colors, |colors| {
            apply("apply-crop", "Crop", colors)
                .aria_label("Apply crop")
                .on_click(runs(Confirm))
        });
        vec![
            group("Rotate and flip").children(turns).into_any_element(),
            choices("Shape", shapes.into(), colors).into_any_element(),
            div()
                .flex()
                .flex_none()
                .items_center()
                .child(self.number_field(NumberOf::CropWidth, colors, cx))
                .child(div().px(px(4.0)).text_color(colors.quiet).child("×"))
                .child(self.number_field(NumberOf::CropHeight, colors, cx))
                .into_any_element(),
            reset.into_any_element(),
            apply.into_any_element(),
        ]
    }

    /// The commands for the selected item, next to it. While drawing it would be in the way of
    /// the next shape.
    fn item_bar(&self, colors: Colors) -> Option<Stateful<Div>> {
        if self.drag.is_some() || self.typing.is_some() || self.tool != Tool::Select {
            return None;
        }
        let item = self.document.item(self.selected?)?;
        let (low, high) = item.bounds();
        let (a, b) = (self.to_window(low), self.to_window(high));
        let (left, top) = place_bar(Bounds::from_corners(a, b), self.place.get().0);
        let command = |shape, name| icon_button(name, shape, name, Look::Bare, colors);
        Some(
            floating(colors)
                .id("item-bar")
                .role(Role::Toolbar)
                .aria_label("Selected item")
                .absolute()
                .left(left)
                .top(top)
                .w(px(ITEM_BAR.0))
                .h(px(ITEM_BAR.1))
                .justify_center()
                .child(command(icons::DUPLICATE, "Duplicate").on_click(runs(Duplicate)))
                .child(
                    command(icons::FORWARD, "Bring forward")
                        .on_click(runs(Reorder(Order::Forward))),
                )
                .child(
                    command(icons::BACKWARD, "Send backward")
                        .on_click(runs(Reorder(Order::Backward))),
                )
                .child(command(icons::DELETE, "Delete").on_click(runs(Delete))),
        )
    }

    /// Says what was done or what went wrong.
    fn toast(&self, colors: Colors) -> Option<Div> {
        let status = self.status.as_ref()?;
        let text = message(
            "status",
            status.text.clone(),
            if status.is_error {
                Urgency::AtOnce
            } else {
                Urgency::WhenQuiet
            },
        );
        Some(
            floating(colors)
                .max_w(px(560.0))
                .px(px(12.0))
                .py(px(8.0))
                .gap(px(8.0))
                .when(status.is_done, |toast| {
                    toast.child(icons::icon(icons::DONE, colors.good).size(px(STATUS_ICON)))
                })
                .when(status.is_error, |toast| {
                    toast.child(icons::icon(icons::ALERT, colors.error).size(px(STATUS_ICON)))
                })
                .child(text.min_w_0()),
        )
    }

    /// The pixels around the pointer while picking a color, enlarged.
    fn loupe(&self, colors: Colors) -> Option<Div> {
        const PIXEL: f32 = 9.0;
        let loupe = self.loupe.as_ref().filter(|_| self.is_picking_color)?;
        let canvas = self.place.get().0;
        let side = LOUPE as f32 * PIXEL;
        let (width, height) = (px(side + 2.0), px(side + 26.0));
        let at = |pointer: Pixels, size: Pixels, whole: Pixels| {
            let after = pointer + px(18.0);
            if after + size <= whole {
                after
            } else {
                (pointer - px(18.0) - size).max(px(0.0))
            }
        };
        let left = at(loupe.at.x - canvas.left(), width, canvas.size.width);
        let top = at(loupe.at.y - canvas.top(), height, canvas.size.height);
        let shown = loupe.pixels.clone();
        let middle = loupe.color();
        let grid = canvas_of(move |bounds, window| {
            for (n, pixel) in shown.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (n % LOUPE as usize, n / LOUPE as usize);
                let origin = point(
                    bounds.left() + px(x as f32 * PIXEL),
                    bounds.top() + px(y as f32 * PIXEL),
                );
                let color = solid([pixel[0], pixel[1], pixel[2]]);
                let size = gpui::size(px(PIXEL), px(PIXEL));
                window.paint_quad(gpui::fill(Bounds { origin, size }, color));
            }
            let start = px((LOUPE / 2) as f32 * PIXEL);
            let middle = Bounds {
                origin: point(bounds.left() + start, bounds.top() + start),
                size: gpui::size(px(PIXEL), px(PIXEL)),
            };
            for (by, color) in [(2.0, gpui::black()), (1.0, gpui::white())] {
                let line = middle.dilate(px(by));
                window.paint_quad(gpui::outline(line, color, gpui::BorderStyle::Solid));
            }
        });
        let name = color_text(middle).to_uppercase();
        Some(
            div()
                .absolute()
                .left(left)
                .top(top)
                .w(width)
                .h(height)
                .border_1()
                .border_color(colors.line)
                .bg(colors.raised)
                .shadow_lg()
                .child(grid.w(px(side)).h(px(side)))
                .child(
                    div()
                        .flex()
                        .h(px(24.0))
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .text_size(px(SMALL))
                        .child(div().size(px(TINY_ICON)).rounded_full().bg(solid(middle)))
                        .child(name),
                ),
        )
    }

    fn zoom(&self, colors: Colors) -> Div {
        let zoom = format!("{}%", (self.view.scale() * 100.0).round());
        let is_whole = self.view.is_fitted();
        let name = if is_whole {
            "Actual size"
        } else {
            "Fit to window"
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(
                icon_button("zoom-out", icons::MINUS, "Zoom out", Look::Bare, colors)
                    .w(px(ZOOM_STEP))
                    .on_click(runs(ZoomOut)),
            )
            .child(
                pressable("zoom", name, Look::Bare, colors)
                    .role(Role::Button)
                    .aria_description(zoom.clone())
                    .w(px(ZOOM - 2.0 * ZOOM_STEP))
                    .text_size(px(SMALL))
                    .tooltip(tip(hint(name)))
                    .on_click(move |_, window, cx| {
                        if is_whole {
                            window.dispatch_action(Box::new(ActualSize), cx);
                        } else {
                            window.dispatch_action(Box::new(Fit), cx);
                        }
                    })
                    .child(zoom),
            )
            .child(
                icon_button("zoom-in", icons::PLUS, "Zoom in", Look::Bare, colors)
                    .w(px(ZOOM_STEP))
                    .on_click(runs(ZoomIn)),
            )
    }
}

/// An element that only paints.
fn canvas_of(paint: impl Fn(Bounds<Pixels>, &mut Window) + 'static) -> gpui::Canvas<()> {
    gpui::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint(bounds, window),
    )
}

/// One row of options in the dock, with a line under it.
fn strip(colors: Colors) -> Div {
    div()
        .flex()
        .w_full()
        .items_center()
        .justify_center()
        .h(px(STRIP))
        .px(px(12.0))
        .gap(px(12.0))
        .border_b_1()
        .border_color(colors.line)
}

/// The keys of a command, for a button that has room for them.
fn key_of(name: &'static str) -> Div {
    div().text_size(px(SMALL)).children(keys_text(name))
}

fn keys_text(name: &str) -> Option<SharedString> {
    COMMANDS
        .iter()
        .flat_map(|(_, commands)| *commands)
        .find(|command| command.name == name)
        .map(|command| symbols(command.keys[0]))
}

/// A row across the canvas with one thing in its middle.
fn centered() -> Div {
    div().absolute().left_0().right_0().flex().justify_center()
}

/// Where the bar goes inside the canvas: below the item, or above it, or over a large one.
fn place_bar(item: Bounds<Pixels>, canvas: Bounds<Pixels>) -> (Pixels, Pixels) {
    const GAP: Pixels = px(12.0);
    let (width, height) = (px(ITEM_BAR.0), px(ITEM_BAR.1));
    let last = point(
        (canvas.size.width - width - EDGE).max(EDGE),
        (canvas.size.height - height - px(COVERED)).max(EDGE),
    );
    let below = item.bottom() - canvas.top() + GAP;
    let above = item.top() - canvas.top() - GAP - height;
    let top = if below <= last.y || above < EDGE {
        below
    } else {
        above
    };
    let left = item.center().x - canvas.left() - width / 2.0;
    (left.clamp(EDGE, last.x), top.clamp(EDGE, last.y))
}

fn color_options(now: Color, colors: Colors, cx: &mut Context<Editor>) -> Stateful<Div> {
    let look = |name: &'static str, color: Color, chosen| {
        let code = color_text(color).to_uppercase();
        swatch(name, solid(color), chosen, colors).tooltip(tip(format!("{name}  {code}")))
    };
    let swatches = SWATCHES.map(|(name, color)| {
        look(name, color, color == now)
            .on_click(cx.listener(move |this, _, _, cx| this.set_color(color, cx)))
    });
    // A color from the picture or the settings file.
    let own =
        (!SWATCHES.iter().any(|(_, color)| *color == now)).then(|| look("Your color", now, true));
    group("Color").children(swatches).children(own).child(
        icon_button(
            "pick-color",
            icons::PIPETTE,
            "Take a color from the picture",
            Look::Bare,
            colors,
        )
        .on_click(runs(PickColor)),
    )
}

fn fill_of(background: Background) -> gpui::Background {
    match background {
        Background::Clear => gpui::transparent_black().into(),
        Background::Plain(color) => solid(color).into(),
        Background::Gradient { from, to, angle } => linear_gradient(
            angle.into(),
            linear_color_stop(solid(from), 0.0),
            linear_color_stop(solid(to), 1.0),
        ),
    }
}

pub(in crate::ui) fn solid([r, g, b]: Color) -> gpui::Rgba {
    gpui::rgb(u32::from_be_bytes([0, r, g, b]))
}

fn size_options(tool: settings::Tool, now: f32, colors: Colors, cx: &mut Context<Editor>) -> Div {
    let (title, sizes) = sizes(tool);
    let mut step = 0.0;
    let choices = sizes.map(|size| {
        step += 1.0;
        let chosen = size == now;
        let color = if chosen {
            colors.on_marked(true).focus
        } else {
            colors.text
        };
        let picture = match tool {
            settings::Tool::Text => div()
                .text_size(px([SMALL, BODY, TITLE, HERO][step as usize - 1]))
                .text_color(color)
                .child("A"),
            settings::Tool::Hide => div().size(px(2.0 + step * 3.0)).rounded_xs().bg(color),
            settings::Tool::Marker => div().size(px(5.0 + step * 3.0)).rounded_full().bg(color),
            _ => div()
                .w(px(18.0))
                .h(px([1.5, 3.0, 5.0, 8.0][step as usize - 1]))
                .rounded_full()
                .bg(color),
        };
        let name = format!("{title} {size}");
        pressable(name.clone(), name.clone(), look(chosen), colors)
            .role(Role::RadioButton)
            .aria_toggled(toggled(chosen))
            .w(px(32.0))
            .tooltip(tip(format!("{name}  [ ]")))
            .on_click(cx.listener(move |this, _, _, cx| this.set_size(size, cx)))
            .child(picture)
    });
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(4.0))
        // Unlike the others, this one can't be guessed from its pictures.
        .when(tool == settings::Tool::Hide, |row| row.child(title))
        .child(group(title).children(choices))
}

fn group(name: &'static str) -> Stateful<Div> {
    div()
        .id(name)
        .role(Role::RadioGroup)
        .aria_label(name)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(2.0))
}

fn advice(text: impl Into<SharedString>, colors: Colors) -> Stateful<Div> {
    words("advice", text).text_color(colors.quiet)
}

fn look(chosen: bool) -> Look {
    if chosen { Look::Chosen } else { Look::Bare }
}

/// A choice with a short text, and a longer name for screen readers.
fn text_choice(
    name: &'static str,
    label: &'static str,
    chosen: bool,
    colors: Colors,
) -> Stateful<Div> {
    pressable(name, name, look(chosen), colors)
        .role(Role::RadioButton)
        .aria_toggled(toggled(chosen))
        .px(px(6.0))
        .child(label)
}

pub(in crate::ui) fn swatch(
    name: &'static str,
    fill: impl Into<gpui::Background>,
    chosen: bool,
    colors: Colors,
) -> Stateful<Div> {
    let shown: gpui::Background = fill.into();
    pressable(name, name, Look::Bare, colors)
        .role(Role::RadioButton)
        .aria_toggled(toggled(chosen))
        .size(px(24.0))
        .child(
            div()
                .size(px(20.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .when(chosen, |ring| ring.border_2().border_color(colors.text))
                .child(
                    div()
                        .size(px(if chosen { 12.0 } else { 16.0 }))
                        .rounded_full()
                        .border_1()
                        .border_color(colors.edge)
                        .bg(shown),
                ),
        )
}

impl Editor {
    /// The panel with every key.
    fn keys(&self, colors: Colors, window: &Window, cx: &mut Context<Self>) -> Div {
        let row = |name: &'static str, key: gpui::SharedString| {
            div()
                .id(name)
                .map(|row| spoken(row, format!("{name}: {key}")))
                .flex()
                .justify_between()
                .gap(px(16.0))
                .py(px(2.0))
                .child(name)
                .child(
                    div()
                        .flex_none()
                        .px(px(6.0))
                        .rounded(px(INNER_CORNER))
                        .border_1()
                        .border_color(colors.line)
                        .font_weight(FontWeight::MEDIUM)
                        .text_size(px(SMALL))
                        .child(key),
                )
        };
        let section = |(title, commands): &(&'static str, &'static [Command])| {
            div()
                .child(heading(title).mb(px(4.0)))
                .children(
                    commands
                        .iter()
                        .map(|command| row(command.name, symbols(command.keys[0]))),
                )
                .when(*title == "Selected item", |section| {
                    section.children(PATTERNS.map(|(name, keys)| row(name, pattern(keys))))
                })
        };
        // The short sections share a column.
        let columns = [&[0][..], &[1, 3], &[2]].map(|sections| {
            div()
                .w(px(300.0))
                .flex()
                .flex_col()
                .gap(px(20.0))
                .children(sections.iter().map(|index| section(&COMMANDS[*index])))
        });
        frame::round(div(), window, true, true)
            .absolute()
            .inset_0()
            .occlude()
            // Tab stays in the panel, which has one control.
            .on_action(|_: &NextControl, _, _| {})
            .on_action(|_: &PreviousControl, _, _| {})
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let by = match event.keystroke.key.as_str() {
                    "up" => px(60.0),
                    "down" => px(-60.0),
                    _ => return,
                };
                let at = this.keys_scroll.offset();
                this.keys_scroll.set_offset(point(at.x, at.y + by));
                cx.notify();
            }))
            .bg(crate::ui::controls::shade())
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.0))
            .child(
                div()
                    .id("keys-panel")
                    .role(Role::Dialog)
                    .aria_label("Keys")
                    .max_h_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.keys_scroll)
                    .p(px(20.0))
                    .rounded(px(CARD_CORNER))
                    .border_1()
                    .border_color(colors.line)
                    .bg(colors.raised)
                    .shadow_xl()
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_center()
                            .gap_x(px(24.0))
                            .gap_y(px(16.0))
                            .children(columns),
                    )
                    .child(
                        div().flex().justify_end().child(
                            main_button("close-keys", "Done", colors)
                                .track_focus(&self.keys_focus)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.shows_keys = false;
                                    window.focus(&this.focus, cx);
                                    cx.notify();
                                })),
                        ),
                    ),
            )
    }
}
