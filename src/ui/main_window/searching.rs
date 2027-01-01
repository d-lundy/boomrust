//! The search over the page.

use gpui::{
    AnyElement, Context, Entity, FocusHandle, Subscription, Window, deferred, div, prelude::*,
};

use super::{Area, MainWindow};
use crate::{
    core::request::Request,
    ui::quick::{Left, QuickSearch},
};

pub struct Searching {
    view: Entity<QuickSearch>,
    /// What had the keyboard before.
    before: Option<FocusHandle>,
    _leaves: Subscription,
}

impl Searching {
    pub fn shown(&self) -> AnyElement {
        let over = div().absolute().inset_0().child(self.view.clone());
        // Below the buttons of the window, which still work.
        deferred(over).with_priority(2).into_any_element()
    }
}

impl MainWindow {
    /// Opens it. The same keys again close it.
    pub(super) fn show_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.close_search(window, cx) {
            return;
        }
        let hub = self.hub.read(cx);
        let (outside, running) = (hub.outside.clone(), hub.running);
        let before = window.focused(cx);
        let view = cx.new(|cx| QuickSearch::over(outside, running, window, cx));
        let leaves = cx.subscribe_in(&view, window, |this, _, left: &Left, window, cx| {
            this.close_search(window, cx);
            if let Left::Asked(request) = left {
                this.do_found(request, window, cx);
            }
        });
        self.search = Some(Searching {
            view,
            before,
            _leaves: leaves,
        });
        cx.notify();
    }

    /// Whether it was open.
    pub(super) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(search) = self.search.take() else {
            return false;
        };
        match search.before {
            Some(before) => window.focus(&before, cx),
            None => self.page.take_focus(window, cx),
        }
        cx.notify();
        true
    }

    fn do_found(&mut self, request: &Request, window: &mut Window, cx: &mut Context<Self>) {
        // Home shows both, so one sees that it has worked.
        if matches!(request, Request::Timer(_) | Request::Awake(_))
            && self.hub.read(cx).area != Area::System
        {
            self.go_to(Area::Home, cx);
        }
        self.open(request, window, cx);
    }

    pub(super) fn tell_search(&self, cx: &mut Context<Self>) {
        let running = self.hub.read(cx).running;
        if let Some(search) = &self.search {
            search
                .view
                .update(cx, |view, cx| view.set_running(running, cx));
        }
    }
}
