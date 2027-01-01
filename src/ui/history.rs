//! The window with what was copied before, and the one with the last captures. The menu bar process keeps the list and sends it here, again
//! each time it changes. This one copies an entry and closes.

use std::{collections::HashMap, ops::Range, sync::Arc};

use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, ObjectFit, RenderImage, Role, ScrollStrategy,
    SharedString, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};

use super::{
    controls::{
        self, BAR, CORNER, Colors, INNER_CORNER, Look, SMALL, Urgency, alert, button, dimmed,
        icon_button, keep_focus, marked_row, message, root, says_marked, title_bar, window_buttons,
        window_buttons_width, words,
    },
    frame, icons,
    keys::{
        CloseWindow, CopyMarked, CopyPlain, EditMarked, HISTORY, MarkNext, MarkPrevious, PinMarked,
        RemoveMarked, SEARCH, ShowCode, symbols,
    },
    outside::Shared,
    search_field::{Changed, SearchField},
};
use crate::core::{
    history::{self, Content, Entry, Search, Source},
    link,
    message::{Act, FromWindow, ToWindow},
    qr,
    vault::Key,
};

pub const WIDTH: f32 = 560.0;
pub const HEIGHT: f32 = 560.0;
/// The height of a row, and the size of its preview. Captures are told apart by how they look.
const ROW: f32 = 56.0;
const PREVIEW: (f32, f32) = (40.0, 40.0);
const TALL_ROW: f32 = 88.0;
const WIDE_PREVIEW: (f32, f32) = (112.0, 72.0);
/// More than a window shows at once.
const MOST_PREVIEWS: usize = 60;
/// Longer lines are cut anyway.
const LONGEST_LINE: usize = 160;

/// The widest QR code, with its border.
const CODE: f32 = 400.0;

/// An entry as a QR code, in place of the list.
struct Code {
    title: SharedString,
    image: Arc<RenderImage>,
    /// In points, so that each square has whole pixels.
    side: f32,
}

/// `None` while it is loading, or if it can't be shown.
type Preview = Option<Arc<RenderImage>>;

pub struct HistoryWindow {
    outside: Shared,
    source: Source,
    /// With the last captures it is not shown, but the list uses its keys.
    pub(super) search: Entity<SearchField>,
    /// `None` until the list has arrived.
    entries: Option<Vec<Entry>>,
    key: Option<Key>,
    /// The entries that are shown, pinned ones first, by their place in the list.
    shown: Vec<usize>,
    /// The number of the entry that Return copies.
    marked: Option<u64>,
    /// Where the pointer was seen last, on an entry.
    pointer: Option<gpui::Point<gpui::Pixels>>,
    previews: HashMap<u64, Preview>,
    problem: Option<String>,
    code: Option<Code>,
    scroll: UniformListScrollHandle,
}

