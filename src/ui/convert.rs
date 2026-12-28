//! The window that saves pictures in another format or size.

use std::path::PathBuf;

use gpui::{
    AnyElement, Context, Div, DragMoveEvent, Entity, ExternalPaths, FocusHandle, FontWeight,
    MouseUpEvent, PathPromptOptions, Window, canvas, div, prelude::*, px,
};

use super::{
    controls::{
        BAR, Choice, Colors, Look, SMALL, alert, button, choices, dimmed, icon_button, keep_focus,
        main_button, root, rows, setting, title_bar, window_buttons, window_buttons_width, words,
    },
    frame, icons,
    keys::{AddImage, CONVERT, CloseWindow, Save},
    outside::Shared,
    words,
};
use crate::core::{
    convert::{self, Done, Wish, size_text},
    files::Format,
};

pub const WIDTH: f32 = 600.0;
pub const HEIGHT: f32 = 560.0;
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
    stage: Stage,
}

pub struct ConvertWindow {
    home: FocusHandle,
    files: Vec<File>,
    wish: Wish,
    /// Files that the user drags over the window right now.
    dragged: Vec<PathBuf>,
    problem: Option<String>,
    /// The user has closed the window, and it goes as soon as the file is complete.
    closes: bool,
}

impl ConvertWindow {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let home = cx.focus_handle();
        window.focus(&home, cx);
        keep_focus(&home, window, cx);
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let may_close = view.update(cx, |this, _| this.may_close());
            may_close.unwrap_or(true)
        });
        let settings = outside.settings_file().load().settings;
        Self {
            home,
            files: Vec::new(),
            wish: Wish {
                format: Format::Jpeg,
                jpeg_quality: settings.jpeg_quality,
                longest: None,
            },
            dragged: Vec::new(),
            problem: None,
            closes: false,
        }
    }

    /// The process ends with its window, and would leave half a file behind.
    pub fn may_close(&mut self) -> bool {
        self.closes = self.is_busy();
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

    fn add(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.problem = None;
        for path in paths {
            if !self.files.iter().any(|file| file.path == path) {
                let stage = Stage::Waiting;
                self.files.push(File { path, stage });
            }
        }
        cx.notify();
    }

    fn is_busy(&self) -> bool {
        let mut files = self.files.iter();
        files.any(|file| matches!(file.stage, Stage::Working))
    }

    fn waiting(&self) -> usize {
        let files = self.files.iter();
        files
            .filter(|file| matches!(file.stage, Stage::Waiting))
            .count()
    }

    fn failed(&self) -> bool {
        let mut files = self.files.iter();
        files.any(|file| matches!(file.stage, Stage::Failed(_)))
    }

    /// With another wish, everything can be converted again.
    fn set(&mut self, wish: Wish, cx: &mut Context<Self>) {
        if wish != self.wish && !self.is_busy() {
            self.wish = wish;
            for file in &mut self.files {
                file.stage = Stage::Waiting;
            }
            cx.notify();
        }
    }

    fn remove(&mut self, position: usize, cx: &mut Context<Self>) {
        if !self.is_busy() && position < self.files.len() {
            self.files.remove(position);
            cx.notify();
        }
    }

    /// Converts all that wait. One after the other, because large pictures need much memory.
    fn start(&mut self, cx: &mut Context<Self>) {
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
                        cx.quit();
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn row(
        &self,
        position: usize,
        file: &File,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (note, is_bad) = match &file.stage {
            Stage::Waiting => (String::new(), false),
            Stage::Working => ("Converting…".into(), false),
            Stage::Failed(reason) => (reason.clone(), true),
            Stage::Done(done) => {
                let sizes = [done.before, done.after].map(size_text);
                let text = format!("{}: {} → {}", name_of(&done.path), sizes[0], sizes[1]);
                (text, false)
            }
        };
        let remove = icon_button(
            ("remove", position),
            icons::CLOSE,
            "Remove from the list",
            Look::Bare,
            colors,
        )
        .on_click(cx.listener(move |this, _, _, cx| this.remove(position, cx)));
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(words(("name", position), name_of(&file.path)).truncate())
                    .when(!note.is_empty(), |row| {
                        row.child(
                            words(("note", position), note)
                                .truncate()
                                .text_size(px(SMALL))
                                .text_color(if is_bad { colors.error } else { colors.quiet }),
                        )
                    }),
            )
            .child(dimmed(remove, self.is_busy()))
            .into_any_element()
    }

    fn list(&self, colors: Colors, cx: &mut Context<Self>) -> AnyElement {
        if self.files.is_empty() {
            let choose = button("choose", "Choose Pictures…", colors)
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
        let files = self.files.iter().enumerate();
        let files = files
            .map(|(position, file)| self.row(position, file, colors, cx))
            .collect();
        div()
            .id("files")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .px(px(16.0))
            .pb(px(16.0))
            .children(rows(files, colors))
            .into_any_element()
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
            Format::Png => "Keeps every pixel. Best for screenshots and drawings",
            Format::WebP => "Keeps every pixel, and is smaller than PNG",
        };
        let label = match self.waiting() {
            0 if self.failed() => "Try Again".into(),
            0 | 1 => "Convert".into(),
            count => format!("Convert {count} Pictures"),
        };
        let add = button("add", "Add Pictures…", colors)
            .px(px(16.0))
            .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
        let start = main_button("convert", label, colors)
            .px(px(16.0))
            .on_click(cx.listener(|this, _, _, cx| this.start(cx)));
        let can_start = (self.waiting() > 0 || self.failed()) && !self.is_busy();
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(16.0))
            .p(px(16.0))
            .border_t_1()
            .border_color(colors.line)
            .children(self.problem.clone().map(|problem| alert(problem, colors)))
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
                    .gap(px(8.0))
                    .child(
                        words("hint", "The new files are next to the old ones.")
                            .flex_1()
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    )
                    .children((!self.files.is_empty()).then_some(add))
                    .child(dimmed(start, !can_start)),
            )
    }
}

