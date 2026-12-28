//! Fields to type in: a color such as #FF3B30, a size, a number, and the search for a font.

use std::rc::Rc;

use gpui::{
    Context, KeyDownEvent, Role, ScrollStrategy, SharedString, Stateful, Window, div, prelude::*,
    px, uniform_list,
};

use super::{Editor, panels::solid};
use crate::{
    core::{
        document::{Color, Font},
        frame::{Background, Frame},
        settings::{color, color_text},
    },
    platform::text,
    ui::{
        controls::{
            CONTROL, CORNER, Colors, Look, TINY_ICON, TITLE, dimmed, icon_button, pressable, tip,
            toggled, words,
        },
        icons,
    },
};

/// What the color belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorOf {
    /// The selected item or the next one.
    Item,
    /// The background of the frame, or where it starts and ends.
    From,
    To,
}

impl ColorOf {
    fn name(self) -> &'static str {
        match self {
            Self::Item => "Color as text",
            Self::From => "First color",
            Self::To => "Second color",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldOf {
    Color(ColorOf),
    Number(NumberOf),
    Font,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberOf {
    /// The line width, or how large text and numbers are.
    Size,
    /// In percent.
    Opacity,
    /// How round the corners of a rectangle are.
    Corners,
    /// The number in a circle.
    Marker,
    CropWidth,
    CropHeight,
}

impl NumberOf {
    fn name(self) -> &'static str {
        match self {
            Self::Size => "Size",
            Self::Opacity => "Opacity",
            Self::Corners => "Corner radius",
            Self::Marker => "Number in the circle",
            Self::CropWidth => "Crop width",
            Self::CropHeight => "Crop height",
        }
    }

    /// How much one press of a button changes it.
    fn step(self) -> i32 {
        match self {
            Self::Opacity => 5,
            Self::Corners => 2,
            _ => 1,
        }
    }

    fn show(self, now: u32) -> String {
        match self {
            Self::Opacity => format!("{now}%"),
            _ => now.to_string(),
        }
    }

    /// The names of the buttons for one less and one more. The arrow keys do that too.
    fn steps(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Size => Some(("Smaller by one", "Larger by one")),
            Self::Marker => Some(("One less", "One more")),
            Self::Opacity => Some(("Less opaque", "More opaque")),
            Self::Corners => Some(("Less round", "Rounder")),
            // There is no room for them.
            Self::CropWidth | Self::CropHeight => None,
        }
    }
}

/// The field being typed in.
pub struct Field {
    pub of: FieldOf,
    /// A color is without its #.
    text: String,
    /// Nothing was typed yet, so the first letter replaces everything.
    is_untouched: bool,
    /// All fonts, while one is being chosen, and which of the matching ones is marked.
    fonts: Rc<[SharedString]>,
    marked: usize,
    /// Return was pressed. A click elsewhere only closes the list.
    is_chosen: bool,
}

impl Field {
    fn new(of: FieldOf, text: String) -> Self {
        Self {
            of,
            text,
            is_untouched: true,
            fonts: Rc::default(),
            marked: 0,
            is_chosen: false,
        }
    }

    /// The system's font comes first and has no name.
    fn matching(&self) -> Vec<Option<SharedString>> {
        let wanted = self.text.trim().to_lowercase();
        let system = SYSTEM_FONT.to_lowercase().contains(&wanted).then_some(None);
        let others = self
            .fonts
            .iter()
            .filter(|name| name.to_lowercase().contains(&wanted));
        system
            .into_iter()
            .chain(others.cloned().map(Some))
            .collect()
    }
}

const SYSTEM_FONT: &str = "System";
const FONT_ROW: f32 = 32.0;

/// Reads digits as people write them, also as #F80.
fn parse(text: &str) -> Option<Color> {
    let digits = text.trim().trim_start_matches('#');
    match digits.len() {
        3 => color(&format!(
            "#{}",
            digits.chars().flat_map(|d| [d, d]).collect::<String>()
        )),
        _ => color(&format!("#{digits}")),
    }
}

/// The text of a field with its cursor, or marked as a whole.
fn typed(field: &Field, text: String, colors: Colors) -> gpui::Div {
    let caret = div().flex_none().w(px(1.5)).h(px(14.0)).bg(colors.focus);
    let (behind, letters) = colors.selection();
    div()
        .flex()
        .items_center()
        .child(
            div()
                .px(px(1.0))
                .when(field.is_untouched, |text| {
                    text.bg(behind).text_color(letters)
                })
                .child(text),
        )
        .when(!field.is_untouched, |text| text.child(caret))
}

impl Editor {
    fn field_of(&self, of: FieldOf) -> Option<&Field> {
        self.field.as_ref().filter(|field| field.of == of)
    }

