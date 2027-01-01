//! The window with saved texts: a list on the left, and the text on the right. To change one, a name and
//! a field with several lines take their place. The main window has the same as a page.

mod page;

use gpui::{
    AnyElement, AnyWindowHandle, Context, Div, Entity, FocusHandle, PromptButton, PromptLevel,
    Role, ScrollHandle, Task, Window, div, prelude::*, px,
};

use super::{
    controls::{
        BAR, CORNER, Colors, SMALL, Urgency, alert, button, dimmed, main_button, marked_row,
        message, root, says_marked, title_bar, window_buttons, window_buttons_width, words,
    },
    frame,
    keys::{
        Cancel, CloseWindow, CopyMarked, EditMarked, GoBack, MarkNext, MarkPrevious, NewSnippet,
        RemoveMarked, SNIPPETS, Save, symbols,
    },
    outside::Shared,
    search_field::{Changed, SearchField},
    text_box::TextBox,
};
use crate::core::{
    message::ToWindow,
    snippets::{Edit, Snippet, SnippetFile},
};

pub const WIDTH: f32 = 720.0;
pub const HEIGHT: f32 = 480.0;
const LIST: f32 = 240.0;
const ROW: f32 = 32.0;

const EMPTY: &str = "Save texts here that you need again and again: an address, a signature, an \
                     answer. Not passwords, because the texts are not encrypted.";
const NOTHING: &str = "Nothing found.";
const CUT: &str = "The text is too long. Not everything of it is here.";
const PLACES: &str = "{date}, {time} and {clipboard} are filled in when you copy the snippet.";

/// The field for one snippet.
struct Editing {
    /// `None` for a new one.
    old: Option<Snippet>,
    name: Entity<SearchField>,
    text: Entity<TextBox>,
}

pub struct SnippetsWindow {
    outside: Shared,
    pub(super) search: Entity<SearchField>,
    file: SnippetFile,
    all: Vec<Snippet>,
    shown: Vec<Snippet>,
    /// In `shown`.
    marked: usize,
    editing: Option<Editing>,
    /// Reads the clipboard for a snippet that needs it.
    waiting: Option<Task<()>>,
    window: AnyWindowHandle,
    /// A question is open.
    asks: bool,
    /// It is a page of the main window, and stays when something was copied.
    is_page: bool,
    /// What was done last, on a page.
    said: Option<String>,
    /// Why the file can't be read. Nothing can be changed then.
    trouble: Option<String>,
    problem: Option<String>,
    scroll: ScrollHandle,
}