const EMPTY: &str = "Drop PNG, JPEG or WebP pictures here.";

fn name_of(path: &std::path::Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// GPUI ignores a drop if a key was the last thing before it, so this takes it.
fn listen(this: &Entity<ConvertWindow>, window: &mut Window) {
    let view = this.downgrade();
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase.bubble() {
            let is_dropping = cx.has_active_drag();
            let _ = view.update(cx, |this, cx| {
                let paths = std::mem::take(&mut this.dragged);
                if is_dropping && !paths.is_empty() {
                    this.add(paths, cx);
                }
            });
        }
    });
}

impl Render for ConvertWindow {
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
        let bar = title_bar()
            .h(px(BAR))
            .pl(px(left))
            .pr(px(16.0 + window_buttons_width(window, cx)))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Convert Pictures"),
            );
        let this = cx.entity();
        let page = root(colors)
            .key_context(CONVERT)
            .track_focus(&self.home)
            .on_action(cx.listener(|this, _: &CloseWindow, window, _| {
                if this.may_close() {
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &AddImage, _, cx| this.choose(cx)))
            .on_action(cx.listener(|this, _: &Save, _, cx| this.start(cx)))
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<ExternalPaths>, _, cx| {
                    this.dragged = event.drag(cx).paths().to_vec();
                }),
            )
            .child(
                frame::round(div(), window, true, true)
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(
                        canvas(|_, _, _| (), move |_, (), window, _| listen(&this, window))
                            .absolute()
                            .size_full(),
                    )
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
    use std::rc::Rc;

    use gpui::{FileDropEvent, TestAppContext, VisualTestContext, point, size};

    use super::*;
    use crate::{
        core::{files, picture::Picture},
        ui::{
            keys::bind,
            stand_in::{StandIn, check_controls, keys, press},
        },
    };

    type Opened<'a> = (
        Entity<ConvertWindow>,
        Rc<StandIn>,
        &'a mut VisualTestContext,
    );

    fn open(cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(bind);
        let outside = StandIn::new();
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| ConvertWindow::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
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

    const START: &str = if cfg!(target_os = "macos") {
        "cmd-s"
    } else {
        "ctrl-s"
    };

    #[gpui::test]
    fn dropped_pictures_are_converted(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        assert!(sees(cx, EMPTY));
        keys(cx, START);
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
        keys(cx, START);
        cx.run_until_parked();
        let new = outside.folder.path().join("one.jpg");
        assert_eq!(files::open(&new).unwrap().size(), (1280, 6));
        assert!(sees(cx, "boomrust opens PNG, JPEG and WebP pictures."));
        // Nothing is made twice, until something else is wanted.
        keys(cx, START);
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
        keys(cx, START);
        cx.run_until_parked();
        assert_eq!(count(), 3);
        view.update(cx, |view, cx| view.remove(1, cx));
        view.update(cx, |view, _| assert_eq!(view.files.len(), 1));
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn what_failed_can_be_tried_again(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let path = outside.folder.path().join("late.png");
        view.update(cx, |view, cx| view.add(vec![path.clone()], cx));
        keys(cx, START);
        cx.run_until_parked();
        view.update(cx, |view, _| assert!(view.failed()));
        picture(&outside, "late.png");
        keys(cx, START);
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
        });
        keys(cx, "escape");
        assert_eq!(cx.windows().len(), 1);
        view.update(cx, |view, _| {
            assert!(view.closes);
            view.files[0].stage = Stage::Waiting;
        });
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn pictures_can_be_chosen(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let paths = vec![picture(&outside, "a.png"), picture(&outside, "b.png")];
        keys(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-o"
            } else {
                "ctrl-o"
            },
        );
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| Some(paths));
        cx.run_until_parked();
        view.update(cx, |view, _| assert_eq!(view.waiting(), 2));
        assert!(sees(cx, "a.png") && sees(cx, "b.png"));
        press(cx, "tab");
        check_controls(cx, 5);
    }

    #[gpui::test]
    fn many_pictures_leave_the_buttons_in_sight(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        let long = "a very long name ".repeat(20);
        let paths = (0..40).map(|number| format!("/{number} {long}.png").into());
        let paths = paths.collect();
        view.update(cx, |view, cx| view.add(paths, cx));
        cx.run_until_parked();
        let hint = "The new files are next to the old ones.";
        let hint: &'static str = crate::ui::controls::text_name(hint).leak();
        assert!(cx.debug_bounds(hint).unwrap().bottom() < px(HEIGHT));
    }
}
