//! Home: what one can start, and what happened last.

use gpui::{Context, Div, Role, Window, div, prelude::*, px};

use super::{MainWindow, starts::of_home};
use crate::{
    core::settings::Switch,
    ui::controls::{Colors, button, words},
};

impl MainWindow {
    pub(super) fn home(&self, colors: Colors, _: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let settings = self.hub.read(cx).settings.clone();
        let cards = of_home().into_iter().filter(|one| one.is_on(&settings));
        let cards: Vec<_> = cards
            .map(|one| self.start_card(one, false, colors, cx))
            .collect();
        let mut sections = vec![div().flex().gap(px(8.0)).pb(px(16.0)).children(cards)];
        let is_off = |tool: &&Switch| !settings.is_on(**tool);
        if Switch::TOOLS.iter().any(|tool| is_off(&tool)) {
            let more = button("more", "Choose What boomrust Does…", colors)
                .role(Role::Button)
                .on_click(cx.listener(|this, _, _, cx| {
                    let hub = this.hub.read(cx);
                    hub.outside.send(crate::core::message::FromWindow::Tools);
                }));
            sections.push(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(
                        words("hint", "boomrust can do more than what is here now.")
                            .text_color(colors.quiet),
                    )
                    .child(more),
            );
        }
        sections
    }
}
