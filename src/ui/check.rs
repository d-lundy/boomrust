//! The window that checks whether a file is the one that a web page promised.

use std::{
    path::PathBuf,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};

use gpui::{
    AnyElement, Context, Div, Entity, FontWeight, PathPromptOptions, Task, Window, div, prelude::*,
    px,
};

use super::{
    controls::{
        BAR, Colors, SMALL, STATUS_ICON, Urgency, alert, button, keep_focus, message, root,
        title_bar, window_buttons, window_buttons_width, words,
    },
    drop::{self, TakesFiles},
    frame, icons,
    keys::{AddImage, CHECK, CloseWindow},
    outside::Shared,
    search_field::{Changed, SearchField},
    words,
};
use crate::{
    core::{
        checksum::{self, Progress},
        convert::size_text,
        message::ToWindow,
    },
    platform,
};

pub const WIDTH: f32 = 600.0;
pub const HEIGHT: f32 = 344.0;

const EMPTY: &str = "Drop a file here to see its SHA-256, and whether it is the right file.";
const PASTE: &str = "Paste the SHA-256 from the web page";
const RIGHT: &str = "It is the same. The file is complete and unchanged.";
const WRONG: &str =
    "It is different. The file is damaged, or not the one from that page. Don't open it.";

enum Stage {
    Reading(Arc<Progress>),
    Done(String),
    Failed(String),
}

struct Chosen {
    path: PathBuf,
    size: u64,
    stage: Stage,
    /// Ends with this file.
    _work: Task<()>,
}

pub struct CheckWindow {
    outside: Shared,
    expected: Entity<SearchField>,
    chosen: Option<Chosen>,
    dragged: Vec<PathBuf>,
    problem: Option<String>,
    is_copied: bool,
}

impl TakesFiles for CheckWindow {
    fn dragged(&mut self) -> &mut Vec<PathBuf> {
        &mut self.dragged
    }

    fn take(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        match <[PathBuf; 1]>::try_from(paths) {
            Ok([path]) => self.open(path, cx),
            Err(_) => {
                self.problem = Some("boomrust checks one file at a time.".into());
                cx.notify();
            }
        }
    }
}

impl Drop for Chosen {
    fn drop(&mut self) {
        if let Stage::Reading(progress) = &self.stage {
            progress.is_over.store(true, Relaxed);
        }
    }
}