    fn start_field(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        // All fields share one focus, so leaving another one is not noticed otherwise.
        self.finish_field(cx);
        self.field = Some(field);
        window.focus(&self.field_focus, cx);
        cx.notify();
    }

    /// The box around what is being typed.
    fn open_field(
        &self,
        name: &'static str,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        div()
            .id("field")
            .debug_selector(move || name.into())
            .role(Role::TextInput)
            .aria_label(name)
            .track_focus(&self.field_focus)
            .on_key_down(cx.listener(Self::type_in_field))
            .flex()
            .flex_none()
            .items_center()
            .rounded(px(CORNER))
            .bg(colors.list)
            .border_2()
            .border_color(colors.focus)
    }

    /// A number between two buttons for one less and one more. A click on it starts typing.
    pub(super) fn number_field(
        &self,
        of: NumberOf,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let now = self.number(of).unwrap_or_default();
        let row = |field: Stateful<gpui::Div>| field.w(px(48.0)).h(px(CONTROL)).justify_center();
        let field = match self.field_of(FieldOf::Number(of)) {
            Some(field) => row(self.open_field(of.name(), colors, cx))
                .aria_description(field.text.clone())
                .child(typed(field, field.text.clone(), colors)),
            None => row(pressable(of.name(), of.name(), Look::Field, colors))
                .role(Role::Button)
                .aria_description(of.show(now))
                .tooltip(tip(format!("{}: click to type", of.name())))
                .on_click(cx.listener(move |this, _, window, cx| {
                    let text = this.number(of).unwrap_or_default().to_string();
                    this.start_field(Field::new(FieldOf::Number(of), text), window, cx);
                }))
                .child(of.show(now)),
        };
        let step = |shape, name, by| {
            icon_button(name, shape, name, Look::Bare, colors)
                .w(px(24.0))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.finish_field(cx);
                    this.step_number(of, by, cx);
                }))
        };
        let Some((less, more)) = of.steps() else {
            return div().flex_none().child(field);
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .child(step(icons::MINUS, less, -1))
            .child(field)
            .child(step(icons::PLUS, more, 1))
    }

    fn step_number(&mut self, of: NumberOf, by: i32, cx: &mut Context<Self>) {
        if let Some(now) = self.number(of) {
            self.set_number(of, now.saturating_add_signed(by * of.step()), cx);
        }
    }

    /// The font's name, which opens the list, and whether letters are bold or slanted.
    pub(super) fn font_options(&self, colors: Colors, cx: &mut Context<Self>) -> gpui::Div {
        let font = self.font();
        let name: SharedString = match &font.family {
            Some(family) => family.to_string().into(),
            None => SYSTEM_FONT.into(),
        };
        let row = |field: Stateful<gpui::Div>| {
            field
                .w(px(210.0))
                .h(px(CONTROL))
                .px(px(8.0))
                .gap(px(6.0))
                .justify_start()
                .overflow_hidden()
        };
        let field = match self.field_of(FieldOf::Font) {
            Some(field) => {
                let hint = field.text.is_empty();
                row(self.open_field("Search fonts", colors, cx))
                    .aria_expanded(true)
                    .aria_description(field.text.clone())
                    .child(typed(field, field.text.clone(), colors))
                    .when(hint, |row| {
                        row.child(div().text_color(colors.hint).child("Type to search"))
                    })
            }
            None => row(pressable("Font", "Font", Look::Field, colors))
                .role(Role::Button)
                .aria_expanded(false)
                .aria_description(name.clone())
                .tooltip(tip("Choose a font"))
                .on_click(cx.listener(|this, _, window, cx| {
                    let mut field = Field::new(FieldOf::Font, String::new());
                    field.is_untouched = false;
                    field.fonts = text::families().into_iter().map(Into::into).collect();
                    let now = this.font().family;
                    field.marked = field
                        .matching()
                        .iter()
                        .position(|name| name.as_deref() == now.as_deref())
                        .unwrap_or(0);
                    this.fonts_scroll
                        .scroll_to_item(field.marked, ScrollStrategy::Center);
                    this.start_field(field, window, cx);
                }))
                .child(div().flex_1().min_w_0().truncate().child(name))
                .child(icons::icon(icons::CHEVRON, colors.quiet).size(px(TINY_ICON))),
        };
        let (can_be_bold, can_be_italic) = text::styles(&font);
        let style = |name: &'static str, on: bool, works: bool, new: Font| {
            let look = if on && works {
                Look::Chosen
            } else {
                Look::Bare
            };
            dimmed(!works, colors, |colors| {
                pressable(name, name, look, colors)
                    .role(Role::Switch)
                    .aria_toggled(toggled(on))
                    .size(px(CONTROL))
                    .tooltip(tip(if works {
                        name.to_owned()
                    } else {
                        format!("This font has no {}", name.to_lowercase())
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_font(new.clone(), cx)))
            })
        };
        let bold = Font {
            is_bold: !font.is_bold,
            ..font.clone()
        };
        let italic = Font {
            is_italic: !font.is_italic,
            ..font.clone()
        };
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(field)
            .child(
                style("Bold", font.is_bold, can_be_bold, bold)
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("B"),
            )
            .child(
                style("Italic", font.is_italic, can_be_italic, italic)
                    .italic()
                    .child("I"),
            )
    }

    /// All fonts that match what was typed.
    pub(super) fn font_list(&self, colors: Colors, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let field = self.field_of(FieldOf::Font)?;
        let (names, marked) = (field.matching(), field.marked);
        let list = div()
            .w_full()
            .p(px(4.0))
            .border_b_1()
            .border_color(colors.line);
        if names.is_empty() {
            let text = words("no-font", "No font with this name").text_color(colors.quiet);
            return Some(list.flex().justify_center().py(px(12.0)).child(text));
        }
        let editor = cx.weak_entity();
        let rows = uniform_list("fonts", names.len(), move |range, _, _| {
            let row = |at: usize| {
                let name = names[at].clone();
                let label = name.clone().unwrap_or(SYSTEM_FONT.into());
                let look = if at == marked {
                    Look::Chosen
                } else {
                    Look::Bare
                };
                let editor = editor.clone();
                let sample = div().text_size(px(TITLE)).child("Abc 123");
                pressable(("font", at), label.clone(), look, colors)
                    .role(Role::ListBoxOption)
                    .aria_selected(at == marked)
                    .w_full()
                    .h(px(FONT_ROW))
                    .px(px(8.0))
                    .justify_between()
                    .on_click(move |_, window, cx| {
                        let _ = editor.update(cx, |this, cx| {
                            this.field = None;
                            this.choose_family(name.clone(), cx);
                            window.focus(&this.focus, cx);
                        });
                    })
                    .child(label.clone())
                    // A look at the font itself.
                    .child(match &names[at] {
                        Some(name) => sample.font_family(name.clone()),
                        None => sample,
                    })
            };
            range.map(row).collect()
        });
        Some(
            list.child(
                rows.track_scroll(&self.fonts_scroll)
                    .h(px(FONT_ROW * 7.0))
                    .w_full(),
            ),
        )
    }

    fn choose_family(&mut self, family: Option<SharedString>, cx: &mut Context<Self>) {
        let font = Font {
            family: family.map(|name| name.as_ref().into()),
            ..self.font()
        };
        self.set_font(font, cx);
    }

    /// Shows a color. A click starts typing another one.
    pub(super) fn color_field(
        &self,
        of: ColorOf,
        now: Color,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let code = color_text(now).to_uppercase();
        let dot = |color: Color| {
            div()
                .size(px(TINY_ICON))
                .flex_none()
                .rounded_full()
                .border_1()
                .border_color(colors.edge)
                .bg(solid(color))
        };
        let row = |field: Stateful<gpui::Div>| {
            field
                .w(px(92.0))
                .h(px(CONTROL))
                .px(px(6.0))
                .gap(px(6.0))
                .justify_start()
        };
        if let Some(field) = self.field_of(FieldOf::Color(of)) {
            let text = div().flex().items_center().child("#").child(typed(
                field,
                field.text.to_uppercase(),
                colors,
            ));
            return row(self.open_field(of.name(), colors, cx))
                .aria_description(format!("#{}", field.text))
                .child(dot(parse(&field.text).unwrap_or(now)))
                .child(text);
        }
        row(pressable(of.name(), of.name(), Look::Field, colors))
            .role(Role::Button)
            .aria_description(code.clone())
            .tooltip(tip(format!("{}: click to type", of.name())))
            .on_click(cx.listener(move |this, _, window, cx| {
                let text = color_text(now)[1..].to_owned();
                this.start_field(Field::new(FieldOf::Color(of), text), window, cx);
            }))
            .child(dot(now))
            .child(code)
    }

    fn type_in_field(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.modifiers.platform || key.modifiers.control {
            return;
        }
        let Some(field) = &mut self.field else {
            return;
        };
        let of = field.of;
        match key.key.as_str() {
            "enter" => {
                field.is_chosen = true;
                self.finish_field(cx);
                window.focus(&self.focus, cx);
            }
            "up" | "down" => {
                let is_up = key.key == "up";
                match of {
                    FieldOf::Color(_) => {}
                    FieldOf::Number(of) => {
                        let by = if key.modifiers.shift { 10 } else { 1 };
                        self.finish_field(cx);
                        self.step_number(of, if is_up { by } else { -by }, cx);
                        let text = self.number(of).unwrap_or_default().to_string();
                        self.field = Some(Field::new(FieldOf::Number(of), text));
                    }
                    FieldOf::Font => {
                        let last = field.matching().len().saturating_sub(1);
                        field.marked = if is_up {
                            field.marked.saturating_sub(1)
                        } else {
                            (field.marked + 1).min(last)
                        };
                        self.fonts_scroll
                            .scroll_to_item(field.marked, ScrollStrategy::Nearest);
                    }
                }
            }
            "backspace" | "delete" => {
                if std::mem::take(&mut field.is_untouched) {
                    field.text.clear();
                }
                field.text.pop();
                self.typed_in_field();
            }
            _ => {
                let typed = key.key_char.as_deref().unwrap_or(&key.key);
                let typed = match of {
                    FieldOf::Color(_) => typed.trim_start_matches('#'),
                    _ => typed,
                };
                let (fits, longest): (fn(char) -> bool, _) = match of {
                    FieldOf::Color(_) => (|letter| letter.is_ascii_hexdigit(), 6),
                    FieldOf::Number(_) => (|letter| letter.is_ascii_digit(), 5),
                    FieldOf::Font => (|letter| !letter.is_control(), 40),
                };
                // Keys without a letter, such as F5, only have a name.
                let is_letter = key.key_char.is_some() || typed.chars().count() == 1;
                if typed.is_empty() || !is_letter || !typed.chars().all(fits) {
                    return;
                }
                if std::mem::take(&mut field.is_untouched) {
                    field.text.clear();
                }
                if field.text.len() + typed.len() <= longest {
                    field.text.push_str(typed);
                }
                self.typed_in_field();
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Another search starts at the best match again.
    fn typed_in_field(&mut self) {
        if let Some(field) = &mut self.field {
            field.marked = 0;
            self.fonts_scroll.scroll_to_item(0, ScrollStrategy::Top);
        }
    }

    pub(super) fn paste_in_field(&mut self, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|item| item.text());
        if let (Some(text), Some(field)) = (text, &mut self.field) {
            let new = match field.of {
                FieldOf::Color(_) => parse(&text).map(|color| color_text(color)[1..].to_owned()),
                FieldOf::Number(_) => {
                    let text = text.trim();
                    (text.len() <= 5 && text.parse::<u32>().is_ok()).then(|| text.to_owned())
                }
                FieldOf::Font => {
                    let line = text.trim().lines().next().unwrap_or_default();
                    Some(line.chars().filter(|c| !c.is_control()).take(40).collect())
                }
            };
            if let Some(new) = new {
                field.text = new;
                field.is_untouched = false;
                self.typed_in_field();
            }
        }
        cx.notify();
    }

    /// Uses what was typed. Half a color changes nothing.
    pub(super) fn finish_field(&mut self, cx: &mut Context<Self>) {
        let Some(field) = self.field.take() else {
            return;
        };
        cx.notify();
        if field.is_untouched {
            return;
        }
        let of = match field.of {
            FieldOf::Color(of) => of,
            FieldOf::Number(of) => {
                if let Ok(number) = field.text.parse() {
                    self.set_number(of, number, cx);
                }
                return;
            }
            FieldOf::Font => {
                // Looking at the list and leaving it keeps the font.
                let marked = field.matching().into_iter().nth(field.marked);
                if let Some(family) = marked.filter(|_| field.is_chosen) {
                    self.choose_family(family, cx);
                }
                return;
            }
        };
        let Some(new) = parse(&field.text) else {
            return;
        };
        let frame = self.document.state().frame.unwrap_or_default();
        let background = match (of, frame.background) {
            (ColorOf::Item, _) => return self.set_color(new, cx),
            (ColorOf::From, Background::Gradient { to, angle, .. }) => Background::Gradient {
                from: new,
                to,
                angle,
            },
            (ColorOf::To, Background::Gradient { from, angle, .. }) => Background::Gradient {
                from,
                to: new,
                angle,
            },
            _ => Background::Plain(new),
        };
        self.set_frame(
            Some(Frame {
                background,
                ..frame
            }),
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_read_as_people_write_them() {
        for (text, color) in [
            ("#ff8000", Some([255, 128, 0])),
            (" FF8000 ", Some([255, 128, 0])),
            ("#f80", Some([255, 136, 0])),
            ("ff80", None),
            ("äö", None),
            ("#", None),
            ("ff800g", None),
        ] {
            assert_eq!(parse(text), color, "{text}");
        }
    }
}
