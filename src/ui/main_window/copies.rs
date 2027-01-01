//! What was copied, in the area Clipboard: a list, and next to it the chosen one and what can be done with it.
//! Without the history, it is the text that is on the clipboard now, and the one before it.

use std::{collections::HashMap, ops::Range, sync::Arc};

use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, MouseButton, ObjectFit, PromptButton,
    PromptLevel, RenderImage, Role, ScrollStrategy, Stateful, Task, UniformListScrollHandle,
    Window, div, prelude::*, px, uniform_list,
};

use super::{Hub, MainWindow, captures::nothing, compare::Both, running::GAP};
use crate::{
    core::{
        change::TextChange,
        compare::Comparison,
        history::{Content, Entry, Search, Source, ago},
        message::{Act, FromWindow},
        picture::Picture,
        qr,
        settings::{Change, Switch},
        vault::Key,
    },
    platform,
    ui::{
        controls::{
            self, CARD_CORNER, CORNER, Colors, INNER_CORNER, Look, SMALL, Urgency, button, heading,
            icon_button, main_button, marked_row, message, pressable, says_marked, toggled, words,
        },
        history::{self, note, sign, title},
        icons,
        keys::{
            COPY_BOX, CopyMarked, CopyPlain, EditMarked, GoBack, MarkNext, MarkPrevious, PinMarked,
            RemoveMarked, SEARCH, STEP,
        },
        search_field::{Changed, SearchField},
        to_texture,
    },
};

const ROW: f32 = 48.0;
const PREVIEW: f32 = 36.0;
const LIST: f32 = 280.0;
/// In a narrow window, the card needs the room.
const LIST_NARROW: f32 = 208.0;
const NARROW: f32 = 900.0;
/// A change.
const CHIP: f32 = 28.0;
/// More than a window shows at once.
const MOST_PREVIEWS: usize = 60;
/// A card shows less than this, and drawing more would only take time.
const MOST_LETTERS: usize = 4000;
/// The widest QR code here, with its border.
const CODE: f32 = 240.0;
/// How many pixels a copied one has at most. A mail or a document shows that well.
const COPIED_CODE: u32 = 1024;

const FIRST: [TextChange; 7] = [
    TextChange::Upper,
    TextChange::Lower,
    TextChange::Sort,
    TextChange::Join,
    TextChange::Json,
    TextChange::CleanLink,
    TextChange::ToBase64,
];

const OFFER: &str = "boomrust can remember what you copy, so that you find it again. Nothing leaves this \
                     computer. What a password manager marks as secret is left out.";

/// What becomes of the chosen text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Form {
    #[default]
    AsItIs,
    /// Without its formatting.
    Plain,
    Changed(TextChange),
}

impl Form {
    fn name(self) -> &'static str {
        match self {
            Self::AsItIs => "As it is",
            Self::Plain => "Plain text",
            Self::Changed(change) => change.name(),
        }
    }
}

/// A QR code, and how wide it is in points, so that each square has whole pixels.
type Code = Result<(Arc<RenderImage>, f32), String>;

pub struct Copies {
    pub search: Entity<SearchField>,
    scroll: UniformListScrollHandle,
    /// By their place in the list, pinned ones first.
    shown: Vec<usize>,
    /// Without one it is the newest, or the first that was found.
    chosen: Option<u64>,
    form: Form,
    shows_more: bool,
    shows_code: bool,
    /// What `form` made of this entry, and its code.
    made: Option<((u64, Form), Result<String, String>)>,
    code: Option<Code>,
    /// `None` while it is loading, or if it can't be shown.
    previews: HashMap<u64, Option<Arc<RenderImage>>>,
    said: Option<Result<String, String>>,
    /// While the history is off: what was seen on the clipboard, the newest first.
    loose: Vec<Entry>,
    /// Whether the first of them is still there.
    is_there: bool,
    looking: Option<Task<()>>,
    /// The text that waits for another one.
    first: Option<(u64, String)>,
    comparing: Option<Task<()>>,
    pub(super) both: Option<Both>,
    asks: bool,
}

impl Copies {
    pub fn new(cx: &mut Context<MainWindow>) -> Self {
        let search = cx.new(|cx| SearchField::resting("Search what you copied", cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.copies.chosen = None;
            this.copies.start_over();
            this.find_copies(cx);
            this.copies.scroll.scroll_to_item(0, ScrollStrategy::Top);
        })
        .detach();
        Self {
            search,
            scroll: UniformListScrollHandle::new(),
            shown: Vec::new(),
            chosen: None,
            form: Form::default(),
            shows_more: false,
            shows_code: false,
            made: None,
            code: None,
            previews: HashMap::new(),
            said: None,
            loose: Vec::new(),
            is_there: false,
            looking: None,
            first: None,
            comparing: None,
            both: None,
            asks: false,
        }
    }

