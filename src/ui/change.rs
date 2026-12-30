//! The window that changes the text on the clipboard: what can be done on the left, and how the text
//! would look then on the right.

use std::{rc::Rc, sync::Arc};

use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, ListAlignment, ListState, ObjectFit, RenderImage,
    Role, ScrollHandle, StyledText, Task, Window, div, prelude::*, px,
};

use super::{
    controls::{
        self, BAR, CORNER, Colors, SMALL, Urgency, alert, button, dimmed, keep_focus, main_button,
        marked_row, message, root, says_marked, title_bar, window_buttons, window_buttons_width,
        words,
    },
    frame,
    keys::{CHANGE, CloseWindow, CopyMarked, CopyPlain, MarkNext, MarkPrevious, SEARCH, symbols},
    outside::Shared,
    search_field::{Changed, SearchField},
};
use crate::{
    core::{
        change::TextChange,
        compare::{Comparison, Line, Row},
        message::ToWindow,
        qr,
    },
    platform,
};

pub const WIDTH: f32 = 760.0;
pub const HEIGHT: f32 = 560.0;
const LIST: f32 = 272.0;
const ROW: f32 = 32.0;
/// For the numbers of the lines.
const NUMBERS: f32 = 40.0;
/// A window shows less than this, and drawing more would only take time.
const MOST_LETTERS: usize = 4000;

const NEED_ANOTHER: &str = "Copy the other text and come back here. Then you see both next to each other, and \
                            what is different is marked.";
const TOO_LONG: &str = "These texts are too long to compare.";

const NOTHING: &str = "There is no text on the clipboard that boomrust can change. Copy some, and come \
                       back here.";

/// The widest QR code here, with its border.
const CODE: f32 = 360.0;
/// How many pixels a copied one has at most. A mail or a document shows that well.
const COPIED_CODE: u32 = 1024;

/// What the list offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Offer {
    Text(TextChange),
    Code,
    /// With the text that was here before.
    Compare,
}

impl Offer {
    fn all() -> impl Iterator<Item = Self> {
        TextChange::ALL
            .into_iter()
            .map(Self::Text)
            .chain([Self::Code, Self::Compare])
    }

    fn name(self) -> &'static str {
        match self {
            Self::Text(change) => change.name(),
            Self::Code => "Show as QR code",
            Self::Compare => "Compare with another text",
        }
    }
}

/// What became of the text.
enum Made {
    Text(String),
    Code {
        image: Arc<RenderImage>,
        /// In points, so that each square has whole pixels.
        side: f32,
    },
    /// It is still looking for what is different.
    Comparing,
    Compared(Rc<Comparison>),
}

pub struct ChangeWindow {
    outside: Shared,
    pub(super) search: Entity<SearchField>,
    /// What was on the clipboard, and what became of it here.
    copied: Option<String>,
    text: String,
    /// What was here before something else was copied, with its changes.
    before: Option<String>,
    comparing: Task<()>,
    /// Both texts fill the window. The list is back when this ends.
    compares: bool,
    /// The lines of both, and which of the differences the user went to.
    lines: ListState,
    place: Option<usize>,
    shown: Vec<Offer>,
    /// In `shown`.
    marked: usize,
    /// What the marked line makes of the text, or why it can't.
    result: Result<Made, String>,
    /// Pixels for each point.
    scale: f32,
    problem: Option<String>,
    scroll: ScrollHandle,
    /// Reads the clipboard. A newer one takes its place.
    looking: Task<()>,
    /// Before that, nobody knows whether there is a text.
    has_looked: bool,
}