impl CheckWindow {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let expected = cx.new(|cx| SearchField::for_name(PASTE, "", window, cx));
        cx.subscribe(&expected, |_, _, _: &Changed, cx| cx.notify())
            .detach();
        let home = expected.read(cx).focus.clone();
        keep_focus(&home, window, cx);
        Self {
            outside,
            expected,
            chosen: None,
            dragged: Vec::new(),
            problem: None,
            is_copied: false,
        }
    }

    pub fn hear(&mut self, message: &ToWindow, cx: &mut Context<Self>) {
        if let ToWindow::Close = message {
            cx.quit();
        }
    }

    fn choose(&mut self, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Check".into()),
        });
        cx.spawn(async move |this, cx| {
            let paths = paths.await;
            let _ = this.update(cx, |this, cx| match paths {
                Ok(Ok(Some(paths))) => this.take(paths, cx),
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

    fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.problem = None;
        self.is_copied = false;
        let size = match checksum::size(&path) {
            Ok(size) => size,
            Err(reason) => {
                self.chosen = None;
                self.problem = Some(format!("{}: {reason}", files_name(&path)));
                cx.notify();
                return;
            }
        };
        let progress = Arc::new(Progress::default());
        let (from, counts) = (path.clone(), progress.clone());
        let reading = cx
            .background_executor()
            .spawn(async move { checksum::of_file(&from, &counts) });
        let work = cx.spawn(async move |this, cx| {
            let sum = reading.await;
            let _ = this.update(cx, |this, cx| {
                if let Some(chosen) = &mut this.chosen {
                    chosen.stage = match sum {
                        Ok(sum) => Stage::Done(sum),
                        Err(reason) => Stage::Failed(reason),
                    };
                    cx.notify();
                }
            });
        });
        self.chosen = Some(Chosen {
            path,
            size,
            stage: Stage::Reading(progress),
            _work: work,
        });
        // Shows how far it is, only while it reads.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                let goes_on = this.update(cx, |this, cx| {
                    cx.notify();
                    matches!(&this.chosen, Some(chosen) if matches!(chosen.stage, Stage::Reading(_)))
                });
                if goes_on.ok() != Some(true) {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(Chosen {
            stage: Stage::Done(sum),
            ..
        }) = &self.chosen
        {
            match self.outside.copy_text(sum) {
                Ok(()) => (self.is_copied, self.problem) = (true, None),
                Err(reason) => {
                    self.problem = Some(format!("This could not be copied. {reason}"));
                }
            }
            cx.notify();
        }
    }

    /// Whether it is the right file, as soon as both sums are there.
    fn verdict(&self, colors: Colors, cx: &Context<Self>) -> Option<Div> {
        let chosen = self.chosen.as_ref()?;
        let line = |shape, color, text: String, urgency| {
            div()
                .flex()
                .gap(px(8.0))
                .child(icons::icon(shape, color).flex_none().size(px(STATUS_ICON)))
                .child(
                    message("verdict", text, urgency)
                        .flex_1()
                        .min_w_0()
                        .text_color(color),
                )
        };
        let expected = checksum::expected(self.expected.read(cx).text(), &files_name(&chosen.path));
        let bad = |text| line(icons::ALERT, colors.error, text, Urgency::AtOnce);
        match (expected?, &chosen.stage) {
            (Err(reason), _) => Some(bad(reason)),
            (Ok(expected), Stage::Done(sum)) if expected == *sum => {
                let text = RIGHT.to_owned();
                Some(line(icons::DONE, colors.good, text, Urgency::WhenQuiet))
            }
            (Ok(_), Stage::Done(_)) => Some(bad(WRONG.into())),
            _ => None,
        }
    }

    fn file(&self, chosen: &Chosen, colors: Colors, cx: &mut Context<Self>) -> Div {
        let another = button("choose", "Another File…", colors)
            .px(px(12.0))
            .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
        let about = div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(words("name", files_name(&chosen.path)).truncate())
                    .child(
                        words("size", size_text(chosen.size))
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    ),
            )
            .child(another);
        let sum = match &chosen.stage {
            Stage::Reading(progress) => {
                let read = progress.read.load(Relaxed).min(chosen.size);
                // An empty file is read at once.
                let percent = (read as f64 / chosen.size.max(1) as f64 * 100.0) as u32;
                words("reading", format!("Reading… {percent} %"))
                    .text_color(colors.quiet)
                    .into_any_element()
            }
            Stage::Failed(reason) => {
                alert(format!("The file could not be read. {reason}"), colors).into_any_element()
            }
            Stage::Done(sum) => {
                let label = if self.is_copied { "Copied" } else { "Copy" };
                let copy = button("copy", label, colors)
                    .aria_label("Copy the SHA-256")
                    .px(px(12.0))
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx)));
                // In two halves, which are easier to compare than one long line.
                let (one, other) = sum.split_at(sum.len() / 2);
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(SMALL))
                            .child(words("kind", "SHA-256").text_color(colors.quiet))
                            .child(
                                words("sum", format!("{one}\n{other}"))
                                    .aria_value(sum.clone())
                                    .font_family(platform::text::fixed_width()),
                            ),
                    )
                    .child(copy)
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(about)
            .child(sum)
            .child(self.expected.clone())
            .children(self.verdict(colors, cx))
    }

    fn body(&self, colors: Colors, cx: &mut Context<Self>) -> AnyElement {
        let page = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(16.0))
            .p(px(16.0))
            .children(self.problem.clone().map(|problem| alert(problem, colors)));
        match &self.chosen {
            Some(chosen) => page.child(self.file(chosen, colors, cx)),
            None => {
                let choose = button("choose", "Choose a File…", colors)
                    .px(px(16.0))
                    .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
                page.child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap(px(16.0))
                        .child(words("empty", EMPTY).text_color(colors.quiet))
                        .child(choose),
                )
            }
        }
        .into_any_element()
    }
}

