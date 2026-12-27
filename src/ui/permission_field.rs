//! Shows whether boomrust may see the screen, and offers the next step.

use std::time::Duration;

use gpui::{Context, Role, Task, Window, div, prelude::*, px};

use super::{
    controls::{Colors, main_button, words},
    icons,
    outside::Shared,
};
use crate::{core::message::FromWindow, platform::permission::Permission};

const ASK: &str = if cfg!(target_os = "linux") {
    "Ask now"
} else {
    "Open System Settings"
};

pub struct PermissionField {
    outside: Shared,
    /// `None` until the first check is done.
    state: Option<Permission>,
    /// Looks for the answer of the user for a while.
    waiting: Option<Task<()>>,
}

impl PermissionField {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The user comes back to this window after changing the permission.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.check(cx);
            }
        })
        .detach();
        let this = Self {
            outside,
            state: None,
            waiting: None,
        };
        this.check(cx);
        this
    }

    /// The desktop asks above this window, which does not always become active again after that.
    fn wait_for_answer(&mut self, cx: &mut Context<Self>) {
        self.waiting = Some(cx.spawn(async move |this, cx| {
            for _ in 0..300 {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let is_missing = this.update(cx, |this, cx| {
                    this.check(cx);
                    this.state != Some(Permission::Granted)
                });
                if !is_missing.unwrap_or(false) {
                    return;
                }
            }
        }));
    }

    fn check(&self, cx: &mut Context<Self>) {
        let check = self.outside.permission();
        let state = cx.background_executor().spawn(async move { check() });
        cx.spawn(async move |this, cx| {
            let state = state.await;
            let _ = this.update(cx, |this, cx| {
                this.state = Some(state);
                cx.notify();
            });
        })
        .detach();
    }
}

impl PermissionField {
    pub fn is_known(&self) -> bool {
        self.state.is_some()
    }

    pub fn needs_help(&self) -> bool {
        matches!(
            self.state,
            Some(Permission::Missing | Permission::NeedsRestart)
        )
    }
}

impl Render for PermissionField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        let text = match self.state {
            None => "Checking…",
            Some(Permission::Granted) => "boomrust can see your screen.",
            Some(Permission::NeedsRestart) => {
                "The permission is there. boomrust has to restart to use it."
            }
            Some(Permission::Missing) if cfg!(target_os = "linux") => {
                "Your desktop asks once whether boomrust may take screenshots. Choose to allow it."
            }
            Some(Permission::Missing) => {
                "In System Settings, turn on boomrust under Screen & System Audio Recording, \
                 then come back here."
            }
        };
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(8.0))
            .child(
                // As wide as the page, or long text would not know where to wrap.
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when(self.state == Some(Permission::Granted), |line| {
                        line.child(icons::icon(icons::DONE, colors.good))
                    })
                    .child(
                        words("permission", text)
                            .role(Role::Status)
                            .flex_1()
                            .min_w_0(),
                    ),
            )
            .when(self.state == Some(Permission::Missing), |field| {
                field.child(
                    main_button("open-permission", ASK, colors).on_click(cx.listener(
                        |this, _, _, cx| {
                            this.outside.request_permission();
                            if cfg!(target_os = "linux") {
                                this.wait_for_answer(cx);
                            }
                        },
                    )),
                )
            })
            .when(self.state == Some(Permission::NeedsRestart), |field| {
                field.child(
                    main_button("restart", "Restart boomrust", colors).on_click(
                        cx.listener(|this, _, _, _| this.outside.send(FromWindow::Restart)),
                    ),
                )
            })
    }
}
