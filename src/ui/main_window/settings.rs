//! The place of Settings in this window. What is on them is in `ui::settings`.

use gpui::{Context, Entity, Window, prelude::*};

use super::{Area, MainWindow};
use crate::{
    core::message::ToWindow,
    ui::settings::{Changed, SettingsPage, Tab},
};

impl MainWindow {
    /// Makes the page when it is needed first.
    pub(super) fn settings(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SettingsPage> {
        if let Some(page) = &self.settings {
            return page.clone();
        }
        let hub = self.hub.read(cx);
        let (outside, update, kept) = (hub.outside.clone(), hub.update.clone(), hub.kept.clone());
        let page = cx.new(|cx| {
            let mut page = SettingsPage::new(outside, window, cx);
            page.hear(ToWindow::Update(update), cx);
            for keys in kept {
                page.hear(keys, cx);
            }
            page
        });
        cx.observe(&page, |_, _, cx| cx.notify()).detach();
        cx.subscribe(&page, |this, _, _: &Changed, cx| {
            this.hub.update(cx, |hub, cx| {
                hub.read_settings();
                hub.read_files(cx);
                cx.notify();
            });
        })
        .detach();
        self.settings = Some(page.clone());
        page
    }

    /// Without a `tab`, the one that was open last.
    pub(super) fn show_settings(
        &mut self,
        tab: Option<Tab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.go_to(Area::Settings, cx);
        let page = self.settings(window, cx);
        if let Some(tab) = tab {
            page.update(cx, |page, cx| page.open(tab, cx));
        }
        self.tell_settings(cx);
    }

    /// Where the keys of an area are chosen.
    pub(super) fn show_keys_of(&mut self, area: Area, window: &mut Window, cx: &mut Context<Self>) {
        self.show_settings(Some(Tab::Shortcuts), window, cx);
        let page = self.settings(window, cx);
        page.update(cx, |page, cx| page.show_keys_of(area, cx));
    }

    /// New keys are not waited for any more when one goes elsewhere.
    pub(super) fn leave_settings(&self, cx: &mut Context<Self>) {
        if let Some(page) = &self.settings {
            page.update(cx, SettingsPage::leave);
        }
    }

    pub(super) fn settings_need_help(&self, cx: &Context<Self>) -> bool {
        let page = self.settings.as_ref();
        page.is_some_and(|page| page.read(cx).needs_help(cx))
    }

    /// Passes on what the menu bar process and the other pages have said.
    pub(super) fn tell_settings(&self, cx: &mut Context<Self>) {
        let Some(page) = &self.settings else {
            return;
        };
        let news = self
            .hub
            .update(cx, |hub, _| std::mem::take(&mut hub.about_shortcuts));
        let hub = self.hub.read(cx);
        let (settings, update) = (hub.settings.clone(), hub.update.clone());
        page.update(cx, |page, cx| {
            if !page.shows(&settings) {
                page.hear(ToWindow::SettingsChanged, cx);
            }
            if !page.knows(&update) {
                page.hear(ToWindow::Update(update), cx);
            }
            for one in news {
                page.hear(one, cx);
            }
        });
    }
}
