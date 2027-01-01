//! The area Clipboard: what was copied, texts that are needed often, and passwords.

use gpui::{Context, Div, Entity, Window, div, prelude::*, px};

use super::{Area, MainWindow};
use crate::{
    core::settings::{Settings, Switch},
    ui::{
        controls::{Choice, Colors, choices, main_button},
        snippets::SnippetsWindow,
    },
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    History,
    Snippets,
    Passwords,
}

impl Part {
    const ALL: [Self; 3] = [Self::History, Self::Snippets, Self::Passwords];

    fn name(self) -> &'static str {
        match self {
            Self::History => "History",
            Self::Snippets => "Snippets",
            Self::Passwords => "Passwords",
        }
    }

    fn is_shown(self, settings: &Settings) -> bool {
        match self {
            Self::History => {
                settings.is_on(Switch::ClipboardHistory) || settings.is_on(Switch::ChangeText)
            }
            Self::Snippets => settings.is_on(Switch::TextSnippets),
            Self::Passwords => settings.is_on(Switch::PasswordMaker),
        }
    }
}

impl MainWindow {
    fn parts(&self, cx: &Context<Self>) -> Vec<Part> {
        let settings = &self.hub.read(cx).settings;
        let all = Part::ALL.into_iter();
        all.filter(|part| part.is_shown(settings)).collect()
    }

    /// The one that is open, or the first if that is turned off.
    pub(super) fn part(&self, cx: &Context<Self>) -> Part {
        let all = self.parts(cx);
        let open = all.iter().find(|part| **part == self.part);
        open.or(all.first()).copied().unwrap_or_default()
    }

    /// Opens it, and the keyboard goes there.
    pub(super) fn show_part(&mut self, part: Part, window: &mut Window, cx: &mut Context<Self>) {
        self.go_to(Area::Clipboard, cx);
        self.part = part;
        self.passwords.forget();
        self.focus_part(window, cx);
        cx.notify();
    }

    pub(super) fn focus_part(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.part(cx) {
            Part::History => {
                self.look_at_clipboard(cx);
                self.focus_copies(window, cx);
            }
            Part::Snippets => {
                let snippets = self.snippets(window, cx);
                snippets.update(cx, |snippets, cx| {
                    snippets.look(cx);
                    window.focus(&snippets.home(cx), cx);
                });
            }
            Part::Passwords => self.focus_password(window, cx),
        }
    }

    /// They stay while the window is away, because something may not be saved yet.
    fn snippets(&self, window: &mut Window, cx: &mut Context<Self>) -> Entity<SnippetsWindow> {
        if let Some(open) = &self.hub.read(cx).snippets {
            return open.clone();
        }
        let outside = self.hub.read(cx).outside.clone();
        let new = cx.new(|cx| SnippetsWindow::on_page(outside, window, cx));
        cx.observe(&new, |_, _, cx| cx.notify()).detach();
        self.hub
            .update(cx, |hub, _| hub.snippets = Some(new.clone()));
        new
    }

    /// Asks if a snippet would be lost. `false` if there is nothing to ask.
    pub(super) fn asks_about_snippet(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(snippets) = self.hub.read(cx).snippets.clone() else {
            return false;
        };
        if !snippets.update(cx, |snippets, cx| snippets.is_changed(cx)) {
            return false;
        }
        self.show_part(Part::Snippets, window, cx);
        snippets.update(cx, |snippets, cx| snippets.ask_to_leave(true, window, cx));
        true
    }

    pub(super) fn clipboard(
        &mut self,
        colors: Colors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let (open, all) = (self.part(cx), self.parts(cx));
        let parts = (all.len() > 1).then(|| {
            let all = all.into_iter().map(|part| {
                let show = cx.listener(move |this: &mut Self, _: &(), window, cx| {
                    this.show_part(part, window, cx);
                });
                Choice::new(part.name(), part.name(), part == open, show)
            });
            choices("Show", all.collect(), colors)
        });
        let (end, content) = match open {
            Part::History => {
                let clear = self.clear_button(colors, cx);
                let page = self.copies_page(colors, window, cx);
                (clear, page.into_any_element())
            }
            Part::Snippets => {
                let snippets = self.snippets(window, cx);
                let new = snippets.read(cx).can_add().then(|| {
                    let snippets = snippets.clone();
                    main_button("new", "New Snippet", colors)
                        .px(px(16.0))
                        .on_click(move |_, window, cx| {
                            snippets.update(cx, |snippets, cx| snippets.add(window, cx));
                        })
                        .into_any_element()
                });
                (new, snippets.into_any_element())
            }
            Part::Passwords => (None, self.password_page(colors, cx).into_any_element()),
        };
        let has_top = parts.is_some() || end.is_some();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px(px(24.0))
            .pt(px(4.0))
            .pb(px(24.0))
            .when(has_top, |page| {
                page.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .pb(px(12.0))
                        .child(div().children(parts))
                        .children(end),
                )
            })
            .child(content)
    }
}