impl SnippetsWindow {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self::on_page(outside, window, cx);
        this.is_page = false;
        window.focus(&this.home(cx), cx);
        // A button that goes away takes the focus with it, and no key would work after that.
        cx.on_focus_lost(window, |this, window, cx| {
            let home = this.home(cx);
            window.focus(&home, cx);
        })
        .detach();
        let view = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            view.update(cx, |this, cx| {
                let is_free = !this.is_changed(cx);
                if !is_free {
                    this.ask_to_leave(true, window, cx);
                }
                is_free
            })
            .unwrap_or(true)
        });
        this
    }

    pub fn on_page(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| SearchField::resting("Search snippets", cx));
        cx.subscribe(&search, |this, _, _: &Changed, cx| {
            this.marked = 0;
            this.problem = None;
            this.said = None;
            this.find(cx);
        })
        .detach();
        let file = SnippetFile::beside(outside.settings_file().path());
        let mut this = Self {
            outside,
            search,
            file,
            all: Vec::new(),
            shown: Vec::new(),
            marked: 0,
            editing: None,
            waiting: None,
            window: window.window_handle(),
            asks: false,
            is_page: true,
            said: None,
            trouble: None,
            problem: None,
            scroll: ScrollHandle::new(),
        };
        this.look(cx);
        this
    }

    pub fn hear(&mut self, message: &ToWindow, cx: &mut Context<Self>) {
        match message {
            ToWindow::Close if self.is_changed(cx) => {
                let (window, this) = (self.window, cx.entity());
                cx.defer(move |cx| {
                    let _ = window.update(cx, |_, window, cx| {
                        this.update(cx, |this, cx| this.ask_to_leave(true, window, cx));
                    });
                });
            }
            ToWindow::Close => cx.quit(),
            // The file may have been changed in another program.
            ToWindow::ComeForward => self.look(cx),
            _ => {}
        }
    }

    pub fn home(&self, cx: &Context<Self>) -> FocusHandle {
        let field = self.editing.as_ref().map(|editing| &editing.name);
        field.unwrap_or(&self.search).read(cx).focus.clone()
    }

    /// Reads the file.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        match self.file.load() {
            Ok(all) => {
                self.all = all;
                self.trouble = None;
            }
            Err(reason) => {
                let path = self.file.path().display();
                self.all.clear();
                self.trouble = Some(format!("{path} can't be read. {reason}"));
            }
        }
        self.find(cx);
    }

    fn find(&mut self, cx: &mut Context<Self>) {
        let wanted = self.search.read(cx).text().to_lowercase();
        let has = |text: &str| {
            let text = text.to_lowercase();
            wanted.split_whitespace().all(|word| text.contains(word))
        };
        let all = self.all.iter().cloned();
        // Those with the words in their name come first.
        let (mut named, others): (Vec<_>, Vec<_>) = all
            .filter(|one| has(&format!("{} {}", one.name, one.text)))
            .partition(|one| has(&one.name));
        named.extend(others);
        self.shown = named;
        self.mark(self.marked, cx);
    }

    fn mark(&mut self, position: usize, cx: &mut Context<Self>) {
        self.marked = position.min(self.shown.len().saturating_sub(1));
        self.scroll.scroll_to_item(self.marked);
        let description = match self.shown.get(self.marked) {
            Some(snippet) => format!("{}: {}", snippet.name, snippet.text),
            None => NOTHING.into(),
        };
        self.search
            .update(cx, |search, _| search.description = description.into());
        cx.notify();
    }

    /// Puts the marked one on the clipboard, and closes the window.
    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snippet) = self.shown.get(self.marked) else {
            return;
        };
        // Only if it is needed, because macOS may ask the user about that.
        if !snippet.needs_copied() {
            return self.fill(&snippet.clone(), None, window, cx);
        }
        if self.waiting.is_some() {
            return;
        }
        let (snippet, read) = (snippet.clone(), self.outside.copied_text());
        let reading = cx.background_executor().spawn(async move { read() });
        self.waiting = Some(cx.spawn_in(window, async move |this, cx| {
            let copied = reading.await;
            // The window can be closed by now.
            let _ = this.update_in(cx, |this, window, cx| {
                this.waiting = None;
                // Closing it would lose what is being written.
                if this.editing.is_none() {
                    this.fill(&snippet, copied.as_deref(), window, cx);
                }
            });
        }));
    }

    fn fill(
        &mut self,
        snippet: &Snippet,
        copied: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = snippet.filled(self.outside.local_time(), copied);
        match self.outside.copy_text(&text) {
            Ok(()) if self.is_page => self.say(format!("Copied “{}”", snippet.name), cx),
            Ok(()) => window.remove_window(),
            Err(reason) => self.fail(&format!("This could not be copied. {reason}"), cx),
        }
    }

    fn say(&mut self, what: String, cx: &mut Context<Self>) {
        self.problem = None;
        self.said = Some(what);
        cx.notify();
    }

    fn fail(&mut self, problem: &str, cx: &mut Context<Self>) {
        self.problem = Some(problem.into());
        cx.notify();
    }

    fn edit(&mut self, old: Option<Snippet>, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() || self.trouble.is_some() {
            return;
        }
        self.problem = None;
        self.said = None;
        let (name, text) = match &old {
            Some(old) => (&*old.name, &*old.text),
            None => ("", ""),
        };
        let name = cx.new(|cx| SearchField::for_name("Name", name, window, cx));
        let text = cx.new(|cx| TextBox::new("Text", "The text to copy", text, cx));
        cx.observe(&text, |_, _, cx| cx.notify()).detach();
        self.editing = Some(Editing { old, name, text });
        cx.notify();
    }

    fn edit_marked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(snippet) = self.shown.get(self.marked).cloned() {
            self.edit(Some(snippet), window, cx);
        }
    }

    /// What is in the fields now. `None` without a text.
    fn edited(&self, cx: &Context<Self>) -> Option<Snippet> {
        let editing = self.editing.as_ref()?;
        let text = editing.text.read(cx).text();
        let name = editing.name.read(cx).text();
        if text.trim().is_empty() {
            return None;
        }
        // In the file, a name can be longer than boomrust would make it.
        let old = editing.old.as_ref().filter(|old| old.name == name);
        Some(match old {
            Some(old) => Snippet {
                name: old.name.clone(),
                text: text.into(),
            },
            None => Snippet::new(name, text),
        })
    }

    /// Whether something would be lost.
    pub fn is_changed(&self, cx: &Context<Self>) -> bool {
        let Some(editing) = &self.editing else {
            return false;
        };
        match &editing.old {
            Some(_) => self.edited(cx) != editing.old,
            None => self.edited(cx).is_some(),
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(new), Some(editing)) = (self.edited(cx), &self.editing) else {
            return;
        };
        let edit = match &editing.old {
            Some(old) => Edit::Change(old.clone(), new.clone()),
            None => Edit::Add(new.clone()),
        };
        if let Err(reason) = self.file.save(&edit) {
            self.fail(&format!("This could not be saved. {reason}"), cx);
            return;
        }
        // The new one may not fit what was searched.
        self.search.update(cx, SearchField::clear);
        self.leave(window, cx);
        self.look(cx);
        let place = self.shown.iter().position(|one| *one == new);
        self.mark(place.unwrap_or_default(), cx);
        self.say("Saved".into(), cx);
    }

    /// Back to the list.
    fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editing = None;
        self.problem = None;
        window.focus(&self.home(cx), cx);
        cx.notify();
    }

    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_none() {
            if !self.is_page {
                window.remove_window();
            }
        } else if self.is_changed(cx) {
            self.ask_to_leave(false, window, cx);
        } else {
            self.leave(window, cx);
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_changed(cx) {
            self.ask_to_leave(true, window, cx);
        } else {
            window.remove_window();
        }
    }

    pub fn ask_to_leave(&mut self, closes: bool, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.asks, true) {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Discard your changes?",
            Some("This snippet is not saved yet."),
            &[PromptButton::ok("Discard"), PromptButton::cancel("Cancel")],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let leaves = answer.await == Ok(0);
            let _ = this.update_in(cx, |this, window, cx| {
                this.asks = false;
                if leaves {
                    this.leave(window, cx);
                    if closes {
                        window.remove_window();
                    }
                }
            });
        })
        .detach();
    }

    fn ask_to_remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let marked = self.shown.get(self.marked).cloned();
        let (Some(snippet), None) = (marked, &self.editing) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete “{}”?", snippet.name),
            Some("It can't be brought back."),
            &[PromptButton::ok("Delete"), PromptButton::cancel("Cancel")],
            cx,
        );
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                let _ = this.update(cx, |this, cx| {
                    this.problem = None;
                    let done = format!("Deleted “{}”", snippet.name);
                    let result = this.file.save(&Edit::Remove(snippet));
                    this.look(cx);
                    match result {
                        Ok(()) => this.say(done, cx),
                        Err(reason) => {
                            this.fail(&format!("This could not be deleted. {reason}"), cx);
                        }
                    }
                });
            }
        })
        .detach();
    }

    fn row(
        &self,
        position: usize,
        snippet: &Snippet,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_marked = position == self.marked;
        div()
            .id(("snippet", position))
            .debug_selector(move || format!("snippet {position}"))
            .role(Role::ListBoxOption)
            .aria_label(snippet.name.clone())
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
            .on_click(
                cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                    this.said = None;
                    this.mark(position, cx);
                    if event.click_count() == 2 {
                        this.copy(window, cx);
                    }
                }),
            )
            .child(div().truncate().child(snippet.name.clone()))
            .into_any_element()
    }

    fn list(&self, colors: Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown.iter().enumerate();
        let rows: Vec<_> = shown
            .map(|(position, snippet)| self.row(position, snippet, colors, cx))
            .collect();
        div()
            .id("snippets")
            .role(Role::ListBox)
            .aria_label("Snippets")
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .map(|list| {
                says_marked(
                    list,
                    self.shown
                        .get(self.marked)
                        .map(|snippet| snippet.name.clone()),
                )
            })
            .flex()
            .flex_col()
            .map(|list| match self.is_page {
                true => list.flex_1().min_h_0(),
                false => list
                    .flex_none()
                    .w(px(LIST))
                    .h_full()
                    .px(px(8.0))
                    .pb(px(8.0)),
            })
            .children(rows)
    }

    fn preview(&self, colors: Colors) -> impl IntoElement {
        let text = self.shown.get(self.marked);
        let text = text.map(|snippet| snippet.text.clone());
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
            .children(text.map(|text| words("text", text)))
    }

    fn body(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let body = div().flex().flex_1().min_h_0();
        if let Some(editing) = &self.editing {
            return body
                .flex_col()
                .gap(px(8.0))
                .px(px(16.0))
                .pb(px(16.0))
                .child(div().flex_1().min_h_0().child(editing.text.clone()))
                .child(
                    match editing.text.read(cx).was_cut() {
                        true => message("cut", CUT, Urgency::AtOnce).text_color(colors.error),
                        false => words("places", PLACES).text_color(colors.quiet),
                    }
                    .flex_none()
                    .text_size(px(SMALL)),
                );
        }
        if !self.shown.is_empty() {
            return body
                .child(self.list(colors, cx))
                .child(self.preview(colors));
        }
        let body = body.items_center().justify_center().px(px(64.0));
        match &self.trouble {
            Some(trouble) => body.child(div().w_full().child(alert(trouble.clone(), colors))),
            None => {
                let text = if self.all.is_empty() { EMPTY } else { NOTHING };
                body.child(
                    message("nothing", text, Urgency::WhenQuiet)
                        .w_full()
                        .text_center()
                        .text_color(colors.quiet),
                )
            }
        }
    }

    fn buttons(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let small = |button: gpui::Stateful<Div>| button.px(px(12.0));
        if self.editing.is_some() {
            let back = small(button("back", "Cancel", colors))
                .on_click(cx.listener(|this, _, window, cx| this.go_back(window, cx)));
            let save = dimmed(self.edited(cx).is_none(), colors, |colors| {
                small(main_button("save", "Save", colors))
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))
            });
            return vec![back.into_any_element(), save.into_any_element()];
        }
        // Without any snippets, it is the only thing to do.
        let build = if self.all.is_empty() {
            main_button
        } else {
            button
        };
        let new = dimmed(self.trouble.is_some(), colors, |colors| {
            small(build("new", "New", colors))
                .on_click(cx.listener(|this, _, window, cx| this.edit(None, window, cx)))
        });
        let mut all = vec![new.into_any_element()];
        if !self.shown.is_empty() {
            let edit = small(button("edit", "Edit", colors))
                .on_click(cx.listener(|this, _, window, cx| this.edit_marked(window, cx)));
            let delete = small(button("delete", "Delete…", colors))
                .on_click(cx.listener(|this, _, window, cx| this.ask_to_remove(window, cx)));
            let copy = small(main_button("copy", "Copy", colors))
                .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx)));
            all.insert(0, delete.into_any_element());
            all.push(edit.into_any_element());
            all.push(copy.into_any_element());
        }
        all
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let hint = if self.editing.is_some() {
            format!("{} saves", symbols("cmd-enter"))
        } else if self.shown.is_empty() {
            format!("{} adds one", symbols("cmd-n"))
        } else {
            format!("{} copies, {} adds one", symbols("enter"), symbols("cmd-n"))
        };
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
                    .children(self.buttons(colors, cx)),
            )
    }
}

