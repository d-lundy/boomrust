//! The page that saves pictures in another format or size, in the area Files.

use std::{ops::Range, path::PathBuf};

use gpui::{
    AnyElement, App, Context, Div, EventEmitter, FocusHandle, Task, Window, div, prelude::*, px,
    uniform_list,
};

use super::{
    controls::{
        Choice, Colors, Look, Urgency, alert, choices, dimmed, icon_button, main_button, message,
        setting,
    },
    drop::{self, TakesFiles},
    file_table::{self, New, ask_for_files},
    icons,
    main_window::{Complete, nothing},
    outside::Shared,
};
use crate::core::{
    convert::{self, Done, Wish, size_text},
    files::Format,
    rename::name_of,
};

/// What the longer side can be. The first one leaves the picture as it is.
const SIZES: [(Option<u32>, &str); 4] = [
    (None, "Original"),
    (Some(2560), "2560"),
    (Some(1920), "1920"),
    (Some(1280), "1280"),
];

enum Stage {
    Waiting,
    Working,
    Done(Done),
    Failed(String),
}

struct File {
    path: PathBuf,
    /// What its new file would be called. Empty until the disk has answered.
    new: String,
    stage: Stage,
}

pub struct ConvertPage {
    outside: Shared,
    home: FocusHandle,
    files: Vec<File>,
    wish: Wish,
    /// Files that the user drags over the window right now.
    dragged: Vec<PathBuf>,
    /// Looks up the new names.
    looking: Option<Task<()>>,
    problem: Option<String>,
    /// The user has closed the window, and it goes as soon as the file is complete.
    closes: bool,
}

impl EventEmitter<Complete> for ConvertPage {}

impl TakesFiles for ConvertPage {
    fn dragged(&mut self) -> &mut Vec<PathBuf> {
        &mut self.dragged
    }

    fn take(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.add(paths, cx);
    }
}

impl ConvertPage {
    pub fn new(outside: Shared, cx: &mut Context<Self>) -> Self {
        let settings = outside.settings_file().load().settings;
        Self {
            outside,
            home: cx.focus_handle(),
            files: Vec::new(),
            wish: Wish {
                format: Format::Jpeg,
                jpeg_quality: settings.jpeg_quality,
                longest: None,
            },
            dragged: Vec::new(),
            looking: None,
            problem: None,
            closes: false,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.home, cx);
    }

    pub fn has_files(&self) -> bool {
        !self.files.is_empty()
    }