impl ChangeWindow {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| SearchField::new("Search what to do", window, cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.marked = 0;
            this.find(cx);
        })
        .detach();
        let home = search.read(cx).focus.clone();
        keep_focus(&home, window, cx);
        // The user may have copied something else meanwhile.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.scale = window.scale_factor();
                this.look(cx);
            }
        })
        .detach();
        let mut this = Self {
            outside,
            search,
            copied: None,
            text: String::new(),
            before: None,
            comparing: Task::ready(()),
            compares: false,
            lines: ListState::new(0, ListAlignment::Top, px(200.0)),
            place: None,
            shown: Vec::new(),
            marked: 0,
            result: Ok(Made::Text(String::new())),
            scale: window.scale_factor(),
            problem: None,
            scroll: ScrollHandle::new(),
            looking: Task::ready(()),
            has_looked: false,
        };
        this.look(cx);
        this.find(cx);
        this
    }

    pub fn hear(&mut self, message: &ToWindow, cx: &mut Context<Self>) {
        match message {
            ToWindow::Close => cx.quit(),
            // It was already in front, so nothing else tells about it.
            ToWindow::ComeForward => self.look(cx),
            _ => {}
        }
    }

    /// Takes what is copied now. What was done to the same text before stays.
    fn look(&mut self, cx: &mut Context<Self>) {
        let read = self.outside.copied_text();
        let reading = cx.background_executor().spawn(async move { read() });
        self.looking = cx.spawn(async move |this, cx| {
            let copied = reading.await;
            // The window can be closed by now.
            let _ = this.update(cx, |this, cx| this.take(copied, cx));
        });
    }

    fn take(&mut self, copied: Option<String>, cx: &mut Context<Self>) {
        if copied != self.copied || !self.has_looked {
            self.has_looked = true;
            let text = copied.clone().unwrap_or_default();
            let before = std::mem::replace(&mut self.text, text);
            // Something without a text in between changes nothing.
            if self.copied.is_some() {
                self.before = Some(before);
            }
            self.copied = copied;
            self.problem = None;
            // The user copied it for this.
            self.compares = self.copied.is_some()
                && self.before.is_some()
                && self.shown.get(self.marked) == Some(&Offer::Compare);
            self.update(cx);
        }
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let wanted = self.search.read(cx).text().to_lowercase();
        let has_all = |offer: &Offer| {
            let name = offer.name().to_lowercase();
            wanted.split_whitespace().all(|word| name.contains(word))
        };
        self.shown = Offer::all().filter(has_all).collect();
        self.update(cx);
    }

    fn mark(&mut self, position: usize, cx: &mut Context<Self>) {
        self.marked = position.min(self.shown.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.marked);
        self.problem = None;
        self.update(cx);
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        let change = self.shown.get(self.marked).copied();
        self.result = match change {
            Some(Offer::Text(change)) => change.apply(&self.text).map(Made::Text),
            Some(Offer::Code) => self.draw_code(),
            Some(Offer::Compare) => self.compare(cx),
            None => Err("Nothing found".into()),
        };
        let description = match (change, &self.result) {
            (Some(change), Err(reason)) => format!("{}. {reason}", change.name()),
            (Some(change), Ok(_)) => change.name().into(),
            (None, _) => "Nothing found".into(),
        };
        self.search
            .update(cx, |search, _| search.description = description.into());
        cx.notify();
    }

    fn draw_code(&self) -> Result<Made, String> {
        if self.text.is_empty() {
            return Err("There is no text left.".into());
        }
        let picture = qr::code(&self.text, (CODE * self.scale) as u32)
            .ok_or("This text is too long for a QR code.")?;
        let (width, height) = picture.size();
        Ok(Made::Code {
            image: super::to_texture(width, height, picture.rgba()),
            side: width as f32 / self.scale,
        })
    }

    /// Finds what is different. That can take a moment.
    fn compare(&mut self, cx: &mut Context<Self>) -> Result<Made, String> {
        let Some(before) = self.before.clone() else {
            return Err(NEED_ANOTHER.into());
        };
        let text = self.text.clone();
        let work = cx.background_executor();
        let work = work.spawn(async move { Comparison::new(before, text) });
        self.comparing = cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                if !matches!(this.result, Ok(Made::Comparing)) {
                    return;
                }
                this.place = None;
                this.result = match result {
                    Some(result) => {
                        this.lines.reset(result.rows.len());
                        Ok(Made::Compared(Rc::new(result)))
                    }
                    None => {
                        this.compares = false;
                        Err(TOO_LONG.into())
                    }
                };
                cx.notify();
            });
        });
        Ok(Made::Comparing)
    }

    /// What the window shows instead of the list.
    fn compared(&self) -> Option<Rc<Comparison>> {
        match &self.result {
            Ok(Made::Compared(result)) if self.compares && self.copied.is_some() => {
                Some(result.clone())
            }
            _ => None,
        }
    }

    /// Goes to the next difference, or to the one before.
    fn go(&mut self, is_forward: bool, cx: &mut Context<Self>) {
        let Some(result) = self.compared() else {
            return;
        };
        let last = result.places.len().saturating_sub(1);
        let place = match (self.place, is_forward) {
            (None, _) => 0,
            (Some(place), true) => last.min(place + 1),
            (Some(place), false) => place.saturating_sub(1),
        };
        if let Some(row) = result.places.get(place) {
            self.place = Some(place);
            // With two lines before it, to see where it is.
            self.lines.scroll_to(gpui::ListOffset {
                item_ix: row.saturating_sub(2),
                offset_in_item: px(0.0),
            });
            cx.notify();
        }
    }

    fn can_go(&self) -> bool {
        let is_ready = self.result.is_ok() && !matches!(self.result, Ok(Made::Comparing));
        self.copied.is_some() && is_ready
    }

    /// The new text. A picture has none.
    fn new_text(&self) -> Option<&String> {
        match &self.result {
            Ok(Made::Text(text)) if self.copied.is_some() => Some(text),
            _ => None,
        }
    }

    /// Puts the new text or the code on the clipboard, and closes the window.
    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let copied = match &self.result {
            Ok(_) if self.copied.is_none() => return,
            Ok(Made::Text(new)) => self.outside.copy_text(new),
            Ok(Made::Comparing) => return,
            Ok(Made::Compared(_)) => {
                self.compares = true;
                return cx.notify();
            }
            // As sharp on every display.
            Ok(Made::Code { .. }) => match qr::code(&self.text, COPIED_CODE) {
                Some(picture) => self.outside.copy_picture(&picture),
                None => return,
            },
            Err(_) => return,
        };
        match copied {
            Ok(()) => window.remove_window(),
            Err(reason) => {
                self.problem = Some(format!("This could not be copied. {reason}"));
                cx.notify();
            }
        }
    }

    /// Goes on with the new text, for another change.
    fn go_on(&mut self, cx: &mut Context<Self>) {
        if let Some(new) = self.new_text() {
            self.text = new.clone();
            self.update(cx);
        }
    }

    fn start_over(&mut self, cx: &mut Context<Self>) {
        self.text = self.copied.clone().unwrap_or_default();
        self.update(cx);
    }

    fn row(
        &self,
        position: usize,
        offer: Offer,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_marked = position == self.marked;
        div()
            .id(("change", position))
            .debug_selector(move || format!("change {position}"))
            .role(Role::ListBoxOption)
            .aria_label(offer.name())
            .aria_selected(is_marked)
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.shown.len())
            .flex()
            .flex_none()
            .items_center()
            .h(px(ROW))
            .px(px(8.0))
            .rounded(px(CORNER))
            .map(|row| marked_row(row, is_marked, colors))
            .on_click(cx.listener(move |this, _, _, cx| this.mark(position, cx)))
            .child(offer.name())
            .into_any_element()
    }

    fn list(&self, colors: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown.iter().enumerate();
        let rows: Vec<_> = shown
            .map(|(position, offer)| self.row(position, *offer, colors, cx))
            .collect();
        div()
            .id("changes")
            .role(Role::ListBox)
            .aria_label("What to do")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .map(|list| {
                says_marked(
                    list,
                    self.shown.get(self.marked).map(|change| change.name()),
                )
            })
            .flex()
            .flex_col()
            .flex_none()
            .w(px(LIST))
            .h_full()
            .px(px(8.0))
            .pb(px(8.0))
            .children(rows)
    }

    fn preview(&self, colors: Colors) -> impl IntoElement {
        let shown = match &self.result {
            Ok(Made::Text(new)) => words("result", start_of(new))
                .text_color(colors.text)
                // Spaces at the beginning of a line are easier to compare like this.
                .font_family(platform::text::fixed_width())
                .text_size(px(SMALL))
                .into_any_element(),
            Ok(Made::Code { image, side }) => div()
                .id("code")
                .debug_selector(|| "code".into())
                .role(Role::Image)
                .aria_label("QR code with the text")
                .size(px(*side))
                .rounded(px(CORNER))
                .overflow_hidden()
                .child(controls::image(image.clone(), ObjectFit::Fill).size(px(*side)))
                .into_any_element(),
            Ok(Made::Comparing) => div().into_any_element(),
            Ok(Made::Compared(result)) => {
                let count = words("result", count(result));
                count.text_color(colors.text).into_any_element()
            }
            Err(reason) => words("result", reason.clone())
                .text_color(colors.quiet)
                .into_any_element(),
        };
        div()
            .id("preview")
            .overflow_y_scroll()
            .flex_1()
            .min_w_0()
            .h_full()
            .px(px(16.0))
            // In line with the list.
            .pt(px(8.0))
            .pb(px(16.0))
            .border_l_1()
            .border_color(colors.line)
            .child(shown)
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let hint = match self.result {
            Ok(Made::Code { .. }) => format!("{} copies the picture", symbols("enter")),
            Ok(Made::Comparing | Made::Compared(_)) => {
                format!("{} shows both texts", symbols("enter"))
            }
            _ => format!(
                "{} copies, {} goes on with the new text",
                symbols("enter"),
                symbols("shift-enter")
            ),
        };
        let is_changed = self.copied.as_ref().is_some_and(|text| *text != self.text);
        let again = button("again", "Start Over", colors)
            .px(px(12.0))
            .on_click(cx.listener(|this, _, _, cx| this.start_over(cx)));
        let copy = dimmed(!self.can_go(), colors, |colors| {
            let name = match self.result {
                Ok(Made::Comparing | Made::Compared(_)) => "Compare",
                _ => "Copy",
            };
            main_button("copy", name, colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx)))
        });
        div()
            .flex_none()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(colors.line)
            .children(self.problem.clone().map(|problem| alert(problem, colors)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        words("hint", hint)
                            .flex_1()
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    )
                    .children(is_changed.then_some(again))
                    .child(copy),
            )
    }
}