impl SnippetsWindow {
    fn with_keys(&self, page: Div, cx: &mut Context<Self>) -> Div {
        page.key_context(SNIPPETS)
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.go_back(window, cx)))
            .on_action(cx.listener(|this, _: &MarkNext, _, cx| {
                if this.editing.is_none() {
                    this.said = None;
                    this.mark(this.marked + 1, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &MarkPrevious, _, cx| {
                if this.editing.is_none() {
                    this.said = None;
                    this.mark(this.marked.saturating_sub(1), cx);
                }
            }))
            // Return in the field at the top.
            .on_action(
                cx.listener(|this, _: &CopyMarked, window, cx| match &this.editing {
                    Some(editing) => {
                        let text = editing.text.read(cx).focus.clone();
                        window.focus(&text, cx);
                    }
                    None => this.copy(window, cx),
                }),
            )
            .on_action(cx.listener(|this, _: &EditMarked, window, cx| {
                this.edit_marked(window, cx);
            }))
            .on_action(cx.listener(|this, _: &RemoveMarked, window, cx| {
                this.ask_to_remove(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewSnippet, window, cx| {
                this.edit(None, window, cx);
            }))
            .on_action(cx.listener(|this, _: &Cancel, window, cx| this.save(window, cx)))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save(window, cx)))
    }
}

impl Render for SnippetsWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        if self.is_page {
            let page = self.page(colors, cx);
            return self.with_keys(page, cx).into_any_element();
        }
        #[cfg(windows)]
        crate::platform::graphics::tidy_soon();
        // On a Mac, its three buttons are on the left.
        let left = if cfg!(target_os = "macos") {
            88.0
        } else {
            16.0
        };
        let field = self.editing.as_ref().map(|editing| &editing.name);
        let field = field.unwrap_or(&self.search).clone();
        let bar = title_bar()
            .h(px(BAR))
            .pl(px(left))
            .pr(px(16.0 + window_buttons_width(window, cx)))
            .child(div().flex().flex_1().occlude().child(field));
        let page = self
            .with_keys(root(colors), cx)
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| this.close(window, cx)))
            .child(
                frame::round(div(), window, true, true)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(bar)
                    .child(self.body(colors, cx))
                    .child(self.bottom(colors, cx)),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{TestAppContext, VisualTestContext, size};

    use super::*;
    use crate::ui::{
        keys::bind,
        outside::Outside,
        stand_in::{StandIn, check_controls, keys},
    };

    type Opened<'a> = (
        Entity<SnippetsWindow>,
        Rc<StandIn>,
        &'a mut VisualTestContext,
    );

    fn open<'a>(cx: &'a mut TestAppContext, all: &[(&str, &str)]) -> Opened<'a> {
        cx.update(bind);
        let outside = StandIn::new();
        let file = SnippetFile::beside(outside.settings_file().path());
        for (name, text) in all {
            file.save(&Edit::Add(Snippet::new(name, text))).unwrap();
        }
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| SnippetsWindow::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        cx.run_until_parked();
        (view, outside, cx)
    }

    const SOME: &[(&str, &str)] = &[
        ("Address", "1 Main Street"),
        ("Signature", "Kind regards,\nMe"),
        ("Today", "{date}: {clipboard}"),
    ];

    fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
        let name: &'static str = crate::ui::controls::text_name(text).leak();
        cx.debug_bounds(name).is_some()
    }

    fn click(cx: &mut VisualTestContext, button: &'static str) {
        let at = cx.debug_bounds(button).unwrap().center();
        cx.simulate_click(at, gpui::Modifiers::default());
        cx.run_until_parked();
    }

    fn all(view: &Entity<SnippetsWindow>, cx: &mut VisualTestContext) -> Vec<(String, String)> {
        let all = view.update(cx, |view, _| view.file.load().unwrap());
        all.into_iter().map(|one| (one.name, one.text)).collect()
    }

    #[gpui::test]
    fn a_snippet_is_found_and_copied(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(cx, SOME);
        assert!(sees(cx, "1 Main Street"));
        cx.simulate_input("regards");
        assert!(sees(cx, "Kind regards,\nMe"));
        keys(cx, "enter");
        assert_eq!(*outside.copied_text.borrow(), ["Kind regards,\nMe"]);
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn places_are_filled_in(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(cx, SOME);
        *outside.from_outside.borrow_mut() = Some("rain".into());
        keys(cx, "down down enter");
        let copied = outside.copied_text.borrow();
        assert!(
            copied[0].ends_with(": rain") && !copied[0].contains('{'),
            "{copied:?}"
        );
    }

    #[gpui::test]
    fn a_program_that_answers_late_costs_nothing(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, SOME);
        *outside.from_outside.borrow_mut() = Some("rain".into());
        keys(cx, "down down");
        view.update_in(cx, |view, window, cx| {
            view.copy(window, cx);
            // Impatient, and then something new.
            view.copy(window, cx);
            view.edit(None, window, cx);
        });
        cx.run_until_parked();
        assert!(outside.copied_text.borrow().is_empty());
        assert!(view.read_with(cx, |view, _| view.editing.is_some()));
        keys(cx, "escape enter");
        assert_eq!(outside.copied_text.borrow().len(), 1);
    }

    #[gpui::test]
    fn a_new_one_is_written_with_the_keyboard(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx, &[]);
        assert!(sees(cx, EMPTY));
        keys(cx, "enter cmd-e cmd-n");
        cx.simulate_input("Greeting");
        // Nothing to save yet.
        keys(cx, "cmd-s enter");
        cx.simulate_input("Hello");
        keys(cx, "enter");
        cx.simulate_input("you");
        keys(cx, "cmd-enter");
        let right = ("Greeting".into(), "Hello\nyou".into());
        assert_eq!(all(&view, cx), [right]);
        assert!(sees(cx, "Hello\nyou"));

        keys(cx, "cmd-e enter");
        cx.simulate_input("!");
        click(cx, "Save");
        let right = ("Greeting".into(), "Hello\nyou!".into());
        assert_eq!(all(&view, cx), [right]);
    }

    #[gpui::test]
    fn nothing_is_lost_without_a_question(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx, SOME);
        // Without a change, there is no question.
        keys(cx, "cmd-e escape cmd-n escape cmd-e enter");
        assert!(!cx.has_pending_prompt());
        cx.simulate_input("x");
        keys(cx, "escape");
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(view.editing.is_some()));
        keys(cx, "cmd-w");
        assert_eq!(cx.windows().len(), 1);
        cx.simulate_prompt_answer("Discard");
        cx.run_until_parked();
        assert!(cx.windows().is_empty());
        assert_eq!(all(&view, cx).len(), 3);
    }

    #[gpui::test]
    fn a_name_from_the_file_stays_as_it_is(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx, &[]);
        let path = view.update(cx, |view, _| view.file.path().to_owned());
        let name = "two  spaces and more words than a name has here ".repeat(3);
        let text = format!("[[snippet]]\nname = \"{name}\"\ntext = \"b\"\n");
        std::fs::write(&path, text).unwrap();
        view.update(cx, |view, cx| view.hear(&ToWindow::ComeForward, cx));
        keys(cx, "cmd-e escape");
        assert!(!cx.has_pending_prompt());
        view.update(cx, |view, _| assert!(view.editing.is_none()));
        keys(cx, "cmd-e enter");
        cx.simulate_input("c");
        keys(cx, "cmd-enter");
        assert_eq!(all(&view, cx), [(name, "bc".into())]);
    }

    #[gpui::test]
    fn too_much_text_is_said(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx, &[]);
        keys(cx, "cmd-n enter");
        cx.simulate_input("a");
        assert!(sees(cx, PLACES));
        let text = view.update(cx, |view, _| view.editing.as_ref().unwrap().text.clone());
        text.update_in(cx, |text, window, cx| {
            let long = "a".repeat(20_000);
            gpui::EntityInputHandler::replace_text_in_range(text, None, &long, window, cx);
        });
        cx.run_until_parked();
        assert!(sees(cx, CUT) && !sees(cx, PLACES));
        keys(cx, "backspace");
        assert!(sees(cx, PLACES));
    }

    #[gpui::test]
    fn one_is_deleted_after_a_question(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx, SOME);
        cx.simulate_input("sig");
        for (answer, left) in [("Cancel", 3), ("Delete", 2)] {
            click(cx, "Delete…");
            let (title, _) = cx.pending_prompt().unwrap();
            assert_eq!(title, "Delete “Signature”?");
            cx.simulate_prompt_answer(answer);
            cx.run_until_parked();
            assert_eq!(all(&view, cx).len(), left);
        }
        assert!(sees(cx, NOTHING));
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn a_broken_file_is_said_and_left_alone(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx, &[]);
        let path = view.update(cx, |view, _| view.file.path().to_owned());
        std::fs::write(&path, "snippet = 3").unwrap();
        view.update(cx, |view, cx| view.hear(&ToWindow::ComeForward, cx));
        cx.run_until_parked();
        assert!(!sees(cx, EMPTY));
        keys(cx, "cmd-n enter");
        view.update(cx, |view, _| {
            assert!(view.editing.is_none() && view.trouble.is_some());
        });
        assert!(outside.copied_text.borrow().is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "snippet = 3");
    }

    #[gpui::test]
    fn every_control_works_with_the_keyboard(cx: &mut TestAppContext) {
        let (_, outside, cx) = open(cx, SOME);
        check_controls(cx, 4);
        click(cx, "Edit");
        check_controls(cx, 2);
        click(cx, "Cancel");
        *outside.fails.borrow_mut() = true;
        click(cx, "Copy");
        assert!(sees(cx, "This could not be copied. it is only a test"));
    }
}