    /// For another entry.
    fn start_over(&mut self) {
        self.form = Form::default();
        self.shows_code = false;
        self.code = None;
        self.said = None;
    }
}

impl Hub {
    /// Some desktops can't do it, also when it is on. A text can still be changed there.
    pub fn has_history(&self) -> bool {
        self.settings.is_on(Switch::ClipboardHistory)
            && self
                .outside
                .tool_problem(Switch::ClipboardHistory)
                .is_none()
    }
}

fn text_of(entry: &Entry) -> Option<&str> {
    match &entry.content {
        Content::Text(text, _) => Some(text),
        Content::Picture(_) => None,
    }
}

fn start_of(text: &str) -> String {
    match text.char_indices().nth(MOST_LETTERS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}

impl MainWindow {
    fn all_copies<'a>(&'a self, cx: &'a App) -> &'a [Entry] {
        let hub = self.hub.read(cx);
        match &hub.copied {
            _ if !hub.has_history() => &self.copies.loose,
            Some((_, all)) => all,
            None => &[],
        }
    }

    pub(super) fn find_copies(&mut self, cx: &mut Context<Self>) {
        let search = Search::new(self.copies.search.read(cx).text());
        let all = self.all_copies(cx);
        let found = |is_pinned: bool| {
            let some = (0..).zip(all);
            some.filter(move |(_, entry)| entry.is_pinned == is_pinned)
                .filter(|(_, entry)| search.finds(entry))
                .map(|(at, _)| at)
        };
        self.copies.shown = found(true).chain(found(false)).collect();
        self.describe_copy(cx);
        cx.notify();
    }

    fn copy_at<'a>(&'a self, row: usize, cx: &'a App) -> Option<&'a Entry> {
        self.all_copies(cx).get(*self.copies.shown.get(row)?)
    }

    fn row_of(&self, id: u64, cx: &App) -> Option<usize> {
        let count = self.copies.shown.len();
        (0..count).find(|row| self.copy_at(*row, cx).is_some_and(|entry| entry.id == id))
    }

    /// Where the chosen one is.
    fn chosen_row(&self, cx: &App) -> usize {
        let chosen = self.copies.chosen.and_then(|id| self.row_of(id, cx));
        chosen.unwrap_or_else(|| {
            let has_words = !self.copies.search.read(cx).text().is_empty();
            // Pinned ones are above the newest.
            let newest = self.copies.shown.iter().position(|at| *at == 0);
            newest.filter(|_| !has_words).unwrap_or(0)
        })
    }

    fn chosen_copy<'a>(&'a self, cx: &'a App) -> Option<&'a Entry> {
        self.copy_at(self.chosen_row(cx), cx)
    }

    /// The keyboard is in the search, so that says what is chosen.
    fn describe_copy(&mut self, cx: &mut Context<Self>) {
        let title = self.chosen_copy(cx).map(title).unwrap_or_default();
        let search = self.copies.search.clone();
        search.update(cx, |search, _| search.description = title);
    }

    fn choose_copy(&mut self, row: usize, cx: &mut Context<Self>) {
        let id = self.copy_at(row, cx).map(|entry| entry.id);
        if id != self.copies.chosen {
            self.copies.start_over();
        }
        self.copies.chosen = id;
        self.copies.said = None;
        self.hub.update(cx, |hub, _| hub.refused = None);
        self.copies
            .scroll
            .scroll_to_item(row, ScrollStrategy::Nearest);
        self.describe_copy(cx);
        cx.notify();
    }

    fn step_copy(&mut self, by: isize, cx: &mut Context<Self>) {
        let last = self.copies.shown.len().saturating_sub(1);
        let row = self.chosen_row(cx).saturating_add_signed(by).min(last);
        self.choose_copy(row, cx);
    }

    /// Looks at the clipboard if nothing else tells what is there.
    pub(super) fn look_at_clipboard(&mut self, cx: &mut Context<Self>) {
        let hub = self.hub.read(cx);
        if hub.has_history() || !hub.settings.is_on(Switch::ChangeText) {
            self.copies.loose.clear();
            return;
        }
        let read = hub.outside.copied_text();
        let reading = cx.background_executor().spawn(async move { read() });
        self.copies.looking = Some(cx.spawn(async move |this, cx| {
            let copied = reading.await;
            let _ = this.update(cx, |this, cx| this.take_copied(copied, cx));
        }));
    }

    fn take_copied(&mut self, copied: Option<String>, cx: &mut Context<Self>) {
        self.copies.looking = None;
        cx.notify();
        let copied = copied.filter(|text| !text.is_empty());
        self.copies.is_there = copied.is_some();
        let Some(text) = copied else {
            return;
        };
        let loose = &mut self.copies.loose;
        if loose.first().and_then(text_of) == Some(&text) {
            return;
        }
        let entry = Entry {
            id: loose.iter().map(|entry| entry.id).max().unwrap_or(0) + 1,
            time: self.hub.read(cx).outside.now(),
            is_pinned: false,
            content: Content::Text(text.as_str().into(), None),
        };
        loose.retain(|old| text_of(old) != Some(&text));
        loose.insert(0, entry);
        // Two are enough to compare them, and boomrust remembers nothing unasked.
        loose.truncate(2);
        self.copies.chosen = None;
        self.copies.start_over();
        self.find_copies(cx);
    }

    /// The newest one, whatever was searched before.
    pub(super) fn show_newest_copy(&mut self, cx: &mut Context<Self>) {
        let search = self.copies.search.clone();
        search.update(cx, SearchField::clear);
        self.copies.chosen = None;
        self.copies.first = None;
        self.copies.both = None;
        self.copies.start_over();
        self.find_copies(cx);
        self.copies.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    fn say_copy(&mut self, what: Result<String, String>, cx: &mut Context<Self>) {
        // It stays the chosen one, even if something newer comes.
        self.copies.chosen = self.chosen_copy(cx).map(|entry| entry.id);
        self.copies.said = Some(what);
        cx.notify();
    }

    fn set_form(&mut self, form: Form, cx: &mut Context<Self>) {
        self.copies.form = form;
        self.copies.code = None;
        self.copies.said = None;
        cx.notify();
    }

    /// The chosen text with its change, or why there is none. `None` for a picture.
    fn made(&mut self, cx: &App) -> Option<Result<String, String>> {
        let entry = self.chosen_copy(cx)?;
        let (text, wanted) = (text_of(entry)?, (entry.id, self.copies.form));
        if let Some((_, made)) = self.copies.made.as_ref().filter(|(of, _)| *of == wanted) {
            return Some(made.clone());
        }
        let made = match self.copies.form {
            Form::AsItIs | Form::Plain => Ok(text.to_owned()),
            Form::Changed(change) => change.apply(text),
        };
        self.copies.made = Some((wanted, made.clone()));
        self.copies.code = None;
        Some(made)
    }

    /// Copies what the card shows.
    fn copy_chosen(&mut self, is_plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.copies.first.is_some() {
            return self.compare_with(self.chosen_row(cx), window, cx);
        }
        let Some(entry) = self.chosen_copy(cx).cloned() else {
            return;
        };
        let made = self.made(cx);
        let hub = self.hub.read(cx);
        let outside = &hub.outside;
        let failed = |reason: String| format!("This could not be copied. {reason}");
        let done = match (made, self.copies.form) {
            (Some(Err(_)), _) => return,
            (Some(Ok(text)), _) if self.copies.shows_code => match qr::code(&text, COPIED_CODE) {
                Some(code) => outside.copy_picture(&code).map_err(failed),
                None => return,
            },
            (Some(Ok(text)), Form::Changed(_)) => outside.copy_text(&text).map_err(failed),
            (Some(Ok(text)), _) if !hub.has_history() => outside.copy_text(&text).map_err(failed),
            (_, form) => match &hub.copied {
                Some((key, _)) => {
                    let is_plain = is_plain || form == Form::Plain;
                    history::copy(outside, Source::Copied, key, &entry, is_plain)
                }
                None => return,
            },
        };
        let what = match self.copies.shows_code {
            true => "Copied the code as a picture",
            false => "Copied",
        };
        self.say_copy(done.map(|()| what.into()), cx);
    }

    fn act_on_copy(&mut self, act: Act, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, _| {
            hub.refused = None;
            hub.outside.send(FromWindow::History(Source::Copied, act));
        });
    }

    fn pin_copy(&mut self, cx: &mut Context<Self>) {
        if !self.hub.read(cx).has_history() {
            return;
        }
        if let Some((id, is_pinned)) = self.chosen_copy(cx).map(|one| (one.id, one.is_pinned)) {
            self.copies.chosen = Some(id);
            self.copies.said = None;
            let act = if is_pinned { Act::Unpin } else { Act::Pin };
            self.act_on_copy(act(id), cx);
            cx.notify();
        }
    }

    fn remove_copy(&mut self, cx: &mut Context<Self>) {
        let row = self.chosen_row(cx);
        let Some(id) = self.copy_at(row, cx).map(|entry| entry.id) else {
            return;
        };
        if !self.hub.read(cx).has_history() || self.copies.first.is_some() {
            return;
        }
        let next = self.copy_at(row + 1, cx);
        let next = next.or(row.checked_sub(1).and_then(|row| self.copy_at(row, cx)));
        self.copies.chosen = next.map(|entry| entry.id);
        self.copies.start_over();
        self.copies.said = Some(Ok("Removed".into()));
        self.act_on_copy(Act::Remove(id), cx);
        cx.notify();
    }

    fn edit_copy(&mut self, cx: &mut Context<Self>) {
        let entry = self.chosen_copy(cx);
        let picture = entry.filter(|entry| text_of(entry).is_none());
        if let Some(id) = picture.map(|entry| entry.id) {
            self.act_on_copy(Act::Edit(id), cx);
        }
    }

    fn ask_to_clear_history(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.copies.asks, true) {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Clear the clipboard history?",
            Some("Pinned ones stay. The others can't be brought back."),
            &[
                PromptButton::ok("Clear History"),
                PromptButton::cancel("Cancel"),
            ],
            cx,
        );
        cx.spawn(async move |this, cx| {
            let is_sure = answer.await == Ok(0);
            let _ = this.update(cx, |this, cx| {
                this.copies.asks = false;
                if is_sure {
                    this.copies.chosen = None;
                    this.copies.start_over();
                    this.act_on_copy(Act::Clear, cx);
                }
            });
        })
        .detach();
    }

    /// Waits for the other text.
    fn begin_comparing(&mut self, cx: &mut Context<Self>) {
        let texts = self.all_copies(cx).iter().filter_map(text_of).count();
        if texts < 2 {
            let what = "Copy the other text, too. Then it is in this list, and you can choose it.";
            return self.say_copy(Ok(what.into()), cx);
        }
        let Some(id) = self.chosen_copy(cx).map(|entry| entry.id) else {
            return;
        };
        if let Some(Ok(text)) = self.made(cx) {
            self.copies.chosen = Some(id);
            self.copies.first = Some((id, text));
            self.copies.said = None;
            // The other one may not have these words.
            let search = self.copies.search.clone();
            search.update(cx, SearchField::clear);
            self.find_copies(cx);
        }
    }

    fn compare_with(&mut self, row: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(other), Some((id, first))) = (self.copy_at(row, cx), &self.copies.first) else {
            return;
        };
        let refused = match text_of(other) {
            _ if other.id == *id => Some("That is the same one. Choose another."),
            None => Some("That is a picture. Choose a text."),
            Some(_) => None,
        };
        if let Some(reason) = refused {
            self.copies.said = Some(Err(reason.into()));
            return cx.notify();
        }
        let time = |id: u64| self.all_copies(cx).iter().find(|one| one.id == id);
        let was_first = time(*id).is_none_or(|one| one.time <= other.time);
        let (first, other) = (first.clone(), text_of(other).unwrap_or_default().to_owned());
        let (old, new) = if was_first {
            (first, other)
        } else {
            (other, first)
        };
        let work = cx.background_executor();
        let work = work.spawn(async move { Comparison::new(old, new) });
        self.copies.comparing = Some(cx.spawn_in(window, async move |this, cx| {
            let result = work.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.copies.comparing = None;
                match result {
                    Some(result) => {
                        let both = Both::new(result, cx);
                        window.focus(&both.focus, cx);
                        this.copies.both = Some(both);
                    }
                    None => {
                        let reason = "These texts are too long to compare.";
                        this.copies.said = Some(Err(reason.into()));
                    }
                }
                cx.notify();
            });
        }));
    }

    pub(super) fn stop_comparing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.copies.first.take() {
            self.copies.chosen = Some(id);
        }
        self.copies.comparing = None;
        self.copies.both = None;
        self.copies.said = None;
        self.focus_copies(window, cx);
        cx.notify();
    }

    pub(super) fn focus_copies(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = self.copies.search.read(cx).focus.clone();
        window.focus(&focus, cx);
    }

    /// Loads the previews of these, and forgets others if there are too many.
    fn load_previews(&mut self, wanted: Vec<u64>, window: &mut Window, cx: &mut Context<Self>) {
        if self.copies.previews.len() > MOST_PREVIEWS {
            let old = self
                .copies
                .previews
                .extract_if(|id, _| !wanted.contains(id));
            for old in old.filter_map(|(_, old)| old) {
                let _ = window.drop_image(old);
            }
        }
        let hub = self.hub.read(cx);
        let Some(key) = hub.copied.as_ref().map(|(key, _)| key.clone()) else {
            return;
        };
        let load: fn(Source, &Key, u64) -> Option<Picture> = hub.outside.preview();
        for id in wanted {
            if self.copies.previews.contains_key(&id) {
                continue;
            }
            self.copies.previews.insert(id, None);
            let key = key.clone();
            let loading = cx.background_executor();
            let loading = loading.spawn(async move { load(Source::Copied, &key, id) });
            cx.spawn(async move |this, cx| {
                let Some(picture) = loading.await else {
                    return;
                };
                let (width, height) = picture.size();
                let image = to_texture(width, height, picture.rgba());
                let _ = this.update(cx, |this, cx| {
                    this.copies.previews.insert(id, Some(image));
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn preview_of(&self, entry: &Entry) -> Option<Arc<RenderImage>> {
        self.copies.previews.get(&entry.id)?.clone()
    }

    fn copy_row(&self, row: usize, colors: Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = self.copy_at(row, cx)?;
        let (is_chosen, is_pinned) = (row == self.chosen_row(cx), entry.is_pinned);
        let around = colors;
        let colors = colors.on_marked(is_chosen);
        let hub = self.hub.read(cx);
        let about = match (hub.has_history(), row) {
            (false, 0) if self.copies.is_there => "On the clipboard now".into(),
            (false, _) => "Copied before".into(),
            _ => note(entry, &ago(hub.outside.now().saturating_sub(entry.time))),
        };
        let look = div()
            .flex()
            .flex_none()
            .size(px(PREVIEW))
            .items_center()
            .justify_center()
            .rounded(px(INNER_CORNER))
            .overflow_hidden()
            .bg(colors.control);
        let look = match self.preview_of(entry) {
            Some(preview) => look.child(controls::image(preview, ObjectFit::Cover)),
            None => look.child(icons::icon(sign(entry), colors.quiet)),
        };
        let name = title(entry);
        let element = div()
            .id(("copy", row))
            .debug_selector(move || format!("copy {row}"))
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_description(if is_pinned {
                format!("{about}, pinned")
            } else {
                about.clone()
            })
            .aria_selected(is_chosen)
            .aria_position_in_set(row + 1)
            .aria_size_of_set(self.copies.shown.len())
            .flex()
            .items_center()
            .gap(px(8.0))
            .w_full()
            .h(px(ROW))
            .px(px(6.0))
            .rounded(px(CORNER))
            .map(|element| marked_row(element, is_chosen, around))
            // The arrow keys and typing go on in the search.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.focus_copies(window, cx);
                    if this.copies.first.is_some() {
                        this.compare_with(row, window, cx);
                        return;
                    }
                    this.choose_copy(row, cx);
                    if event.click_count() == 2 {
                        this.copy_chosen(false, window, cx);
                    }
                }),
            )
            .child(look)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(name))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(SMALL))
                            .text_color(colors.quiet)
                            .child(about),
                    ),
            )
            .when(is_pinned, |element| {
                element.child(icons::icon(icons::PIN, colors.focus))
            });
        Some(element.into_any_element())
    }

    fn copy_list(&self, colors: Colors, window: &Window, cx: &mut Context<Self>) -> Div {
        let wide = if window.viewport_size().width < px(NARROW) {
            LIST_NARROW
        } else {
            LIST
        };
        let has_history = self.hub.read(cx).has_history();
        let column = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(wide))
            .gap(px(8.0))
            .when(has_history, |column| {
                column.child(div().flex().flex_none().child(self.copies.search.clone()))
            });
        if self.copies.shown.is_empty() {
            let text = message("nothing", "Nothing found", Urgency::WhenQuiet);
            return column.child(text.px(px(8.0)).text_color(colors.quiet));
        }
        let rows = cx.processor(move |this: &mut Self, rows: Range<usize>, window, cx| {
            let chosen = this.chosen_row(cx);
            let seen = rows.clone().chain([chosen]);
            let seen = seen.filter_map(|row| this.copy_at(row, cx));
            let pictures = seen.filter(|entry| text_of(entry).is_none());
            let wanted = pictures.map(|entry| entry.id).collect();
            this.load_previews(wanted, window, cx);
            rows.filter_map(|row| this.copy_row(row, colors, cx))
                .collect()
        });
        let list = uniform_list("rows", self.copies.shown.len(), rows)
            .track_scroll(&self.copies.scroll)
            .size_full();
        let list = div()
            .id("copies")
            .debug_selector(|| "copies".into())
            .role(Role::ListBox)
            .aria_label("What you copied")
            .map(|list| says_marked(list, self.chosen_copy(cx).map(title)))
            .flex_1()
            .min_h_0()
            // Without a search, the keys belong to the list.
            .when(!has_history, |list| {
                let search = self.copies.search.read(cx);
                list.key_context(SEARCH)
                    .track_focus(&search.focus)
                    .tab_stop(true)
                    .rounded(px(CORNER))
                    .focus_visible(|list| colors.ring(list, colors.focus))
            })
            .child(list);
        column.child(list).when(!has_history, |column| {
            column.children(self.offer_history(colors, cx))
        })
    }

    /// `None` if this computer can't do it.
    fn offer_history(&self, colors: Colors, cx: &mut Context<Self>) -> Option<Div> {
        let outside = &self.hub.read(cx).outside;
        if outside.tool_problem(Switch::ClipboardHistory).is_some() {
            return None;
        }
        let turn_on = button("history-on", "Remember What I Copy", colors);
        // After what somebody came for.
        let turn_on = turn_on.tab_index(1).on_click(cx.listener(|this, _, _, cx| {
            this.save(&Change::Switch(Switch::ClipboardHistory, true), cx);
        }));
        Some(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .items_start()
                .gap(px(8.0))
                .child(
                    words("offer", OFFER)
                        .text_size(px(SMALL))
                        .text_color(colors.quiet),
                )
                .child(turn_on),
        )
    }

    /// What was done last, or what went wrong.
    fn copy_news(&self, colors: Colors, cx: &App) -> Stateful<Div> {
        let refused = self.hub.read(cx).refused.clone();
        let news = match (refused.as_ref(), &self.copies.said) {
            (Some(reason), _) | (None, Some(Err(reason))) => {
                let reason = reason.clone();
                message("copy-said", reason, Urgency::AtOnce).text_color(colors.error)
            }
            (None, Some(Ok(text))) => {
                message("copy-said", text.clone(), Urgency::WhenQuiet).text_color(colors.focus)
            }
            (None, None) => div().id("copy-said"),
        };
        // Always there, so that nothing moves when there is something to say.
        news.flex_none().min_h(px(18.0)).text_size(px(SMALL))
    }

    fn copy_box(colors: Colors) -> Stateful<Div> {
        div()
            .id("copied-text")
            .overflow_y_scroll()
            .flex_1()
            .min_h(px(64.0))
            .p(px(12.0))
            .rounded(px(CORNER))
            .bg(colors.list)
            .border_1()
            .border_color(colors.line)
    }

    /// The text as it would be copied, or its code.
    fn text_box(&mut self, colors: Colors, window: &Window, cx: &App) -> Stateful<Div> {
        let area = Self::copy_box(colors);
        let text = match self.made(cx) {
            Some(Ok(text)) => text,
            Some(Err(reason)) => {
                return area.child(words("result", reason).text_color(colors.quiet));
            }
            None => return area,
        };
        if self.copies.shows_code {
            let scale = window.scale_factor();
            let code = self.copies.code.get_or_insert_with(|| {
                let code = qr::code(&text, (CODE * scale) as u32);
                let code = code.ok_or("This text is too long for a QR code.")?;
                let (width, height) = code.size();
                let image = to_texture(width, height, code.rgba());
                Ok((image, width as f32 / scale))
            });
            return match code {
                Ok((image, side)) => area.flex().items_center().justify_center().child(
                    div()
                        .id("code")
                        .debug_selector(|| "code".into())
                        .role(Role::Image)
                        .aria_label("QR code with the text")
                        .flex_none()
                        .size(px(*side))
                        .rounded(px(INNER_CORNER))
                        .overflow_hidden()
                        .child(controls::image(image.clone(), ObjectFit::Fill).size(px(*side))),
                ),
                Err(reason) => area.child(words("result", reason.clone()).text_color(colors.quiet)),
            };
        }
        area.child(
            words("result", start_of(&text))
                // Spaces at the beginning of a line are easier to see like this.
                .font_family(platform::text::fixed_width())
                .text_size(px(SMALL)),
        )
    }

    fn forms(&self, has_look: bool, colors: Colors, cx: &mut Context<Self>) -> Div {
        let mut all = vec![Form::AsItIs];
        if has_look {
            all.push(Form::Plain);
        }
        all.extend(FIRST.map(Form::Changed));
        if self.copies.shows_more {
            let more = TextChange::ALL.into_iter();
            let more = more.filter(|change| !FIRST.contains(change));
            all.extend(more.map(Form::Changed));
        }
        let (now, count) = (self.copies.form, all.len());
        let chips: Vec<_> = all
            .iter()
            .enumerate()
            .map(|(at, form)| {
                let (form, is_on) = (*form, *form == now);
                let look = if is_on { Look::Here } else { Look::Plain };
                // The group has the focus, and the arrow keys go through it.
                pressable(form.name(), form.name(), look, colors)
                    .tab_stop(false)
                    .role(Role::RadioButton)
                    .aria_toggled(toggled(is_on))
                    .aria_position_in_set(at + 1)
                    .aria_size_of_set(count)
                    .h(px(CHIP))
                    .px(px(8.0))
                    .text_size(px(SMALL))
                    .child(form.name())
                    .on_click(cx.listener(move |this, _, _, cx| this.set_form(form, cx)))
            })
            .collect();
        let step = cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
            // Two keys can come before the next picture.
            let now = all.iter().position(|form| *form == this.copies.form);
            let at = now.unwrap_or(0);
            let to = match event.keystroke.key.as_str() {
                "left" | "up" => at + count - 1,
                "right" | "down" => at + 1,
                _ => return,
            };
            cx.stop_propagation();
            this.set_form(all[to % count], cx);
        });
        let shows_more = self.copies.shows_more;
        let more = if shows_more { "Less" } else { "More…" };
        let more = pressable("more", more, Look::Bare, colors)
            .role(Role::Button)
            .aria_expanded(shows_more)
            .h(px(CHIP))
            .px(px(8.0))
            .text_size(px(SMALL))
            .text_color(colors.focus)
            .child(more)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.copies.shows_more = !shows_more;
                cx.notify();
            }));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("Change it"))
                    .child(more),
            )
            .child(
                div()
                    .id("forms")
                    .debug_selector(|| "forms".into())
                    .role(Role::RadioGroup)
                    .aria_label(format!("Change it: {}", now.name()))
                    .key_context(COPY_BOX)
                    .focusable()
                    .tab_stop(true)
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .on_key_down(step)
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .rounded(px(CORNER))
                    .focus_visible(|group| colors.ring(group, colors.focus))
                    .children(chips),
            )
    }

    fn card_around(colors: Colors) -> Stateful<Div> {
        div()
            .id("chosen-copy")
            .role(Role::Group)
            .aria_label("The chosen one")
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(GAP))
            .p(px(16.0))
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(colors.line)
            .bg(colors.raised)
    }

    /// While the other text is being chosen.
    fn waiting_card(&self, first: &str, colors: Colors, cx: &mut Context<Self>) -> Stateful<Div> {
        let text = words("result", start_of(first))
            .font_family(platform::text::fixed_width())
            .text_size(px(SMALL));
        Self::card_around(colors)
            .child(
                message(
                    "compare-hint",
                    "Now choose the other text in the list",
                    Urgency::WhenQuiet,
                )
                .font_weight(FontWeight::SEMIBOLD),
            )
            .child(Self::copy_box(colors).child(text))
            .child(self.copy_news(colors, cx))
            .child(
                div().flex().flex_none().justify_end().child(
                    button("stop", "Cancel", colors).on_click(
                        cx.listener(|this, _, window, cx| this.stop_comparing(window, cx)),
                    ),
                ),
            )
    }

    fn copy_card(
        &mut self,
        entry: &Entry,
        colors: Colors,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let hub = self.hub.read(cx);
        let (has_history, can_change) = (hub.has_history(), hub.settings.is_on(Switch::ChangeText));
        let is_text = text_of(entry).is_some();
        let ago = ago(hub.outside.now().saturating_sub(entry.time)).to_lowercase();
        let about = match &entry.content {
            Content::Picture(_) => format!("{}, {ago}", title(entry)),
            Content::Text(text, _) => {
                let letters = match text.chars().count() {
                    1 => "1 letter".into(),
                    count => format!("{count} letters"),
                };
                match text.trim().lines().count() {
                    0 | 1 => format!("{letters}, {ago}"),
                    lines => format!("{lines} lines, {letters}, {ago}"),
                }
            }
        };
        let pin = if entry.is_pinned { "Unpin" } else { "Pin" };
        let look = if entry.is_pinned {
            Look::Chosen
        } else {
            Look::Bare
        };
        let top = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.0))
            .child(
                words("about", about)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(px(SMALL))
                    .text_color(colors.quiet),
            )
            .when(has_history, |top| {
                top.child(
                    icon_button("pin", icons::PIN, pin, look, colors)
                        .on_click(cx.listener(|this, _, _, cx| this.pin_copy(cx))),
                )
                .child(
                    icon_button("remove", icons::DELETE, "Remove", Look::Bare, colors)
                        .on_click(cx.listener(|this, _, _, cx| this.remove_copy(cx))),
                )
            });
        let has_look = matches!(&entry.content, Content::Text(_, Some(_)));
        let shown = match is_text {
            true => self.text_box(colors, window, cx),
            false => {
                let area = Self::copy_box(colors)
                    .flex()
                    .items_center()
                    .justify_center();
                match self.preview_of(entry) {
                    Some(image) => {
                        area.child(controls::image(image, ObjectFit::ScaleDown).size_full())
                    }
                    None => area.child(icons::icon(icons::IMAGE, colors.quiet)),
                }
            }
        };
        let shows_code = self.copies.shows_code;
        let forms = (is_text && can_change).then(|| self.forms(has_look, colors, cx));
        let is_broken = match self.made(cx) {
            Some(Err(_)) => true,
            Some(Ok(_)) => shows_code && matches!(self.copies.code, Some(Err(_))),
            None => false,
        };
        let tools = div().flex().flex_none().items_center().gap(px(8.0));
        let tools = if is_text {
            let code = if shows_code { "Show Text" } else { "QR Code" };
            tools
                .child(button("code-button", code, colors).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.copies.shows_code = !shows_code;
                        this.copies.code = None;
                        this.copies.said = None;
                        cx.notify();
                    },
                )))
                .when(can_change, |tools| {
                    tools.child(
                        button("compare", "Compare…", colors)
                            .on_click(cx.listener(|this, _, _, cx| this.begin_comparing(cx))),
                    )
                })
        } else {
            tools.child(
                button("edit", "Edit", colors)
                    .on_click(cx.listener(|this, _, _, cx| this.edit_copy(cx))),
            )
        };
        let copy = controls::dimmed(is_broken, colors, |colors| {
            main_button("copy", "Copy", colors)
                .px(px(16.0))
                .on_click(cx.listener(|this, _, window, cx| this.copy_chosen(false, window, cx)))
        });
        Self::card_around(colors)
            .child(top)
            .child(shown)
            .children(forms)
            .child(self.copy_news(colors, cx))
            .child(tools.child(div().flex_1()).child(copy))
    }

    /// What is at the end of the row with the parts.
    pub(super) fn clear_button(
        &self,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let can_clear = self.hub.read(cx).has_history()
            && self.copies.both.is_none()
            && self.all_copies(cx).iter().any(|entry| !entry.is_pinned);
        can_clear.then(|| {
            button("clear", "Clear History…", colors)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.ask_to_clear_history(window, cx);
                }))
                .into_any_element()
        })
    }

    pub(super) fn copies_page(
        &mut self,
        colors: Colors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if let Some(both) = &self.copies.both {
            return self.both(both, colors, cx);
        }
        let hub = self.hub.read(cx);
        let has_history = hub.has_history();
        let is_known = match has_history {
            true => hub.copied.is_some(),
            false => self.copies.looking.is_none(),
        };
        if self.all_copies(cx).is_empty() {
            let problem = hub.outside.tool_problem(Switch::ClipboardHistory);
            let can_change = hub.settings.is_on(Switch::ChangeText);
            let (name, text) = match (has_history, problem) {
                (true, _) => (
                    "Nothing copied yet",
                    "What you copy from now on appears here.",
                ),
                (false, Some(reason)) if !can_change => ("No list of copies", reason),
                _ => (
                    "No text on the clipboard",
                    "Copy some in any program and come back. Here you can sort its lines, compare \
                     it, and more.",
                ),
            };
            let offer = (!has_history).then(|| self.offer_history(colors, cx));
            let offer = offer.flatten();
            // The keyboard waits here for the first one.
            let focus = self.copies.search.read(cx).focus.clone();
            let page = div().track_focus(&focus).flex().flex_1();
            return page.when(is_known, |page| {
                let empty = nothing(icons::CLIPBOARD, name, text.into(), colors);
                let offer = offer.map(|offer| offer.max_w(px(360.0)).items_center().text_center());
                page.child(empty.children(offer))
            });
        }
        let card = match (self.copies.first.clone(), self.chosen_copy(cx).cloned()) {
            (Some((_, first)), _) => Some(self.waiting_card(&first, colors, cx)),
            (None, Some(entry)) => Some(self.copy_card(&entry, colors, window, cx)),
            (None, None) => None,
        };
        let waits = self.copies.first.is_some();
        div()
            .when(waits, |page| page.key_context(STEP))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.stop_comparing(window, cx)))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| this.step_copy(1, cx)))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| this.step_copy(-1, cx)))
            .on_action(
                cx.listener(|this, _: &CopyMarked, window, cx| this.copy_chosen(false, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &CopyPlain, window, cx| this.copy_chosen(true, window, cx)),
            )
            .on_action(cx.listener(|this, _: &PinMarked, _, cx| this.pin_copy(cx)))
            .on_action(cx.listener(|this, _: &RemoveMarked, _, cx| this.remove_copy(cx)))
            .on_action(cx.listener(|this, _: &EditMarked, _, cx| this.edit_copy(cx)))
            .flex()
            .flex_1()
            .min_h_0()
            .gap(px(16.0))
            .child(self.copy_list(colors, window, cx))
            .children(card)
    }
}