/// How many differences there are, in words.
fn count(result: &Comparison) -> String {
    match result.places.len() {
        0 if result.is_same() => "Both texts are the same.".into(),
        0 => "All lines are the same. Only the line breaks are different.".into(),
        _ if result.is_rough => "Most of the two texts is different.".into(),
        1 => "1 difference".into(),
        count => format!("{count} differences"),
    }
}

/// Both texts next to each other.
impl ChangeWindow {
    fn side(
        &self,
        line: Option<(usize, Line)>,
        row: Row,
        is_old: bool,
        colors: Colors,
    ) -> impl IntoElement {
        let is_same = matches!(row, Row::Same(..));
        // Not only the color says it.
        let (sign, color) = match (is_same, is_old) {
            (true, _) => ("", colors.quiet),
            (false, true) => ("−", colors.error),
            (false, false) => ("+", colors.good),
        };
        let (part, behind) = colors.difference(color);
        let side = div()
            .flex()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .px(px(8.0))
            .py(px(2.0));
        let Some((number, line)) = line else {
            return side;
        };
        let marks = line.marks.into_iter().map(|mark| (mark, part));
        side.when(!is_same, |side| side.bg(behind))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .justify_end()
                    .w(px(NUMBERS))
                    .text_color(colors.quiet)
                    .child((number + 1).to_string()),
            )
            .child(div().flex_none().w(px(8.0)).text_color(color).child(sign))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(StyledText::new(line.text).with_highlights(marks)),
            )
    }

    fn line(&self, position: usize, colors: Colors) -> AnyElement {
        let Some(result) = self.compared() else {
            return div().into_any_element();
        };
        let Some(row) = result.rows.get(position).copied() else {
            return div().into_any_element();
        };
        let [old, new] = result.sides(row);
        let side = |line: &Option<Line>| {
            line.as_ref()
                .map_or("nothing", |line| &line.text)
                .to_owned()
        };
        let spoken = match row {
            Row::Same(..) => side(&new),
            _ => format!("Different. Before: {}. Now: {}", side(&old), side(&new)),
        };
        let place = self.place.and_then(|place| result.places.get(place));
        let is_here = place == Some(&position);
        controls::spoken(div().id(("line", position)), spoken)
            .debug_selector(move || format!("line {position}"))
            .flex()
            .w_full()
            .border_l_2()
            .border_color(match is_here {
                true => colors.focus,
                false => gpui::transparent_black(),
            })
            .child(self.side(row.in_old().zip(old), row, true, colors))
            .child(self.side(row.in_new().zip(new), row, false, colors))
            .into_any_element()
    }

    fn lines(&self, colors: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let name = |id, name| {
            words(id, name)
                .flex_1()
                .px(px(16.0))
                .py(px(8.0))
                .text_size(px(SMALL))
                .text_color(colors.quiet)
        };
        let lines =
            cx.processor(move |this: &mut Self, position, _, _| this.line(position, colors));
        let search = self.search.read(cx);
        div()
            .id("lines")
            .role(Role::Group)
            .aria_label("Both texts")
            // The search field is not there now, so the keys belong here.
            .key_context(SEARCH)
            .track_focus(&search.focus)
            .tab_stop(true)
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .border_b_1()
                    .border_color(colors.line)
                    .child(name("before", "Copied first"))
                    .child(name("now", "Copied last")),
            )
            .child(
                gpui::list(self.lines.clone(), lines)
                    .flex_1()
                    .font_family(platform::text::fixed_width())
                    .text_size(px(SMALL)),
            )
    }

    fn below_lines(&self, result: &Comparison, colors: Colors, cx: &mut Context<Self>) -> Div {
        let last = result.places.len().saturating_sub(1);
        let is_first = self.place.unwrap_or(0) == 0;
        let is_last = result.places.is_empty() || self.place == Some(last);
        let hint = match self.place {
            Some(place) if !result.is_rough => {
                format!("Difference {} of {}", place + 1, result.places.len())
            }
            _ => count(result),
        };
        let step = |id, name, is_off, is_forward| {
            dimmed(is_off, colors, |colors| {
                button(id, name, colors)
                    .px(px(12.0))
                    .on_click(cx.listener(move |this, _, _, cx| this.go(is_forward, cx)))
            })
        };
        let back = button("back", "Back", colors)
            .px(px(12.0))
            .on_click(cx.listener(|this, _, _, cx| this.go_back(cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(colors.line)
            .child(
                message("differences", hint, Urgency::WhenQuiet)
                    .flex_1()
                    .text_size(px(SMALL))
                    .text_color(colors.quiet),
            )
            .child(back)
            .child(step("previous", "Previous", is_first, false))
            .child(step("next", "Next", is_last, true))
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        self.compares = false;
        cx.notify();
    }
}

fn start_of(text: &str) -> String {
    match text.char_indices().nth(MOST_LETTERS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}

impl Render for ChangeWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        platform::graphics::tidy_soon();
        let colors = Colors::of(window);
        // On a Mac, its three buttons are on the left.
        let left = if cfg!(target_os = "macos") {
            88.0
        } else {
            16.0
        };
        let compared = self.compared();
        let bar = title_bar()
            .h(px(BAR))
            .pl(px(left))
            .pr(px(16.0 + window_buttons_width(window, cx)))
            .map(|bar| match compared.is_some() {
                true => bar.child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Compare Texts"),
                ),
                false => bar.child(div().flex().flex_1().occlude().child(self.search.clone())),
            });
        let bottom = match &compared {
            Some(result) => self.below_lines(result, colors, cx),
            None => self.bottom(colors, cx),
        };
        let body = div().flex().flex_1().min_h_0();
        let body = if compared.is_some() {
            body.child(self.lines(colors, cx))
        } else if self.copied.is_some() {
            body.child(self.list(colors, cx))
                .child(self.preview(colors))
        } else if !self.has_looked {
            body
        } else {
            body.items_center()
                .justify_center()
                .px(px(64.0))
                .child(message("nothing", NOTHING, Urgency::WhenQuiet).text_color(colors.quiet))
        };
        let page = root(colors)
            .key_context(CHANGE)
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                if this.compares {
                    this.go_back(cx);
                } else {
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| {
                if this.compares {
                    this.go(true, cx);
                } else {
                    this.mark(this.marked + 1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| {
                if this.compares {
                    this.go(false, cx);
                } else {
                    this.mark(this.marked.saturating_sub(1), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CopyMarked, window, cx| this.copy(window, cx)))
            .on_action(cx.listener(|this, _: &CopyPlain, _, cx| this.go_on(cx)))
            .child(
                frame::round(div(), window, true, true)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(bar)
                    .child(body)
                    .child(bottom),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{TestAppContext, VisualTestContext, size};

    use super::*;
    use crate::ui::{
        keys::bind,
        stand_in::{StandIn, check_controls, keys, press},
    };

    type Opened<'a> = (Entity<ChangeWindow>, Rc<StandIn>, &'a mut VisualTestContext);

    fn open<'a>(cx: &'a mut TestAppContext, text: Option<&str>) -> Opened<'a> {
        cx.update(bind);
        let outside = StandIn::new();
        *outside.from_outside.borrow_mut() = text.map(Into::into);
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| ChangeWindow::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        cx.run_until_parked();
        (view, outside, cx)
    }

    fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
        let name: &'static str = crate::ui::controls::text_name(text).leak();
        cx.debug_bounds(name).is_some()
    }

    #[gpui::test]
    fn the_new_text_is_seen_and_copied(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(cx, Some("b\na"));
        assert!(sees(cx, "B\nA"));
        cx.simulate_input("sort");
        assert!(sees(cx, "a\nb"));
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["a\nb"]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn changes_follow_each_other(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, Some("b\na"));
        keys(cx, "shift-enter");
        cx.simulate_input("sort");
        keys(cx, "shift-enter");
        view.update(cx, |view, _| assert_eq!(view.text, "A\nB"));
        // Coming back with the same text on the clipboard loses nothing.
        view.update(cx, |view, cx| view.hear(&ToWindow::ComeForward, cx));
        view.update(cx, |view, _| assert_eq!(view.text, "A\nB"));
        view.update(cx, |view, cx| view.start_over(cx));
        view.update(cx, |view, _| assert_eq!(view.text, "b\na"));
        // Something else was copied.
        *outside.from_outside.borrow_mut() = Some("d\nc".into());
        view.update(cx, |view, cx| view.hear(&ToWindow::ComeForward, cx));
        cx.run_until_parked();
        assert!(sees(cx, "c\nd"));
        *outside.fails.borrow_mut() = true;
        keys(cx, "enter");
        assert!(sees(cx, "This could not be copied. it is only a test"));
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn what_can_not_be_done_says_why(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, Some("[1,"));
        cx.simulate_input("format json");
        assert!(sees(cx, "This JSON is not complete."));
        keys(cx, "enter shift-enter");
        view.update(cx, |view, _| assert_eq!(view.text, "[1,"));
        cx.simulate_input(" now");
        assert!(sees(cx, "Nothing found"));
        keys(cx, "down up enter");
        assert!(outside.copied_text.borrow().is_empty());
    }

    #[gpui::test]
    fn a_text_becomes_a_code(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, Some("https://example.com"));
        cx.simulate_input("upper");
        keys(
            cx,
            "shift-enter backspace backspace backspace backspace backspace",
        );
        cx.simulate_input("qr");
        let code = cx.debug_bounds("code").unwrap();
        assert_eq!(code.size.width, code.size.height);
        assert!(code.size.width > px(CODE * 0.8) && code.right() < px(WIDTH));
        assert!(code.bottom() < px(HEIGHT));
        // There is no text to go on with.
        keys(cx, "shift-enter");
        view.update(cx, |view, _| assert_eq!(view.text, "HTTPS://EXAMPLE.COM"));
        keys(cx, "enter");
        assert!(outside.copied_text.borrow().is_empty());
        let copied = outside.copied.borrow();
        assert_eq!(qr::codes(&copied[0]), ["HTTPS://EXAMPLE.COM"]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn two_texts_are_compared(cx: &mut TestAppContext) {
        let first = "one\ntwo\nthree\nfour\nfive";
        let (view, outside, cx) = open(cx, Some(first));
        cx.simulate_input("compare");
        assert!(sees(cx, NEED_ANOTHER));
        keys(cx, "enter");
        view.update(cx, |view, _| assert!(!view.compares));
        // A picture is no text, and the first one stays.
        let copy = |cx: &mut VisualTestContext, text: Option<&str>| {
            *outside.from_outside.borrow_mut() = text.map(Into::into);
            view.update(cx, |view, cx| view.hear(&ToWindow::ComeForward, cx));
            cx.run_until_parked();
        };
        copy(cx, None);
        assert!(sees(cx, NOTHING));
        copy(cx, Some("one\n2\nthree\nfour\nfive\nsix"));
        assert!(sees(cx, "2 differences"));
        let [old, new] = ["line 0", "line 5"].map(|name| cx.debug_bounds(name).unwrap());
        assert!(old.top() < new.top() && new.bottom() < px(HEIGHT) && new.right() <= px(WIDTH));
        check_controls(cx, 3);
        keys(cx, "down");
        assert!(sees(cx, "Difference 1 of 2"));
        keys(cx, "down down");
        assert!(sees(cx, "Difference 2 of 2"));
        keys(cx, "up");
        assert!(sees(cx, "Difference 1 of 2"));
        // Nothing here changes the clipboard.
        keys(cx, "enter shift-enter");
        assert!(outside.copied_text.borrow().is_empty());
        keys(cx, "escape");
        assert!(cx.debug_bounds("line 0").is_none() && sees(cx, "2 differences"));
        keys(cx, "enter");
        assert!(cx.debug_bounds("line 0").is_some());
        copy(cx, Some("one\r\n2\nthree\nfour\nfive\nsix"));
        assert!(sees(
            cx,
            "All lines are the same. Only the line breaks are different."
        ));
        keys(cx, "down escape");
        cx.simulate_input(" now");
        keys(cx, "backspace backspace backspace backspace");
        assert_eq!(cx.windows().len(), 1);
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn too_long_texts_are_not_compared(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, Some("one"));
        cx.simulate_input("compare");
        *outside.from_outside.borrow_mut() = Some("\n".repeat(300_000));
        view.update(cx, |view, cx| view.look(cx));
        cx.run_until_parked();
        assert!(sees(cx, TOO_LONG));
        view.update(cx, |view, _| assert!(!view.compares && !view.can_go()));
    }

    #[gpui::test]
    fn a_text_can_be_too_long_for_a_code(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(cx, Some(&"long ".repeat(2000)));
        cx.simulate_input("qr");
        assert!(sees(cx, "This text is too long for a QR code."));
        keys(cx, "enter");
        assert!(outside.copied.borrow().is_empty());
        check_controls(cx, 1);
    }

    #[gpui::test]
    fn without_text_it_says_what_to_do(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, None);
        assert!(sees(cx, NOTHING));
        keys(cx, "enter shift-enter down");
        assert!(outside.copied_text.borrow().is_empty());
        *outside.from_outside.borrow_mut() = Some("one".into());
        view.update(cx, |view, cx| view.look(cx));
        cx.run_until_parked();
        assert!(!sees(cx, NOTHING) && sees(cx, "one"));
    }

    #[gpui::test]
    fn a_program_that_answers_late_stops_nothing(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, None);
        assert!(sees(cx, NOTHING));
        // It does not say that while it does not know.
        view.update(cx, |view, cx| {
            view.has_looked = false;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(!sees(cx, NOTHING));
        // Only the last look counts.
        view.update(cx, |view, cx| {
            view.look(cx);
            *outside.from_outside.borrow_mut() = Some("new".into());
            view.look(cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |view, _| assert_eq!(view.text, "new"));
    }

    #[gpui::test]
    fn the_marks_stay_in_the_list(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx, Some("a b"));
        keys(cx, "up");
        view.update(cx, |view, _| assert_eq!(view.marked, 0));
        for _ in 0..30 {
            keys(cx, "down");
        }
        view.update(cx, |view, _| {
            assert_eq!(view.marked, TextChange::ALL.len() + 1);
        });
        let row = cx.debug_bounds("change 17").unwrap();
        assert!(row.bottom() < px(HEIGHT));
        let first = cx.debug_bounds("change 14").unwrap();
        cx.simulate_click(first.center(), gpui::Modifiers::default());
        view.update(cx, |view, _| assert_eq!(view.marked, 14));
        press(cx, "tab");
        check_controls(cx, 1);
    }

    #[test]
    fn a_long_text_is_cut_between_letters() {
        assert_eq!(start_of("é"), "é");
        let long = start_of(&"é".repeat(MOST_LETTERS + 1));
        assert_eq!(long.chars().count(), MOST_LETTERS + 1);
        assert!(long.ends_with('…'));
    }
}
