//! The window that gives many files new names.

use std::{ops::Range, path::PathBuf};

use gpui::{
    AnyElement, Context, Div, Entity, FocusHandle, FontWeight, PathPromptOptions, Task, Window,
    div, prelude::*, px, uniform_list,
};

use super::{
    controls::{
        BAR, Choice, Colors, Look, SMALL, Urgency, alert, button, choices, dimmed, icon_button,
        main_button, message, root, title_bar, window_buttons, window_buttons_width, words,
    },
    drop::{self, TakesFiles},
    frame, icons,
    keys::{AddImage, CloseWindow, RENAME},
    search_field::{Changed, SearchField},
    words,
};
use crate::{
    core::rename::{self, Case, Failed, MOST, Row, Rule, System, name_of},
    platform,
};

pub const WIDTH: f32 = 680.0;
pub const HEIGHT: f32 = 560.0;
const ROW: f32 = 48.0;

const EMPTY: &str = "Drop files here to give them new names.";
const HINT: &str = "Nothing changes before you press Rename. Endings like .jpg stay.";
const CHANGED: &str =
    "Something has changed in the folder in the meantime. Look at the list again.";
/// How many files a message names.
const NAMED: usize = 3;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Replace,
    Add,
    Number,
    Case,
}

const KINDS: [(Kind, &str); 4] = [
    (Kind::Replace, "Replace Text"),
    (Kind::Add, "Add Text"),
    (Kind::Number, "Number"),
    (Kind::Case, "Letters"),
];
const CASES: [(Case, &str); 3] = [
    (Case::Small, "small letters"),
    (Case::Capital, "CAPITALS"),
    (Case::Words, "Each Word"),
];

/// Two fields for each kind but the last.
const FIELDS: [[&str; 2]; 3] = [
    ["Find", "Replace with"],
    ["Before the name", "After the name"],
    ["New name, or empty to keep the old ones", "First number"],
];

/// Files that are renamed, from their old to their new paths.
type Pairs = Vec<(PathBuf, PathBuf)>;

pub struct RenameWindow {
    files: Vec<PathBuf>,
    kind: Kind,
    case: Case,
    fields: [[Entity<SearchField>; 2]; 3],
    /// What the rule makes of the files. It belongs to them only while nothing is being looked up.
    rows: Vec<Row>,
    looking: Option<Task<()>>,
    /// After renaming, the new names stay as they are until the user wants something else.
    rests: bool,
    is_working: bool,
    /// What was renamed, for undoing it. The last one is the newest.
    done: Vec<Pairs>,
    /// Good news and bad news.
    news: Option<String>,
    problem: Option<String>,
    dragged: Vec<PathBuf>,
    /// The user has closed the window, and it goes as soon as all files have their names.
    closes: bool,
    page: FocusHandle,
}

impl TakesFiles for RenameWindow {
    fn dragged(&mut self) -> &mut Vec<PathBuf> {
        &mut self.dragged
    }

    fn take(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.add(paths, cx);
    }
}