fn files_name(path: &std::path::Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

impl Render for CheckWindow {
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
                    .child("Check a File"),
            );
        let page = drop::watch(root(colors), cx)
            .key_context(CHECK)
            .on_action(cx.listener(|_, _: &CloseWindow, window, _| window.remove_window()))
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
                    .child(self.body(colors, cx)),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui::{ExternalPaths, FileDropEvent, TestAppContext, VisualTestContext, point, size};

    use super::*;
    use crate::ui::{
        keys::bind,
        stand_in::{StandIn, check_controls, keys},
    };

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    type Opened<'a> = (Entity<CheckWindow>, Rc<StandIn>, &'a mut VisualTestContext);

    fn open(cx: &mut TestAppContext) -> Opened<'_> {
        cx.update(bind);
        let outside = StandIn::new();
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| CheckWindow::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        cx.run_until_parked();
        (view, outside, cx)
    }

    fn drop_files(cx: &mut VisualTestContext, paths: &[PathBuf]) {
        let position = point(px(100.0), px(100.0));
        let paths = ExternalPaths(paths.iter().cloned().collect());
        for event in [
            FileDropEvent::Entered { position, paths },
            FileDropEvent::Submit { position },
        ] {
            cx.simulate_event(event);
            cx.run_until_parked();
        }
    }

    fn sees(cx: &mut VisualTestContext, text: &str) -> bool {
        let name: &'static str = crate::ui::controls::text_name(text).leak();
        cx.debug_bounds(name).is_some()
    }

    #[gpui::test]
    fn a_dropped_file_is_compared(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        assert!(sees(cx, EMPTY));
        check_controls(cx, 1);
        let path = outside.folder.path().join("a.iso");
        std::fs::write(&path, "abc").unwrap();
        drop_files(cx, std::slice::from_ref(&path));
        assert!(sees(cx, &format!("{}\n{}", &ABC[..32], &ABC[32..])));
        assert!(!sees(cx, RIGHT) && !sees(cx, WRONG));
        // It can be typed or pasted without a click.
        cx.simulate_input(&format!("SHA256: {}", ABC.to_uppercase()));
        assert!(sees(cx, RIGHT));
        cx.simulate_input("0");
        assert!(sees(
            cx,
            "This is not a SHA-256. It has 64 digits and letters from a to f."
        ));
        keys(cx, "backspace backspace");
        cx.simulate_input("e");
        assert!(sees(cx, WRONG));
        check_controls(cx, 2);
        view.update(cx, |view, cx| view.copy(cx));
        assert_eq!(*outside.copied_text.borrow(), [ABC]);
        view.update(cx, |view, _| assert!(view.is_copied));
        // Another file is compared with the same sum.
        std::fs::write(&path, "abcd").unwrap();
        drop_files(cx, &[path]);
        view.update(cx, |view, _| assert!(!view.is_copied));
        assert!(sees(cx, WRONG));
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn what_can_not_be_read_says_why(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let folder = outside.folder.path().to_owned();
        drop_files(cx, &[folder.join("a"), folder.join("b")]);
        view.update(cx, |view, _| {
            let problem = view.problem.clone().unwrap();
            assert_eq!(problem, "boomrust checks one file at a time.");
        });
        drop_files(cx, &[folder]);
        view.update(cx, |view, _| {
            assert!(view.chosen.is_none());
            assert!(view.problem.as_ref().unwrap().ends_with("not a file."));
        });
    }

    #[gpui::test]
    fn another_file_ends_the_first(cx: &mut TestAppContext) {
        let (view, outside, cx) = open(cx);
        let path = outside.folder.path().join("b");
        std::fs::write(&path, "").unwrap();
        let progress = Arc::new(Progress::default());
        view.update(cx, |view, cx| {
            view.chosen = Some(Chosen {
                path: "/first".into(),
                size: 200,
                stage: Stage::Reading(progress.clone()),
                _work: Task::ready(()),
            });
            progress.read.store(50, Relaxed);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(sees(cx, "Reading… 25 %"));
        keys(
            cx,
            if cfg!(target_os = "macos") {
                "cmd-o"
            } else {
                "ctrl-o"
            },
        );
        cx.simulate_path_prompt_response(|_| Some(vec![path]));
        cx.run_until_parked();
        assert!(progress.is_over.load(Relaxed));
        view.update(cx, |view, _| {
            let chosen = view.chosen.as_ref().unwrap();
            assert!(matches!(&chosen.stage, Stage::Done(sum) if sum.starts_with("e3b0c442")));
        });
    }
}