impl HistoryWindow {
    pub fn new(
        outside: Shared,
        source: Source,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| SearchField::new("Search what you copied", window, cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.marked = None;
            this.find(cx);
        })
        .detach();
        let home = search.read(cx).focus.clone();
        keep_focus(&home, window, cx);
        Self {
            outside,
            source,
            search,
            entries: None,
            key: None,
            shown: Vec::new(),
            marked: None,
            pointer: None,
            previews: HashMap::new(),
            problem: None,
            code: None,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn hear(&mut self, message: ToWindow, cx: &mut Context<Self>) {
        match message {
            ToWindow::HistoryRefused(reason) => self.problem = Some(reason),
            ToWindow::Close => cx.quit(),
            _ => {}
        }
        cx.notify();
    }

    pub fn show(&mut self, key: Key, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.key = Some(key);
        self.entries = Some(entries);
        self.find(cx);
    }

    fn all(&self) -> &[Entry] {
        self.entries.as_deref().unwrap_or_default()
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        self.code = None;
        let search = Search::new(self.search.read(cx).text());
        // Where the mark was, for when its entry is gone.
        let before = self.position().unwrap_or(0);
        let found = |pinned: bool| {
            let all = self.all().iter().enumerate();
            let some = all.filter(move |(_, entry)| entry.is_pinned == pinned);
            some.filter(|(_, entry)| search.finds(entry))
                .map(|(at, _)| at)
        };
        self.shown = found(true).chain(found(false)).collect();
        let now = self.position().unwrap_or(before);
        self.mark(now, cx);
    }

    fn entry(&self, position: usize) -> Option<&Entry> {
        self.all().get(*self.shown.get(position)?)
    }

    /// Of the marked entry, in what is shown.
    fn position(&self) -> Option<usize> {
        let marked = self.marked?;
        let is_it = |at: &usize| self.all().get(*at).is_some_and(|entry| entry.id == marked);
        self.shown.iter().position(is_it)
    }

    /// Marks the last one if there are not as many.
    fn mark(&mut self, position: usize, cx: &mut Context<Self>) {
        let position = position.min(self.shown.len().saturating_sub(1));
        self.set_mark(position, cx);
        self.scroll
            .scroll_to_item(position, ScrollStrategy::Nearest);
    }

    fn set_mark(&mut self, position: usize, cx: &mut Context<Self>) {
        let entry = self.entry(position);
        let description = entry.map(title).unwrap_or_default();
        self.marked = entry.map(|entry| entry.id);
        self.search
            .update(cx, |search, _| search.description = description);
        cx.notify();
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.problem = None;
        self.code = None;
        let now = self.position().unwrap_or(0);
        self.mark(now.saturating_add_signed(by), cx);
    }

    fn marked(&self) -> Option<&Entry> {
        self.entry(self.position()?)
    }

    /// Puts it on the clipboard, and closes the window.
    fn copy(&mut self, id: u64, is_plain: bool, window: &mut Window, cx: &mut Context<Self>) {
        let entry = self.all().iter().find(|entry| entry.id == id);
        let (Some(entry), Some(key)) = (entry, &self.key) else {
            return;
        };
        match copy(&self.outside, self.source, key, entry, is_plain) {
            Ok(()) => window.remove_window(),
            Err(reason) => {
                self.problem = Some(reason);
                cx.notify();
            }
        }
    }

    /// Opens a picture in the editor, and closes the window.
    fn edit(&mut self, id: u64, window: &mut Window) {
        self.outside
            .send(FromWindow::History(self.source, Act::Edit(id)));
        window.remove_window();
    }

    fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        self.problem = None;
        // The new list comes back from the menu bar.
        self.outside.send(FromWindow::History(self.source, act));
        cx.notify();
    }

    fn pin(&mut self, id: u64, is_pinned: bool, cx: &mut Context<Self>) {
        let act = if is_pinned { Act::Unpin } else { Act::Pin };
        self.act(act(id), cx);
    }

    fn show_code(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        let entry = self.all().iter().find(|entry| entry.id == id);
        let Some((title, Content::Text(text, _))) =
            entry.map(|entry| (title(entry), &entry.content))
        else {
            return;
        };
        let scale = window.scale_factor();
        match qr::code(text, (CODE * scale) as u32) {
            Some(picture) => {
                let (width, height) = picture.size();
                self.code = Some(Code {
                    title,
                    image: super::to_texture(width, height, picture.rgba()),
                    side: width as f32 / scale,
                });
            }
            None => self.problem = Some("This text is too long for a QR code.".into()),
        }
        cx.notify();
    }

    fn show_marked_code(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.code.take().is_none()
            && let Some(id) = self.marked().map(|entry| entry.id)
        {
            self.show_code(id, window, cx);
        }
        cx.notify();
    }