impl RenameWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let fields = FIELDS.map(|names| {
            names.map(|name| {
                let text = if name == "First number" { "1" } else { "" };
                let field = cx.new(|cx| SearchField::for_name(name, text, window, cx));
                cx.subscribe(&field, |this, _, _: &Changed, cx| this.want(cx))
                    .detach();
                field
            })
        });
        let first = fields[0][0].read(cx).focus.clone();
        window.focus(&first, cx);
        // A button that goes away takes the focus with it. Which field is there depends on the kind.
        cx.on_focus_lost(window, |this, window, cx| {
            let home = this.home(cx);
            window.focus(&home, cx);
        })
        .detach();
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let may_close = view.update(cx, |this, _| this.may_close());
            may_close.unwrap_or(true)
        });
        Self {
            files: Vec::new(),
            kind: Kind::Replace,
            case: Case::Small,
            fields,
            rows: Vec::new(),
            looking: None,
            rests: false,
            is_working: false,
            done: Vec::new(),
            news: None,
            problem: None,
            dragged: Vec::new(),
            closes: false,
            page: cx.focus_handle(),
        }
    }

    /// Gets the keys when nothing else has them.
    fn home(&self, cx: &Context<Self>) -> FocusHandle {
        let at = KINDS.iter().position(|(kind, _)| *kind == self.kind);
        match at.and_then(|at| self.fields.get(at)) {
            Some([first, _]) => first.read(cx).focus.clone(),
            None => self.page.clone(),
        }
    }

    /// The process ends with its window, and must not stop between two files.
    pub fn may_close(&mut self) -> bool {
        self.closes = self.is_working;
        !self.closes
    }

    fn choose(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn(async move |this, cx| {
            let paths = paths.await;
            let _ = this.update(cx, |this, cx| match paths {
                Ok(Ok(Some(paths))) => this.add(paths, cx),
                Ok(Err(_)) => {
                    let system = words::SYSTEM;
                    this.problem = Some(format!("{system} did not show the dialog."));
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }

    fn add(&mut self, mut paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.is_working {
            return;
        }
        (self.news, self.problem) = (None, None);
        rename::sort(&mut paths);
        let mut known: std::collections::HashSet<_> = self.files.iter().cloned().collect();
        for path in paths {
            // A link is renamed itself, not what it leads to.
            let is_file = path.symlink_metadata().is_ok_and(|about| !about.is_dir());
            // The same folder can have several paths.
            let folder = path.parent().and_then(|folder| folder.canonicalize().ok());
            let (true, Some(folder), Some(name)) = (is_file, folder, path.file_name()) else {
                self.problem = Some(format!(
                    "“{}” is not a file. boomrust renames only files.",
                    name_of(&path)
                ));
                continue;
            };
            let path = folder.join(name);
            if self.files.len() == MOST {
                self.problem = Some(format!("The list takes {MOST} files at once."));
                break;
            }
            if known.insert(path.clone()) {
                self.files.push(path);
            }
        }
        self.look(cx);
    }

    fn remove(&mut self, position: usize, cx: &mut Context<Self>) {
        if !self.is_working && position < self.files.len() {
            self.files.remove(position);
            self.look(cx);
        }
    }

    fn rule(&self, cx: &Context<Self>) -> Result<Rule, &'static str> {
        let text = |kind: usize, field: usize| self.fields[kind][field].read(cx).text().to_owned();
        if self.rests {
            return Ok(Rule::Replace {
                old: String::new(),
                new: String::new(),
            });
        }
        Ok(match self.kind {
            Kind::Replace => Rule::Replace {
                old: text(0, 0),
                new: text(0, 1),
            },
            Kind::Add => Rule::Add {
                before: text(1, 0),
                after: text(1, 1),
            },
            Kind::Number => Rule::Number {
                text: text(2, 0),
                first: match text(2, 1).trim() {
                    "" => 1,
                    first => first
                        .parse()
                        .map_err(|_| "The first number has to be a whole number, such as 1.")?,
                },
            },
            Kind::Case => Rule::Case(self.case),
        })
    }

    /// The user wants other names than before.
    fn want(&mut self, cx: &mut Context<Self>) {
        (self.news, self.problem, self.rests) = (None, None, false);
        self.look(cx);
    }

    /// Finds out what the names would be. That needs the disk, which can be slow.
    fn look(&mut self, cx: &mut Context<Self>) {
        let rule = match self.rule(cx) {
            Ok(rule) => rule,
            Err(reason) => {
                self.problem = Some(reason.into());
                self.looking = None;
                // No name fits, so none may be used.
                self.rows.clear();
                cx.notify();
                return;
            }
        };
        let files = self.files.clone();
        let work = cx.background_executor();
        let rows = work.spawn(async move { rename::plan(&files, &rule, System::HERE) });
        // A new one ends the one before.
        self.looking = Some(cx.spawn(async move |this, cx| {
            let rows = rows.await;
            let _ = this.update(cx, |this, cx| {
                (this.rows, this.looking) = (rows, None);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn changes(&self) -> usize {
        self.rows.iter().filter(|row| row.changes()).count()
    }

    fn problems(&self) -> usize {
        let rows = self.rows.iter();
        rows.filter(|row| row.problem.is_some()).count()
    }

    fn can_start(&self) -> bool {
        let is_ready = self.looking.is_none() && !self.is_working;
        is_ready && self.problems() == 0 && self.changes() > 0
    }

    /// Renames exactly what the list shows.
    fn start(&mut self, cx: &mut Context<Self>) {
        let Ok(rule) = self.rule(cx) else {
            return;
        };
        if !self.can_start() {
            return;
        }
        let (files, rows) = (self.files.clone(), self.rows.clone());
        let work = move || {
            if rename::plan(&files, &rule, System::HERE) != rows {
                return None;
            }
            let rows = rows.into_iter().filter(Row::changes);
            let pairs: Pairs = rows.map(|row| (row.path, row.new)).collect();
            let result = rename::run(&pairs, System::HERE, platform::rename::rename);
            Some(result.map(|()| pairs))
        };
        self.work(work, cx, |this, result| match result {
            None => this.problem = Some(CHANGED.into()),
            Some(Ok(pairs)) => {
                this.follow(&pairs);
                this.news = Some(match pairs.len() {
                    1 => "1 file has a new name.".into(),
                    count => format!("{count} files have new names."),
                });
                this.done.push(pairs);
                this.rests = true;
            }
            Some(Err(failed)) => this.fail(&failed),
        });
    }

    /// Gives the last renamed files their old names.
    fn undo(&mut self, cx: &mut Context<Self>) {
        if self.is_working {
            return;
        }
        let Some(pairs) = self.done.pop() else {
            return;
        };
        let work = move || {
            let back: Pairs = pairs
                .iter()
                .map(|(old, new)| (new.clone(), old.clone()))
                .collect();
            let result = rename::run(&back, System::HERE, platform::rename::rename);
            (result.map(|()| back), pairs)
        };
        self.work(work, cx, |this, (result, pairs)| match result {
            Ok(back) => {
                this.follow(&back);
                this.news = Some("The files have their old names again.".into());
                // What the user had typed counts again, to change it.
                this.rests = false;
            }
            Err(failed) => {
                this.fail(&failed);
                // The user can try again, but only what is still the same.
                if failed.left.is_empty() {
                    this.done.push(pairs);
                }
            }
        });
    }

    fn work<R: Send + 'static>(
        &mut self,
        work: impl FnOnce() -> R + Send + 'static,
        cx: &mut Context<Self>,
        after: impl FnOnce(&mut Self, R) + 'static,
    ) {
        (self.is_working, self.news, self.problem) = (true, None, None);
        let result = cx.background_executor().spawn(async move { work() });
        cx.spawn(async move |this, cx| {
            let result = result.await;
            let _ = this.update(cx, |this, cx| {
                this.is_working = false;
                after(this, result);
                if this.closes {
                    return cx.quit();
                }
                this.look(cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// The list has the present names.
    fn follow(&mut self, pairs: &Pairs) {
        let new: std::collections::HashMap<_, _> = pairs.iter().cloned().collect();
        for file in &mut self.files {
            if let Some(new) = new.get(file) {
                file.clone_from(new);
            }
        }
    }

    fn fail(&mut self, failed: &Failed) {
        let mut text = format!(
            "“{}” could not be renamed. {}",
            name_of(&failed.path),
            failed.reason
        );
        if failed.left.is_empty() {
            text.push_str(" All files have the names that they had before.");
        } else {
            let first = failed.left.iter().take(NAMED);
            let first =
                first.map(|(old, now)| format!("“{}” is now “{}”", name_of(old), name_of(now)));
            text.push_str(" These could not go back to their names: ");
            text.push_str(&first.collect::<Vec<_>>().join(", "));
            match failed.left.len().saturating_sub(NAMED) {
                0 => text.push('.'),
                more => text.push_str(&format!(", and {more} more. The list has their names now.")),
            }
            self.follow(&failed.left);
            self.rests = true;
        }
        self.problem = Some(text);
    }

    fn row(&self, position: usize, colors: Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Until the disk has answered, the old names stand alone.
        let path = self.files.get(position)?;
        let row = self.rows.get(position).filter(|row| row.path == *path);
        let problem = row.and_then(|row| row.problem);
        let new = row.filter(|row| row.changes()).map(|row| name_of(&row.new));
        let remove = dimmed(self.is_working, colors, |colors| {
            let name = "Remove from the list";
            icon_button(("remove", position), icons::CLOSE, name, Look::Bare, colors)
                .on_click(cx.listener(move |this, _, _, cx| this.remove(position, cx)))
        });
        let half = || div().flex_1().min_w_0();
        let row = div()
            .w_full()
            .h(px(ROW))
            .px(px(16.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .border_b_1()
            .border_color(colors.line)
            .child(half().child(words(("old", position), name_of(path)).truncate()))
            .child(
                half()
                    .children(new.map(|new| words(("new", position), new).truncate()))
                    .children(problem.map(|problem| {
                        words(("problem", position), problem)
                            .truncate()
                            .text_size(px(SMALL))
                            .text_color(colors.error)
                    })),
            )
            .child(remove);
        Some(row.into_any_element())
    }

    fn list(&self, colors: Colors, cx: &mut Context<Self>) -> AnyElement {
        if self.files.is_empty() {
            let choose = button("choose", "Choose Files…", colors)
                .px(px(16.0))
                .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
            return div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .items_center()
                .justify_center()
                .gap(px(16.0))
                .child(words("empty", EMPTY).text_color(colors.quiet))
                .child(choose)
                .into_any_element();
        }
        let rows = cx.processor(move |this: &mut Self, rows: Range<usize>, _, cx| {
            rows.filter_map(|row| this.row(row, colors, cx)).collect()
        });
        div()
            .flex_1()
            .min_h_0()
            .bg(colors.raised)
            .border_t_1()
            .border_color(colors.line)
            .child(uniform_list("files", self.files.len(), rows).size_full())
            .into_any_element()
    }

    /// The two fields of a kind, or the kinds of letters.
    fn details(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let row = div().flex().items_center().gap(px(12.0));
        let at = KINDS.iter().position(|(kind, _)| *kind == self.kind);
        match at.and_then(|at| self.fields.get(at)) {
            Some([one, other]) if self.kind == Kind::Number => row
                .child(one.clone())
                .child(words("from", "Start at").text_color(colors.quiet))
                .child(div().flex().w(px(80.0)).child(other.clone())),
            Some([one, other]) => row.child(one.clone()).child(other.clone()),
            None => {
                let cases = CASES.map(|(case, name)| {
                    let set = cx.listener(move |this: &mut Self, _: &(), _, cx| {
                        this.case = case;
                        this.want(cx);
                    });
                    Choice::new(name, name, self.case == case, set)
                });
                row.child(choices("Letters", cases.into(), colors))
            }
        }
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let kinds = KINDS.map(|(kind, name)| {
            let set = cx.listener(move |this: &mut Self, _: &(), _, cx| {
                this.kind = kind;
                this.want(cx);
            });
            Choice::new(name, name, self.kind == kind, set)
        });
        let count = match self.changes() {
            0 | 1 => "Rename".into(),
            count => format!("Rename {count} Files"),
        };
        let undo = button("undo", "Undo", colors)
            .px(px(16.0))
            .on_click(cx.listener(|this, _, _, cx| this.undo(cx)));
        let add = button("add", "Add Files…", colors)
            .px(px(16.0))
            .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
        let start = dimmed(!self.can_start(), colors, |colors| {
            main_button("rename", count, colors)
                .px(px(16.0))
                .on_click(cx.listener(|this, _, _, cx| this.start(cx)))
        });
        let problems = match self.problems() {
            0 => None,
            1 => Some("1 name is not possible. Until that is solved, nothing is renamed.".into()),
            count => Some(format!(
                "{count} names are not possible. Until that is solved, nothing is renamed."
            )),
        };
        let problem = self.problem.clone().or(problems);
        let hint = self.news.clone().unwrap_or_else(|| HINT.into());
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(16.0))
            .p(px(16.0))
            .border_t_1()
            .border_color(colors.line)
            .children(problem.map(|problem| alert(problem, colors)))
            .child(
                div()
                    .flex()
                    .child(choices("What to change", kinds.into(), colors)),
            )
            .child(self.details(colors, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        message("hint", hint, Urgency::WhenQuiet)
                            .flex_1()
                            .min_w_0()
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    )
                    .children((!self.done.is_empty() && !self.is_working).then_some(undo))
                    .children((!self.files.is_empty()).then_some(add))
                    .child(start),
            )
    }
}

impl Render for RenameWindow {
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
        let bar = title_bar()
            .h(px(BAR))
            .pl(px(left))
            .pr(px(16.0 + window_buttons_width(window, cx)))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Rename Files"),
            );
        let page = drop::watch(root(colors), cx)
            .key_context(RENAME)
            .track_focus(&self.page)
            .on_action(cx.listener(|this, _: &CloseWindow, window, _| {
                if this.may_close() {
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &AddImage, _, cx| this.choose(cx)))
            .child(
                frame::round(div(), window, true, true)
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(drop::area(cx))
                    .child(bar)
                    .child(self.list(colors, cx))
                    .child(self.bottom(colors, cx)),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window)
    }
}

#[cfg(test)]
mod tests {
    use gpui::{TestAppContext, VisualTestContext, size};

    use super::*;
    use crate::ui::{
        keys::bind,
        stand_in::{check_controls, keys},
    };

    type Opened<'a> = (Entity<RenameWindow>, &'a mut VisualTestContext);

    fn open(cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(bind);
        let (view, cx) = cx.add_window_view(RenameWindow::new);
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        cx.run_until_parked();
        (view, cx)
    }

    /// A folder with these files, each with its name as content.
    fn folder(names: &[&str]) -> (tempfile::TempDir, Vec<PathBuf>) {
        let folder = tempfile::tempdir().unwrap();
        let files = names.iter().map(|name| {
            let path = folder.path().join(name);
            std::fs::write(&path, name).unwrap();
            path
        });
        let files = files.collect();
        (folder, files)
    }

    /// The names in the folder, with their content.
    fn all(folder: &tempfile::TempDir) -> Vec<(String, String)> {
        let files = std::fs::read_dir(folder.path()).unwrap().flatten();
        let mut all: Vec<_> = files
            .map(|file| {
                let text = std::fs::read_to_string(file.path()).unwrap_or_default();
                (name_of(&file.path()), text)
            })
            .collect();
        all.sort();
        all
    }

    fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        let pairs = pairs.iter();
        pairs
            .map(|(one, other)| ((*one).to_owned(), (*other).to_owned()))
            .collect()
    }

    fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
        let name: &'static str = crate::ui::controls::text_name(text).leak();
        cx.debug_bounds(name).is_some()
    }

    fn add(view: &Entity<RenameWindow>, cx: &mut VisualTestContext, files: Vec<PathBuf>) {
        view.update(cx, |view, cx| view.add(files, cx));
        cx.run_until_parked();
    }

    fn click(cx: &mut VisualTestContext, name: &'static str) {
        let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name}"));
        cx.simulate_click(at.center(), gpui::Modifiers::none());
        cx.run_until_parked();
    }

    #[gpui::test]
    fn files_get_new_names_and_back(cx: &mut TestAppContext) {
        let (folder, files) = folder(&["a 10.txt", "a 2.txt", "b.md"]);
        let (view, cx) = open(cx);
        assert!(sees(cx, EMPTY));
        let before = owned(&[
            ("a 10.txt", "a 10.txt"),
            ("a 2.txt", "a 2.txt"),
            ("b.md", "b.md"),
        ]);
        // Twice makes no difference, and a folder is no file.
        let mut twice = files.clone();
        twice.push(folder.path().to_owned());
        add(&view, cx, twice);
        add(&view, cx, files);
        view.update(cx, |view, _| assert_eq!(view.files.len(), 3));
        click(cx, "Rename");
        cx.simulate_input("a");
        cx.run_until_parked();
        assert!(sees(cx, " 2.txt") && sees(cx, " 10.txt"));
        assert_eq!(all(&folder), before, "only shown");
        click(cx, "Rename 2 Files");
        let after = owned(&[
            (" 10.txt", "a 10.txt"),
            (" 2.txt", "a 2.txt"),
            ("b.md", "b.md"),
        ]);
        assert_eq!(all(&folder), after);
        assert!(sees(cx, "2 files have new names."));
        // And once more, on top of that.
        view.update(cx, |view, cx| {
            view.kind = Kind::Number;
            view.want(cx);
        });
        cx.run_until_parked();
        click(cx, "Rename 3 Files");
        let numbers = owned(&[
            ("1  2.txt", "a 2.txt"),
            ("2  10.txt", "a 10.txt"),
            ("3 b.md", "b.md"),
        ]);
        assert_eq!(all(&folder), numbers);
        click(cx, "Undo");
        assert_eq!(all(&folder), after);
        click(cx, "Undo");
        assert_eq!(all(&folder), before);
        assert!(cx.debug_bounds("Undo").is_none());
        check_controls(cx, 8);
        view.update(cx, |view, cx| {
            view.kind = Kind::Case;
            view.want(cx);
        });
        cx.run_until_parked();
        check_controls(cx, 6);
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn a_name_that_is_taken_stops_all(cx: &mut TestAppContext) {
        let (folder, files) = folder(&["a.txt", "b.txt", "c.txt"]);
        let (view, cx) = open(cx);
        add(&view, cx, files[..1].to_vec());
        cx.simulate_input("a");
        view.update_in(cx, |view, window, cx| {
            let focus = view.fields[0][1].read(cx).focus.clone();
            window.focus(&focus, cx);
        });
        cx.simulate_input("b");
        cx.run_until_parked();
        assert!(sees(cx, "There is already a file with this name"));
        let before = all(&folder);
        view.update(cx, |view, cx| {
            assert!(!view.can_start());
            view.start(cx);
        });
        cx.run_until_parked();
        assert_eq!(all(&folder), before);
        // It goes away while the window is open. The list notices only when it looks again.
        std::fs::rename(&files[1], folder.path().join("d.txt")).unwrap();
        view.update(cx, |view, cx| view.look(cx));
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(view.can_start()));
        // And it comes back, which the list does not know.
        std::fs::rename(folder.path().join("d.txt"), &files[1]).unwrap();
        click(cx, "Rename");
        assert_eq!(all(&folder), before);
        assert!(sees(cx, CHANGED));
        view.update(cx, |view, _| assert!(view.done.is_empty()));
    }

    #[gpui::test]
    fn undo_says_what_it_can_not_do(cx: &mut TestAppContext) {
        let (folder, files) = folder(&["a.txt", "b.txt"]);
        let (view, cx) = open(cx);
        add(&view, cx, files.clone());
        view.update(cx, |view, cx| {
            view.kind = Kind::Case;
            view.case = Case::Capital;
            view.want(cx);
        });
        cx.run_until_parked();
        click(cx, "Rename 2 Files");
        assert_eq!(all(&folder)[0].0, "A.txt");
        std::fs::remove_file(folder.path().join("B.txt")).unwrap();
        click(cx, "Undo");
        assert_eq!(all(&folder), owned(&[("A.txt", "a.txt")]));
        view.update(cx, |view, _| {
            let problem = view.problem.clone().unwrap();
            assert!(
                problem.starts_with("“B.txt” could not be renamed."),
                "{problem}"
            );
            assert!(problem.ends_with("that they had before."), "{problem}");
            assert_eq!(view.done.len(), 1);
        });
    }

    #[gpui::test]
    fn a_wrong_number_is_said(cx: &mut TestAppContext) {
        let (_folder, files) = folder(&["a.txt"]);
        let (view, cx) = open(cx);
        add(&view, cx, files);
        view.update_in(cx, |view, window, cx| {
            view.kind = Kind::Number;
            view.want(cx);
            let focus = view.fields[2][1].read(cx).focus.clone();
            window.focus(&focus, cx);
        });
        cx.simulate_input("x");
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(!view.can_start());
            assert!(view.problem.is_some());
        });
        keys(cx, "backspace");
        cx.run_until_parked();
        view.update(cx, |view, _| {
            assert!(view.can_start() && view.problem.is_none())
        });
    }

    #[cfg(unix)]
    #[gpui::test]
    fn links_and_closed_folders(cx: &mut TestAppContext) {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let (folder, _) = folder(&["real.txt"]);
        symlink("real.txt", folder.path().join("link.txt")).unwrap();
        symlink("nowhere", folder.path().join("broken.txt")).unwrap();
        let (view, cx) = open(cx);
        let links = ["link.txt", "broken.txt"].map(|name| folder.path().join(name));
        add(&view, cx, links.to_vec());
        view.update(cx, |view, cx| {
            view.kind = Kind::Case;
            view.case = Case::Capital;
            view.want(cx);
        });
        cx.run_until_parked();
        let set = |mode| {
            let mode = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(folder.path(), mode).unwrap();
        };
        let names = || {
            let all = all(&folder).into_iter();
            all.map(|(name, _)| name).collect::<Vec<_>>()
        };
        set(0o500);
        click(cx, "Rename 2 Files");
        assert_eq!(names(), ["broken.txt", "link.txt", "real.txt"]);
        view.update(cx, |view, _| assert!(view.problem.is_some()));
        set(0o700);
        click(cx, "Rename 2 Files");
        assert_eq!(names(), ["BROKEN.txt", "LINK.txt", "real.txt"]);
        let to = std::fs::read_link(folder.path().join("LINK.txt")).unwrap();
        assert_eq!(to, PathBuf::from("real.txt"));
    }

    #[gpui::test]
    fn the_window_waits_for_all_files(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        view.update(cx, |view, _| view.is_working = true);
        keys(cx, "escape");
        assert_eq!(cx.windows().len(), 1);
        view.update(cx, |view, _| {
            assert!(view.closes);
            view.is_working = false;
        });
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    /// The real disk, which must never replace a file.
    #[test]
    fn a_file_never_takes_the_name_of_another() {
        let (folder, files) = folder(&["a", "b"]);
        let error = platform::rename::rename(&files[0], &files[1]).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(all(&folder), owned(&[("a", "a"), ("b", "b")]));
        let swap: Pairs = vec![
            (files[0].clone(), files[1].clone()),
            (files[1].clone(), files[0].clone()),
        ];
        rename::run(&swap, System::HERE, platform::rename::rename).unwrap();
        assert_eq!(all(&folder), owned(&[("a", "b"), ("b", "a")]));
        let gone = platform::rename::rename(&folder.path().join("c"), &folder.path().join("d"));
        assert_eq!(gone.unwrap_err().kind(), std::io::ErrorKind::NotFound);
    }
}
