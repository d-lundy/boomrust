//! The area Files: save pictures in another format, and give files new names.

use gpui::{App, Context, Div, Entity, EventEmitter, Window, div, prelude::*, px};

use super::{Area, Hub, MainWindow, asks_to_close};
use crate::{
    core::settings::{Settings, Switch},
    ui::{
        controls::{Choice, Colors, button, choices, heading},
        convert::ConvertPage,
        rename::RenamePage,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Work {
    #[default]
    Convert,
    Rename,
}

impl Work {
    const ALL: [Self; 2] = [Self::Convert, Self::Rename];

    fn name(self) -> &'static str {
        match self {
            Self::Convert => "Convert Pictures",
            Self::Rename => "Rename Files",
        }
    }

    fn is_shown(self, settings: &Settings) -> bool {
        settings.is_on(match self {
            Self::Convert => Switch::ConvertPictures,
            Self::Rename => Switch::RenameFiles,
        })
    }
}

/// Both pages, made when they are seen first. They stay while the window is away, because they can be at work.
#[derive(Default)]
pub struct Files {
    pub open: Work,
    pub convert: Option<Entity<ConvertPage>>,
    pub rename: Option<Entity<RenamePage>>,
}

/// The last file is complete, and the user has closed the window before.
pub struct Complete;

impl Hub {
    /// What is still at work on a file. Then the process must not end, and `Complete` comes after that.
    pub(super) fn at_work(&mut self, cx: &mut Context<Self>) -> Option<Work> {
        let convert = self.files.convert.as_ref();
        let converts = convert.is_some_and(|page| !page.update(cx, ConvertPage::may_close));
        let rename = self.files.rename.as_ref();
        let renames = rename.is_some_and(|page| !page.update(cx, RenamePage::may_close));
        match (converts, renames) {
            (true, _) => Some(Work::Convert),
            (_, true) => Some(Work::Rename),
            _ => None,
        }
    }

    /// Ends the process when a page says so, if nothing else speaks against it.
    fn wait_for<P: EventEmitter<Complete>>(page: &Entity<P>, cx: &mut Context<Self>) {
        cx.subscribe(page, |_, _, _: &Complete, cx| {
            let hub = cx.entity();
            cx.defer(move |cx| {
                if !asks_to_close(&hub, cx) {
                    cx.quit();
                }
            });
        })
        .detach();
    }
}

impl MainWindow {
    /// Whether the window has to stay for now: until a file is complete, or because it asks something.
    pub(super) fn asks_to_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(work) = self.hub.update(cx, Hub::at_work) {
            self.show_work(work, window, cx);
            return true;
        }
        self.asks_about_snippet(window, cx)
    }

    fn works(&self, cx: &App) -> Vec<Work> {
        let settings = &self.hub.read(cx).settings;
        let all = Work::ALL.into_iter();
        all.filter(|work| work.is_shown(settings)).collect()
    }

    /// The one that is open, or the other if that is turned off.
    fn work(&self, cx: &App) -> Work {
        let (all, open) = (self.works(cx), self.hub.read(cx).files.open);
        let found = all.iter().find(|work| **work == open);
        found.or(all.first()).copied().unwrap_or_default()
    }

    /// Opens it, and the keyboard goes there.
    pub(super) fn show_work(&mut self, work: Work, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to(Area::Files, cx);
        self.hub.update(cx, |hub, _| hub.files.open = work);
        self.focus_work(window, cx);
        cx.notify();
    }

    pub(super) fn focus_work(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.work(cx) {
            Work::Convert => self
                .convert(cx)
                .update(cx, |page, cx| page.focus(window, cx)),
            Work::Rename => self
                .rename(cx)
                .update(cx, |page, cx| page.focus(window, cx)),
        }
    }

    fn convert(&self, cx: &mut Context<Self>) -> Entity<ConvertPage> {
        self.hub.update(cx, |hub, cx| {
            if let Some(open) = &hub.files.convert {
                return open.clone();
            }
            let outside = hub.outside.clone();
            let new = cx.new(|cx| ConvertPage::new(outside, cx));
            Hub::wait_for(&new, cx);
            hub.files.convert = Some(new.clone());
            new
        })
    }

    fn rename(&self, cx: &mut Context<Self>) -> Entity<RenamePage> {
        self.hub.update(cx, |hub, cx| {
            if let Some(open) = &hub.files.rename {
                return open.clone();
            }
            let new = cx.new(RenamePage::new);
            Hub::wait_for(&new, cx);
            hub.files.rename = Some(new.clone());
            new
        })
    }

    pub(super) fn add_files(&mut self, cx: &mut Context<Self>) {
        if self.hub.read(cx).area == Area::Files {
            match self.work(cx) {
                Work::Convert => self.convert(cx).update(cx, ConvertPage::choose),
                Work::Rename => self.rename(cx).update(cx, RenamePage::choose),
            }
        }
    }

    /// Converts. New names need a look at the list first, so they have only their button.
    pub(super) fn start_work(&mut self, cx: &mut Context<Self>) {
        if self.hub.read(cx).area == Area::Files && self.work(cx) == Work::Convert {
            self.convert(cx).update(cx, ConvertPage::start);
        }
    }

    fn clear_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.work(cx) {
            Work::Convert => self.convert(cx).update(cx, ConvertPage::clear),
            Work::Rename => self.rename(cx).update(cx, RenamePage::clear),
        }
        self.focus_work(window, cx);
    }

    pub(super) fn files(&mut self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let (open, all) = (self.work(cx), self.works(cx));
        let top = if all.len() > 1 {
            let all = all.into_iter().map(|work| {
                let show = cx.listener(move |this: &mut Self, _: &(), window, cx| {
                    this.hub.update(cx, |hub, _| hub.files.open = work);
                    this.focus_work(window, cx);
                    cx.notify();
                });
                Choice::new(work.name(), work.name(), work == open, show)
            });
            choices("What to do", all.collect(), colors).into_any_element()
        } else {
            heading(open.name()).into_any_element()
        };
        let (page, has_files) = match open {
            Work::Convert => {
                let page = self.convert(cx);
                let has_files = page.read(cx).has_files();
                (page.into_any_element(), has_files)
            }
            Work::Rename => {
                let page = self.rename(cx);
                let has_files = page.read(cx).has_files();
                (page.into_any_element(), has_files)
            }
        };
        // An empty page has its own button.
        let buttons = has_files.then(|| {
            let clear = button("clear", "Clear List", colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, window, cx| this.clear_files(window, cx)));
            let add = button("add", "Add Files…", colors)
                .px(px(12.0))
                .on_click(cx.listener(|this, _, _, cx| this.add_files(cx)));
            div().flex().gap(px(8.0)).child(clear).child(add)
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px(px(24.0))
            .pt(px(4.0))
            .pb(px(24.0))
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .child(top)
                    .children(buttons),
            )
            .child(page)
    }
}