    /// Goes back to the list, or closes the window.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.code.take().is_none() {
            window.remove_window();
        } else {
            // The button that was pressed is gone.
            let search = self.search.read(cx).focus.clone();
            window.focus(&search, cx);
        }
        cx.notify();
    }

    fn code(code: &Code, colors: Colors) -> Div {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .items_center()
            .justify_center()
            .gap(px(12.0))
            .px(px(16.0))
            .child(
                div()
                    .id("code")
                    .debug_selector(|| "code".into())
                    .role(Role::Image)
                    .aria_label(format!("QR code: {}", code.title))
                    .rounded(px(CORNER))
                    .overflow_hidden()
                    .child(
                        controls::image(code.image.clone(), ObjectFit::Fill).size(px(code.side)),
                    ),
            )
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_color(colors.quiet)
                    .child(code.title.clone()),
            )
    }

    /// Loads the previews of these rows, and forgets others if there are too many.
    fn load(&mut self, rows: &Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let is_picture = |entry: &&Entry| matches!(entry.content, Content::Picture(_));
        let wanted = rows.clone().filter_map(|row| self.entry(row));
        let wanted: Vec<u64> = wanted.filter(is_picture).map(|entry| entry.id).collect();
        if self.previews.len() > MOST_PREVIEWS {
            for (_, old) in self.previews.extract_if(|id, _| !wanted.contains(id)) {
                if let Some(old) = old {
                    let _ = window.drop_image(old);
                }
            }
        }
        for id in wanted {
            if self.previews.contains_key(&id) {
                continue;
            }
            let Some(key) = self.key.clone() else {
                return;
            };
            self.previews.insert(id, None);
            let (load, source) = (self.outside.preview(), self.source);
            let loading = cx
                .background_executor()
                .spawn(async move { load(source, &key, id) });
            cx.spawn(async move |this, cx| {
                let Some(picture) = loading.await else {
                    return;
                };
                let (width, height) = picture.size();
                let image = super::to_texture(width, height, picture.rgba());
                let _ = this.update(cx, |this, cx| {
                    this.previews.insert(id, Some(image));
                    cx.notify();
                });
            })
            .detach();
        }
    }

    fn row(&self, position: usize, colors: Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = self.entry(position)?;
        let (id, is_pinned) = (entry.id, entry.is_pinned);
        let is_marked = self.marked == Some(id);
        let (around, colors) = (colors, colors.on_marked(is_marked));
        let is_capture = self.source == Source::Recent;
        let (height, (wide, high)) = match is_capture {
            true => (TALL_ROW, WIDE_PREVIEW),
            false => (ROW, PREVIEW),
        };
        let sign = |shape| {
            div()
                .flex()
                .flex_none()
                .w(px(wide))
                .h(px(high))
                .items_center()
                .justify_center()
                .rounded(px(INNER_CORNER))
                .bg(colors.control)
                .child(icons::icon(shape, colors.quiet))
        };
        let sign = match (&entry.content, self.previews.get(&id)) {
            (Content::Picture(_), Some(Some(preview))) => div()
                .flex_none()
                .w(px(wide))
                .h(px(high))
                .rounded(px(INNER_CORNER))
                .overflow_hidden()
                .bg(colors.control)
                .child(controls::image(preview.clone(), ObjectFit::Contain)),
            _ => sign(self::sign(entry)),
        };
        let title = title(entry);
        let ago = history::ago(self.outside.now().saturating_sub(entry.time));
        let is_text = matches!(entry.content, Content::Text(..));
        let buttons = is_marked.then(|| {
            let pin = if is_pinned { "Unpin" } else { "Pin" };
            let look = if is_pinned { Look::Chosen } else { Look::Bare };
            div()
                .flex()
                .flex_none()
                .gap(px(4.0))
                .when(is_text, |buttons| {
                    buttons.child(
                        icon_button(
                            "code",
                            icons::QR_CODE,
                            "Show as QR Code",
                            Look::Bare,
                            colors,
                        )
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.show_code(id, window, cx);
                            },
                        )),
                    )
                })
                .when(!is_text, |buttons| {
                    buttons.child(
                        icon_button("edit", icons::PEN, "Edit", Look::Bare, colors).on_click(
                            cx.listener(move |this, _, window, cx| {
                                cx.stop_propagation();
                                this.edit(id, window);
                            }),
                        ),
                    )
                })
                .when(!is_capture, |buttons| {
                    buttons.child(icon_button("pin", icons::PIN, pin, look, colors).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.pin(id, is_pinned, cx);
                        }),
                    ))
                })
                .child(
                    icon_button("remove", icons::DELETE, "Remove", Look::Bare, colors).on_click(
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.act(Act::Remove(id), cx);
                        }),
                    ),
                )
        });
        let row = div()
            .id(("entry", position))
            .debug_selector(move || format!("entry {position}"))
            .role(Role::ListBoxOption)
            .aria_label(title.clone())
            .aria_description(if is_pinned {
                format!("{ago}, pinned")
            } else {
                ago.clone()
            })
            .aria_selected(is_marked)
            // There the list has the keyboard, and not a search field.
            .when(is_marked && is_capture, |row| row.aria_active_descendant())
            .aria_position_in_set(position + 1)
            .aria_size_of_set(self.shown.len())
            .flex()
            .items_center()
            .gap(px(12.0))
            .w_full()
            .h(px(height))
            .px(px(8.0))
            .rounded(px(CORNER))
            .map(|row| marked_row(row, is_marked, around))
            // Not when the list moves below a pointer that rests, or the window opens there. Then the
            // system tells where the pointer is, as if it had moved.
            .on_mouse_move(
                cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                    let before = this.pointer.replace(event.position);
                    let has_moved = before.is_some_and(|before| before != event.position);
                    if has_moved && this.marked != Some(id) {
                        this.set_mark(position, cx);
                    }
                }),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.copy(id, false, window, cx)))
            .child(sign)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(title))
                    .child(
                        div()
                            .text_size(px(SMALL))
                            .text_color(colors.quiet)
                            .truncate()
                            .child(note(entry, &ago)),
                    ),
            )
            .children(buttons)
            .when(is_pinned && !is_marked, |row| {
                row.child(icons::icon(icons::PIN, colors.focus))
            });
        Some(row.into_any_element())
    }

    fn list(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let area = div().flex().flex_col().flex_1().min_h_0().px(px(8.0));
        if self.shown.is_empty() {
            // Until the list has arrived there is nothing to say.
            let text = self.entries.as_ref().map(|all| match self.source {
                Source::Recent => "Nothing yet. What you capture from now on appears here.",
                Source::Copied if all.is_empty() => {
                    "Nothing yet. What you copy from now on appears here."
                }
                Source::Copied => "Nothing found",
            });
            let mut area = area;
            if self.source == Source::Recent {
                // Escape still has to arrive somewhere.
                area = area.track_focus(&self.search.read(cx).focus);
            }
            return area.items_center().justify_center().children(
                text.map(|text| {
                    message("empty", text, Urgency::WhenQuiet).text_color(colors.quiet)
                }),
            );
        }
        let rows = cx.processor(move |this: &mut Self, rows: Range<usize>, window, cx| {
            this.load(&rows, window, cx);
            rows.filter_map(|row| this.row(row, colors, cx)).collect()
        });
        area.child(
            div()
                .id("entries")
                .role(Role::ListBox)
                .aria_label(match self.source {
                    Source::Copied => "What you copied",
                    Source::Recent => self.source.title(),
                })
                .when(self.source == Source::Recent, |list| {
                    let search = self.search.read(cx);
                    // It has no search field, so the keys belong to the list.
                    list.key_context(SEARCH)
                        .track_focus(&search.focus)
                        .tab_stop(true)
                        .aria_description(search.description.clone())
                })
                .when(self.source == Source::Copied, |list| {
                    says_marked(list, self.marked().map(title))
                })
                .size_full()
                .child(
                    uniform_list("rows", self.shown.len(), rows)
                        .track_scroll(&self.scroll)
                        .size_full(),
                ),
        )
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let can_clear = self.all().iter().any(|entry| !entry.is_pinned);
        let is_code = self.code.is_some();
        let hint = if is_code {
            format!("Point a camera at it. {} goes back.", symbols("escape"))
        } else if self.source == Source::Recent {
            format!(
                "{} copies, {} edits. Gone when boomrust quits.",
                symbols("enter"),
                symbols("cmd-e")
            )
        } else {
            format!(
                "{} copies, {} without formatting",
                symbols("enter"),
                symbols("shift-enter")
            )
        };
        let back = button("back", "Back", colors)
            .px(px(12.0))
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)));
        let clear = match self.source {
            Source::Copied => "Clear History",
            Source::Recent => "Clear All",
        };
        let clear = dimmed(!can_clear, colors, |colors| {
            button("clear", clear, colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, _, cx| this.act(Act::Clear, cx)))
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
                    .justify_between()
                    .gap(px(16.0))
                    .child(
                        words("hint", hint)
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    )
                    .child(if is_code {
                        back.into_any_element()
                    } else {
                        clear.into_any_element()
                    }),
            )
    }
}