    /// The process ends with its window, and would leave half a file behind.
    pub fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.closes = self.is_busy();
        cx.notify();
        !self.closes
    }

    pub fn choose(&mut self, cx: &mut Context<Self>) {
        ask_for_files(cx, |this, answer, cx| match answer {
            Ok(paths) => this.add(paths, cx),
            Err(problem) => {
                this.problem = Some(problem);
                cx.notify();
            }
        });
    }

    fn add(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.problem = None;
        for path in paths {
            if !self.files.iter().any(|file| file.path == path) {
                self.files.push(File {
                    path,
                    new: String::new(),
                    stage: Stage::Waiting,
                });
            }
        }
        self.look(cx);
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.is_busy() {
            self.files.clear();
            self.problem = None;
            self.look(cx);
        }
    }

    /// Finds out how the new files would be called. That needs the disk, which can be slow.
    fn look(&mut self, cx: &mut Context<Self>) {
        let waiting = self.files.iter();
        let waiting = waiting.filter(|file| matches!(file.stage, Stage::Waiting));
        let paths: Vec<_> = waiting.map(|file| file.path.clone()).collect();
        let format = self.wish.format;
        let work = cx.background_executor().spawn(async move {
            let names = convert::names(&paths, format);
            paths.into_iter().zip(names).collect::<Vec<_>>()
        });
        // A new one ends the one before.
        self.looking = Some(cx.spawn(async move |this, cx| {
            let names = work.await;
            let _ = this.update(cx, |this, cx| {
                let mut names: std::collections::HashMap<_, _> = names.into_iter().collect();
                for file in &mut this.files {
                    if let Some(name) = names.remove(&file.path) {
                        file.new = name;
                    }
                }
                this.looking = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    #[cfg(test)]
    pub fn pretend_to_work(&mut self, on: bool) {
        self.files = vec![File {
            path: "one.png".into(),
            new: String::new(),
            stage: if on { Stage::Working } else { Stage::Waiting },
        }];
    }

    fn is_busy(&self) -> bool {
        let mut files = self.files.iter();
        files.any(|file| matches!(file.stage, Stage::Working))
    }

    fn count(&self, is_it: impl Fn(&Stage) -> bool) -> usize {
        self.files.iter().filter(|file| is_it(&file.stage)).count()
    }

    fn waiting(&self) -> usize {
        self.count(|stage| matches!(stage, Stage::Waiting))
    }

    fn failed(&self) -> bool {
        self.count(|stage| matches!(stage, Stage::Failed(_))) > 0
    }

    /// With another wish, everything can be converted again.
    fn set(&mut self, wish: Wish, cx: &mut Context<Self>) {
        if wish != self.wish && !self.is_busy() {
            self.wish = wish;
            for file in &mut self.files {
                file.stage = Stage::Waiting;
            }
            self.look(cx);
        }
    }

    fn remove(&mut self, position: usize, cx: &mut Context<Self>) {
        if !self.is_busy() && position < self.files.len() {
            self.files.remove(position);
            self.look(cx);
        }
    }

    /// Converts all that wait. One after the other, because large pictures need much memory.
    pub fn start(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        if self.waiting() == 0 {
            // The disk may have room now, for example.
            for file in &mut self.files {
                if matches!(file.stage, Stage::Failed(_)) {
                    file.stage = Stage::Waiting;
                }
            }
        }
        if self.waiting() == 0 {
            return;
        }
        // The page can be open for a long time.
        self.wish.jpeg_quality = self.outside.settings_file().load().settings.jpeg_quality;
        let wish = self.wish;
        cx.spawn(async move |this, cx| {
            loop {
                let next = this.update(cx, |this, cx| {
                    let mut files = this.files.iter_mut();
                    let file = files.find(|file| matches!(file.stage, Stage::Waiting))?;
                    file.stage = Stage::Working;
                    cx.notify();
                    Some(file.path.clone())
                });
                let Ok(Some(path)) = next else {
                    return;
                };
                let work = cx.background_executor();
                let result = work.spawn(async move { convert::convert(&path, wish) });
                let result = result.await;
                let _ = this.update(cx, |this, cx| {
                    let mut files = this.files.iter_mut();
                    let file = files.find(|file| matches!(file.stage, Stage::Working));
                    if let Some(file) = file {
                        file.stage = match result {
                            Ok(done) => Stage::Done(done),
                            Err(reason) => Stage::Failed(reason),
                        };
                    }
                    if this.closes {
                        cx.emit(Complete);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn row(&self, position: usize, colors: Colors, cx: &mut Context<Self>) -> Option<AnyElement> {
        let file = self.files.get(position)?;
        let new = match &file.stage {
            Stage::Waiting => New::Will(file.new.clone()),
            Stage::Working => New::Will("Converting…".into()),
            Stage::Failed(reason) => New::Problem(reason.clone()),
            Stage::Done(done) => {
                let [before, after] = [done.before, done.after].map(size_text);
                New::Is(format!("{}, {before} → {after}", name_of(&done.path)))
            }
        };
        let show = match &file.stage {
            Stage::Done(done) => {
                let path = done.path.clone();
                let button = icon_button(
                    ("show", position),
                    icons::FOLDER,
                    "Show File",
                    Look::Bare,
                    colors,
                );
                Some(button.on_click(cx.listener(move |this, _, _, _| {
                    this.outside.show_file(&path);
                })))
            }
            _ => None,
        };
        let remove = dimmed(self.is_busy(), colors, |colors| {
            file_table::remove(position, colors)
                .on_click(cx.listener(move |this, _, _, cx| this.remove(position, cx)))
        });
        let buttons = div().flex().children(show).child(remove);
        let row = file_table::row(position, name_of(&file.path), new, buttons, colors);
        Some(row.into_any_element())
    }

    /// What was done, or what will be.
    fn hint(&self) -> String {
        let done = self.count(|stage| matches!(stage, Stage::Done(_)));
        match (self.is_busy(), self.closes, done) {
            (true, true, _) => "boomrust closes as soon as this picture is complete.".into(),
            (true, false, _) => format!("{done} of {} are ready.", self.files.len()),
            (false, _, 0) => "The new files go next to the old ones, which stay.".into(),
            (false, _, 1) => "1 new file is next to the old one.".into(),
            (false, _, count) => format!("{count} new files are next to the old ones."),
        }
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let wish = self.wish;
        let formats = Format::ALL.map(|format| {
            let name = format.name();
            let set = cx.listener(move |this, _, _, cx| this.set(Wish { format, ..wish }, cx));
            Choice::new(name, name, wish.format == format, set)
        });
        let sizes = SIZES.map(|(longest, name)| {
            let set = cx.listener(move |this, _, _, cx| this.set(Wish { longest, ..wish }, cx));
            Choice::new(name, name, wish.longest == longest, set)
        });
        let note = match wish.format {
            Format::Jpeg => "Small files. Best for photos",
            Format::Png => "Keeps every pixel. Best for screenshots",
            Format::WebP => "Keeps every pixel, and is smaller than PNG",
        };
        let label = match self.waiting() {
            _ if self.is_busy() => "Converting…".into(),
            0 if self.failed() => "Try Again".into(),
            0 | 1 => "Convert".into(),
            count => format!("Convert {count} Pictures"),
        };
        let can_start = (self.waiting() > 0 || self.failed()) && !self.is_busy();
        let start = dimmed(!can_start, colors, |colors| {
            main_button("convert", label, colors)
                .px(px(16.0))
                .on_click(cx.listener(|this, _, _, cx| this.start(cx)))
        });
        file_table::card(colors)
            .child(setting(
                "Format",
                Some(note),
                choices("Format", formats.into(), colors),
                colors,
            ))
            .child(setting(
                "Longest side",
                Some("In pixels. Smaller pictures stay as they are"),
                choices("Longest side", sizes.into(), colors),
                colors,
            ))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        message("hint", self.hint(), Urgency::WhenQuiet)
                            .flex_1()
                            .min_w_0()
                            .text_color(colors.quiet),
                    )
                    .child(start),
            )
    }
}

const EMPTY: &str = "Drop pictures here";
const ABOUT: &str =
    "boomrust saves PNG, JPEG and WebP pictures in another format, or smaller. The old files stay.";

impl Render for ConvertPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let problem = self.problem.clone().map(|problem| alert(problem, colors));
        let page = drop::watch(file_table::page(), cx).track_focus(&self.home);
        let page = page.child(drop::area(cx)).children(problem);
        if self.files.is_empty() {
            let choose = main_button("choose", "Choose Pictures…", colors)
                .px(px(16.0))
                .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
            return page.child(nothing(icons::CONVERT, EMPTY, ABOUT.into(), colors).child(choose));
        }
        let rows = cx.processor(move |this: &mut Self, rows: Range<usize>, _, cx| {
            rows.filter_map(|row| this.row(row, colors, cx)).collect()
        });
        let list = uniform_list("files", self.files.len(), rows);
        page.child(file_table::table(list, colors))
            .child(self.bottom(colors, cx))
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{
        Entity, ExternalPaths, FileDropEvent, TestAppContext, VisualTestContext, point, size,
    };

    use super::*;
    use crate::{
        core::{files, picture::Picture},
        ui::{keys::bind, stand_in::StandIn},
    };

    type Opened<'a> = (Entity<ConvertPage>, Rc<StandIn>, &'a mut VisualTestContext);

    fn open(cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(bind);
        let outside = StandIn::new();
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let page = ConvertPage::new(shared, cx);
            page.focus(window, cx);
            page
        });
        cx.simulate_resize(size(px(600.0), px(560.0)));
        cx.run_until_parked();
        (view, outside, cx)
    }

    fn picture(outside: &StandIn, name: &str) -> PathBuf {
        let path = outside.folder.path().join(name);
        let picture = Picture::new(2000, 10, [9, 9, 9, 255].repeat(20_000)).unwrap();
        std::fs::write(&path, files::encode(&picture, Format::Png, 0).unwrap()).unwrap();
        path
    }

    fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
        let name: &'static str = crate::ui::controls::text_name(text).leak();
        cx.debug_bounds(name).is_some()
    }

    fn start(view: &Entity<ConvertPage>, cx: &mut VisualTestContext) {
        view.update(cx, ConvertPage::start);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn dropped_pictures_are_converted(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        assert!(cx.debug_bounds("Choose Pictures…").is_some());
        start(&view, cx);
        let one = picture(&outside, "one.png");
        let bad = outside.folder.path().join("bad.png");
        std::fs::write(&bad, "no picture").unwrap();
        let position = point(px(100.0), px(100.0));
        for _ in 0..2 {
            let paths = ExternalPaths([one.clone(), bad.clone()].into_iter().collect());
            for event in [
                FileDropEvent::Entered { position, paths },
                FileDropEvent::Submit { position },
            ] {
                cx.simulate_event(event);
                cx.run_until_parked();
            }
        }
        view.update(cx, |view, _| {
            assert_eq!(view.files.len(), 2, "each only once")
        });
        let small = Wish {
            longest: Some(1280),
            ..view.update(cx, |view, _| view.wish)
        };
        view.update(cx, |view, cx| view.set(small, cx));
        start(&view, cx);
        cx.run_until_parked();
        let new = outside.folder.path().join("one.jpg");
        assert_eq!(files::open(&new).unwrap().size(), (1280, 6));
        assert!(sees(cx, "boomrust opens PNG, JPEG and WebP pictures."));
        // Nothing is made twice, until something else is wanted.
        start(&view, cx);
        cx.run_until_parked();
        let count = || {
            std::fs::read_dir(outside.folder.path())
                .unwrap()
                .flatten()
                .filter(|file| file.file_name().to_string_lossy().starts_with("one"))
                .count()
        };
        assert_eq!(count(), 2);
        let webp = Wish {
            format: Format::WebP,
            ..small
        };
        view.update(cx, |view, cx| view.set(webp, cx));
        start(&view, cx);
        cx.run_until_parked();
        assert_eq!(count(), 3);
        view.update(cx, |view, cx| view.remove(1, cx));
        view.update(cx, |view, _| assert_eq!(view.files.len(), 1));
    }

    #[gpui::test]
    fn what_failed_can_be_tried_again(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let path = outside.folder.path().join("late.png");
        view.update(cx, |view, cx| view.add(vec![path.clone()], cx));
        start(&view, cx);
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(view.failed()));
        picture(&outside, "late.png");
        start(&view, cx);
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(!view.failed()));
        assert!(outside.folder.path().join("late.jpg").exists());
    }

    #[gpui::test]
    fn the_window_waits_for_the_file(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let paths = vec![picture(&outside, "a.png"), picture(&outside, "b.png")];
        view.update(cx, |view, cx| {
            view.add(paths, cx);
            view.files[0].stage = Stage::Working;
            assert!(!view.may_close(cx));
            assert!(view.hint().starts_with("boomrust closes"));
            view.files[0].stage = Stage::Waiting;
            assert!(view.may_close(cx));
        });
    }

    #[gpui::test]
    fn pictures_can_be_chosen(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let paths = vec![picture(&outside, "a.png"), picture(&outside, "b.png")];
        view.update(cx, ConvertPage::choose);
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| Some(paths));
        cx.run_until_parked();
        view.update(cx, |view, _| assert_eq!(view.waiting(), 2));
        assert!(sees(cx, "a.png") && sees(cx, "b.png"));
    }

    #[gpui::test]
    fn many_pictures_leave_the_buttons_in_sight(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        let long = "a very long name ".repeat(20);
        let paths = (0..40).map(|number| format!("/{number} {long}.png").into());
        let paths = paths.collect();
        view.update(cx, |view, cx| view.add(paths, cx));
        cx.run_until_parked();
        let hint = "The new files go next to the old ones, which stay.";
        let hint: &'static str = crate::ui::controls::text_name(hint).leak();
        assert!(cx.debug_bounds(hint).unwrap().bottom() < px(560.0));
    }
}