/// Puts it on the clipboard again.
pub(super) fn copy(
    outside: &Shared,
    source: Source,
    key: &Key,
    entry: &Entry,
    is_plain: bool,
) -> Result<(), String> {
    let done = match &entry.content {
        Content::Text(text, look) => {
            let cleans = || outside.settings_file().load().settings.clean_links;
            match link::cleaned(text).filter(|_| cleans()) {
                // The formatting would still have the whole link.
                Some(link) => outside.copy_text(&link),
                None => outside.copy_with_look(text, look.as_ref().filter(|_| !is_plain)),
            }
        }
        Content::Picture(_) => outside
            .kept_picture(source, key, entry.id)
            .ok_or_else(|| super::GONE.to_string())
            .and_then(|picture| outside.copy_picture(&picture)),
    };
    done.map_err(|reason| format!("This could not be copied. {reason}"))
}

/// Shows what kind of thing it is.
pub(super) fn sign(entry: &Entry) -> &'static str {
    match &entry.content {
        Content::Picture(_) => icons::IMAGE,
        Content::Text(text, _) if history::is_link(text) => icons::LINK,
        Content::Text(..) => icons::TEXT,
    }
}

/// The first line of the row, and what screen readers say.
pub(super) fn title(entry: &Entry) -> SharedString {
    match &entry.content {
        Content::Text(text, _) => history::line(text, LONGEST_LINE).into(),
        Content::Picture(kept) => format!("Picture, {} × {}", kept.width, kept.height).into(),
    }
}

pub(super) fn note(entry: &Entry, ago: &str) -> String {
    let size = match &entry.content {
        Content::Picture(_) => String::new(),
        Content::Text(text, _) => match text.trim().lines().count() {
            0 | 1 => String::new(),
            lines => format!("{lines} lines, "),
        },
    };
    format!("{size}{ago}")
}

impl Render for HistoryWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        crate::platform::graphics::tidy_soon();
        let colors = Colors::of(window);
        // On a Mac, its three buttons are on the left.
        let left = if cfg!(target_os = "macos") {
            88.0
        } else {
            16.0
        };
        let right = 16.0 + window_buttons_width(window, cx);
        let bar = title_bar()
            .h(px(BAR))
            .pl(px(left))
            .pr(px(right))
            .child(match self.source {
                Source::Copied => div().flex().flex_1().occlude().child(self.search.clone()),
                Source::Recent => div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.source.title()),
            });
        let page = root(colors)
            .key_context(HISTORY)
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &ShowCode, window, cx| {
                this.show_marked_code(window, cx);
            }))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &CopyMarked, window, cx| {
                if let Some(id) = this.marked().map(|entry| entry.id) {
                    this.copy(id, false, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CopyPlain, window, cx| {
                if let Some(id) = this.marked().map(|entry| entry.id) {
                    this.copy(id, true, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PinMarked, _, cx| {
                if let Some((id, is_pinned)) =
                    this.marked().map(|entry| (entry.id, entry.is_pinned))
                    && this.source == Source::Copied
                {
                    this.pin(id, is_pinned, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &EditMarked, window, _| {
                let marked = this.marked();
                let picture = marked.filter(|entry| matches!(entry.content, Content::Picture(_)));
                if let Some(id) = picture.map(|entry| entry.id) {
                    this.edit(id, window);
                }
            }))
            .on_action(cx.listener(|this, _: &RemoveMarked, _, cx| {
                if let Some(id) = this.marked().map(|entry| entry.id) {
                    this.act(Act::Remove(id), cx);
                }
            }))
            .child(
                frame::round(div(), window, true, true)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(bar)
                    .child(match &self.code {
                        Some(code) => Self::code(code, colors),
                        None => self.list(colors, cx),
                    })
                    .child(self.bottom(colors, cx)),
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
    use crate::{
        core::{
            history::{Kept, Look as Formatting},
            settings::{Change, Switch},
        },
        ui::{
            controls::ANNOUNCED,
            keys::bind,
            outside::Outside,
            stand_in::{StandIn, check_controls, keys, press},
        },
    };

    const HTML: &[u8] = b"<b>Tea</b>";

    fn entry(id: u64, is_pinned: bool, content: Content) -> Entry {
        Entry {
            id,
            // An hour before the time of the stand-in for each.
            time: 1_000_000_u64.saturating_sub(id * 3600),
            is_pinned,
            content,
        }
    }

    fn text(id: u64, text: &str) -> Entry {
        entry(id, false, Content::Text(text.into(), None))
    }

    fn picture(id: u64) -> Entry {
        let kept = Kept {
            width: 30,
            height: 20,
            size: 100,
            mark: id,
        };
        entry(id, false, Content::Picture(kept))
    }

    fn some() -> Vec<Entry> {
        let tea = Some(Formatting::Html(HTML.into()));
        vec![
            text(1, "Bread\nand butter"),
            entry(2, false, Content::Text("Tea".into(), tea)),
            picture(4),
            picture(5),
            entry(
                6,
                true,
                Content::Text("https://example.com/tea".into(), None),
            ),
        ]
    }

    type Opened<'a> = (
        Entity<HistoryWindow>,
        Rc<StandIn>,
        &'a mut VisualTestContext,
    );

    fn open(cx: &mut TestAppContext, entries: Option<Vec<Entry>>) -> Opened<'_> {
        open_from(Source::Copied, cx, entries)
    }

    fn open_from(
        source: Source,
        cx: &mut TestAppContext,
        entries: Option<Vec<Entry>>,
    ) -> Opened<'_> {
        cx.update(bind);
        let outside = StandIn::new();
        let shared: Shared = outside.clone();
        let (view, cx) =
            cx.add_window_view(|window, cx| HistoryWindow::new(shared, source, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        if let Some(entries) = entries {
            view.update(cx, |view, cx| view.show(Key::new().unwrap(), entries, cx));
        }
        cx.run_until_parked();
        (view, outside, cx)
    }

    fn shown(view: &Entity<HistoryWindow>, cx: &mut VisualTestContext) -> (Vec<u64>, Option<u64>) {
        view.read_with(cx, |view, _| {
            let ids = view.shown.iter().map(|at| view.all()[*at].id);
            (ids.collect(), view.marked)
        })
    }

    #[gpui::test]
    fn typing_finds_and_return_copies(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, Some(some()));
        assert_eq!(shown(&view, cx), (vec![6, 1, 2, 4, 5], Some(6)));
        cx.simulate_input("TEA");
        assert_eq!(shown(&view, cx), (vec![6, 2], Some(6)));
        keys(cx, "down down down");
        assert_eq!(shown(&view, cx).1, Some(2), "it stops at the last one");
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["Tea"]);
        assert_eq!(*outside.look.borrow(), Some(Formatting::Html(HTML.into())));
        assert!(cx.windows().is_empty(), "it closes after that");
    }

    #[gpui::test]
    fn shift_leaves_the_formatting_out(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(cx, Some(some()));
        cx.simulate_input("tea");
        keys(cx, "down");
        keys(cx, "shift-enter");
        assert_eq!(*outside.copied_text.borrow(), ["Tea"]);
        assert_eq!(*outside.look.borrow(), None);
    }

    #[gpui::test]
    fn tracking_is_left_out_only_if_the_user_wants_that(cx: &mut TestAppContext) {
        const LINK: &str = "https://example.com/tea?id=7&utm_source=news";
        for (on, copied) in [(false, LINK), (true, "https://example.com/tea?id=7")] {
            let look = Some(Formatting::Html(HTML.into()));
            let link = entry(1, false, Content::Text(LINK.into(), look));
            let (_, outside, cx) = open(cx, Some(vec![link]));
            let change = Change::Switch(Switch::CleanLinks, on);
            outside.settings_file().save(&change).unwrap();
            keys(cx, "enter");
            assert_eq!(*outside.copied_text.borrow(), [copied]);
            assert_eq!(outside.look.borrow().is_some(), !on);
        }
    }

    #[gpui::test]
    fn an_entry_can_be_shown_as_a_code(cx: &mut TestAppContext) {
        let long = text(3, &"long ".repeat(2000));
        let (view, outside, cx) = open(cx, Some(vec![text(1, "Bread"), picture(4), long]));
        let is_shown = |cx: &mut VisualTestContext| cx.debug_bounds("code").is_some();
        let click = |cx: &mut VisualTestContext, name| {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_click(at, gpui::Modifiers::default());
        };
        click(cx, "Show as QR Code");
        assert!(is_shown(cx) && cx.debug_bounds("entry 0").is_none());
        let bounds = cx.debug_bounds("code").unwrap();
        assert!(bounds.size.width > px(300.0) && bounds.size.width == bounds.size.height);
        check_controls(cx, 1);
        click(cx, "Back");
        assert!(!is_shown(cx) && cx.debug_bounds("entry 0").is_some());
        // Escape goes back first, and typing goes on with the search.
        keys(cx, "cmd-k");
        assert!(is_shown(cx));
        keys(cx, "escape");
        assert!(!is_shown(cx) && cx.windows().len() == 1);
        keys(cx, "cmd-k");
        cx.simulate_input("x");
        assert!(!is_shown(cx));
        keys(cx, "backspace");

        keys(cx, "cmd-e");
        assert!(outside.sent.borrow().is_empty(), "a text is not edited");
        keys(cx, "down cmd-k");
        assert!(!is_shown(cx), "a picture has no code");
        keys(cx, "down cmd-k");
        assert!(!is_shown(cx));
        let problem = view.read_with(cx, |view, _| view.problem.clone());
        assert!(problem.unwrap().contains("too long"));
    }

    #[gpui::test]
    fn pictures_are_shown_and_copied(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, Some(some()));
        view.read_with(cx, |view, _| {
            assert!(matches!(view.previews.get(&4), Some(Some(_))));
            assert!(matches!(view.previews.get(&5), Some(None)));
        });
        let at = cx.debug_bounds("entry 3").unwrap().center();
        // The window may have opened below it.
        for _ in 0..2 {
            cx.simulate_mouse_move(at, None, gpui::Modifiers::default());
            assert_ne!(shown(&view, cx).1, Some(4));
        }
        let near = at + gpui::point(px(1.0), px(0.0));
        cx.simulate_mouse_move(near, None, gpui::Modifiers::default());
        assert_eq!(shown(&view, cx).1, Some(4));
        cx.simulate_click(at, gpui::Modifiers::default());
        assert_eq!(outside.copied.borrow().len(), 1);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn recent_captures_are_copied_and_edited(cx: &mut TestAppContext) {
        let some = || Some(vec![picture(4), picture(5), picture(6)]);
        let (view, outside, cx) = open_from(Source::Recent, cx, some());
        assert!(cx.debug_bounds("search").is_none());
        // Letters search nothing, and there are no pins.
        keys(cx, "x cmd-p down down cmd-backspace");
        assert_eq!(shown(&view, cx), (vec![4, 5, 6], Some(6)));
        // Edit, Remove and Clear All.
        check_controls(cx, 3);
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        assert!(tree.contains("Recent Captures") && tree.contains("Picture, 30 × 20"));
        keys(cx, "cmd-e");
        let sent =
            [Act::Remove(6), Act::Edit(6)].map(|act| FromWindow::History(Source::Recent, act));
        assert_eq!(*outside.sent.borrow(), sent);
        assert!(cx.windows().is_empty());

        let (_, outside, cx) = open_from(Source::Recent, cx, some());
        keys(cx, "enter");
        assert_eq!(outside.copied.borrow().len(), 1);
        assert!(cx.windows().is_empty());
        for entries in [None, Some(Vec::new())] {
            let (_, _, cx) = open_from(Source::Recent, cx, entries);
            keys(cx, "enter cmd-e escape");
            assert!(cx.windows().is_empty());
        }
    }

    #[gpui::test]
    fn the_keyboard_works_after_removing_with_a_button(cx: &mut TestAppContext) {
        let some = |ids: &[u64]| ids.iter().map(|id| picture(*id)).collect();
        let (view, outside, cx) = open_from(Source::Recent, cx, Some(some(&[4, 5])));
        // Past Edit.
        keys(cx, "tab tab");
        press(cx, "space");
        assert_eq!(
            *outside.sent.borrow(),
            [FromWindow::History(Source::Recent, Act::Remove(4))]
        );
        view.update(cx, |view, cx| view.show(Key::new().unwrap(), some(&[]), cx));
        cx.run_until_parked();
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn what_can_not_be_copied_is_explained(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, Some(vec![picture(5), text(1, "Bread")]));
        keys(cx, "enter");
        let problem = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.problem.clone());
        assert!(problem(cx).unwrap().contains("no longer there"));
        *outside.fails.borrow_mut() = true;
        keys(cx, "down");
        assert_eq!(problem(cx), None);
        keys(cx, "enter");
        assert!(problem(cx).unwrap().contains("only a test"));
        assert_eq!(cx.windows().len(), 1);
    }

    #[gpui::test]
    fn the_menu_bar_is_asked_to_change_the_list(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, Some(some()));
        keys(cx, "cmd-p down cmd-p down cmd-backspace");
        let click = |cx: &mut VisualTestContext, name| {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_click(at, gpui::Modifiers::default());
        };
        click(cx, "Remove");
        click(cx, "Pin");
        click(cx, "Clear History");
        let asked: Vec<_> = outside.sent.borrow().iter().cloned().collect();
        let right = [
            Act::Unpin(6),
            Act::Pin(1),
            Act::Remove(2),
            Act::Remove(2),
            Act::Pin(2),
            Act::Clear,
        ];
        assert_eq!(
            asked,
            right.map(|act| FromWindow::History(Source::Copied, act))
        );
        assert!(outside.copied_text.borrow().is_empty());

        // The new list keeps the mark, or its place if the entry is gone.
        let mut all = some();
        all[1].is_pinned = true;
        view.update(cx, |view, cx| view.show(Key::new().unwrap(), all, cx));
        assert_eq!(shown(&view, cx), (vec![2, 6, 1, 4, 5], Some(2)));
        view.update(cx, |view, cx| {
            view.show(
                Key::new().unwrap(),
                vec![text(1, "Bread"), text(3, "Jam")],
                cx,
            );
        });
        assert_eq!(shown(&view, cx), (vec![1, 3], Some(1)));
        view.update(cx, |view, cx| {
            view.hear(ToWindow::HistoryRefused("No room.".into()), cx);
        });
        assert!(view.read_with(cx, |view, _| view.problem.is_some()));
    }

    #[gpui::test]
    fn an_empty_list_says_so(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, None);
        assert!(cx.debug_bounds("entry 0").is_none());
        keys(cx, "enter");
        keys(cx, "cmd-p cmd-backspace down up");
        view.update(cx, |view, cx| {
            view.show(Key::new().unwrap(), Vec::new(), cx)
        });
        cx.run_until_parked();
        let nothing = "text: Nothing yet. What you copy from now on appears here.";
        assert!(cx.debug_bounds(nothing).is_some());
        view.update(cx, |view, cx| view.show(Key::new().unwrap(), some(), cx));
        cx.simulate_input("coffee");
        cx.run_until_parked();
        assert!(cx.debug_bounds("text: Nothing found").is_some());
        keys(cx, "enter");
        assert!(outside.sent.borrow().is_empty() && outside.copied_text.borrow().is_empty());
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn the_search_can_be_edited(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx, Some(some()));
        let text = |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, cx| view.search.read(cx).text().to_owned())
        };
        cx.simulate_input("ice tea");
        keys(
            cx,
            "home shift-right shift-right shift-right shift-right backspace",
        );
        assert_eq!(text(cx), "tea");
        assert_eq!(shown(&view, cx).0, [6, 2]);
        keys(cx, "end left delete cmd-a cmd-x");
        assert_eq!(text(cx), "");
        assert_eq!(shown(&view, cx).0.len(), 5);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("and\nbutter".into()));
        keys(cx, "cmd-v");
        assert_eq!(text(cx), "and butter");
        assert_eq!(shown(&view, cx).0, [1]);
    }

    #[gpui::test]
    fn only_what_is_seen_is_loaded(cx: &mut TestAppContext) {
        let many = (1..=400).map(|id| picture(id * 2)).collect();
        let (view, _, cx) = open(cx, Some(many));
        let loaded = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.previews.len());
        assert!(loaded(cx) < 20, "{}", loaded(cx));
        for _ in 0..399 {
            keys(cx, "down");
        }
        assert!(cx.debug_bounds("entry 399").is_some());
        assert!(loaded(cx) <= MOST_PREVIEWS + 20, "{}", loaded(cx));
    }

    #[gpui::test]
    fn everything_has_a_name_and_can_be_reached(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx, Some(some()));
        cx.simulate_accessibility_activation();
        ANNOUNCED.take();
        keys(cx, "down");
        let marked = view.read_with(cx, |view, _| view.marked().map(title));
        let told = ANNOUNCED.take();
        let is_it = |(text, _): &(String, Urgency)| Some(text.as_str()) == marked.as_deref();
        assert!(told.iter().any(is_it), "{told:?} without {marked:?}");
        // Three buttons of the marked entry, and the one that clears.
        check_controls(cx, 4);
        let tree = cx
            .update(|window, _| window.debug_a11y_tree_json())
            .unwrap();
        for part in [
            "SearchInput",
            "ListBoxOption",
            "Bread and butter",
            "1 h ago",
            "pinned",
        ] {
            assert!(tree.contains(part), "{part} is missing");
        }
    }
}
