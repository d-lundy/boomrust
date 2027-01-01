//! A small window: a title, sections that scroll, and maybe a list of pages on the side and a row that
//! stays at the bottom.

use gpui::{
    AnyElement, App, Context, Div, FocusHandle, FontWeight, Pixels, Role, ScrollHandle, Stateful,
    Window, div, point, prelude::*, px,
};

use super::{
    controls::{
        BAR, Colors, TITLE, keep_focus, root, title_bar, window_buttons, window_buttons_width,
        words,
    },
    frame,
    keys::CloseWindow,
};

/// Space on the left and right.
const EDGE: f32 = 24.0;
/// Space above the first section.
const TOP: f32 = 4.0;
/// Space above the row at the bottom.
const BOTTOM: f32 = 16.0;

/// What is in the title bar: the name, and maybe something at its end.
pub struct Title(pub &'static str, pub Option<AnyElement>);

impl From<&'static str> for Title {
    fn from(name: &'static str) -> Self {
        Self(name, None)
    }
}

/// Sections that scroll, also to the one that Tab reaches.
#[derive(Default)]
pub struct Sections {
    scroll: ScrollHandle,
    /// One for each section, to find the one that has the focus.
    each: Vec<FocusHandle>,
    last_focus: Option<FocusHandle>,
}

impl Sections {
    /// All of them, without any space around them.
    pub fn show<V>(
        &mut self,
        sections: Vec<Div>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Stateful<Div> {
        self.follow_focus(window, cx);
        self.each
            .resize_with(sections.len().max(self.each.len()), || cx.focus_handle());
        let sections = sections
            .into_iter()
            .zip(&self.each)
            .map(|(section, handle)| section.flex_none().track_focus(handle));
        div()
            .id("page")
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(sections)
    }

    /// Another page starts at its top.
    pub fn to_top(&self) {
        self.scroll.set_offset(point(px(0.0), px(0.0)));
    }

    /// Tab can reach a control outside the visible part, so scroll there.
    fn follow_focus<V>(&mut self, window: &Window, cx: &Context<V>) {
        let focus = window.focused(cx);
        if focus == self.last_focus {
            return;
        }
        self.last_focus = focus;
        let section = self
            .each
            .iter()
            .position(|section| section.contains_focused(window, cx));
        if let Some(section) = section
            && window.last_input_was_keyboard()
        {
            self.scroll.scroll_to_item(section);
        }
    }

    #[cfg(test)]
    pub fn scrolled(&self) -> gpui::Pixels {
        -self.scroll.offset().y
    }
}

pub struct Page {
    focus: FocusHandle,
    sections: Sections,
    /// Space below the last section.
    below: f32,
}

impl Page {
    pub fn new<V: 'static>(window: &mut Window, cx: &mut Context<V>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        keep_focus(&focus, window, cx);
        Self {
            focus,
            sections: Sections::default(),
            below: EDGE,
        }
    }

    /// `title` is its name and maybe something at the end of the title bar.
    #[expect(clippy::too_many_arguments)]
    pub fn show<V>(
        &mut self,
        title: impl Into<Title>,
        colors: Colors,
        side: Option<Div>,
        sections: Vec<Div>,
        bottom: Option<Div>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Div {
        // The row at the bottom has its own space above it.
        self.below = if bottom.is_some() { 0.0 } else { EDGE };
        let is_cut = self.sections.scroll.max_offset().y > px(1.0);
        let line = if is_cut {
            colors.line
        } else {
            gpui::transparent_black()
        };
        let content = self
            .sections
            .show(sections, window, cx)
            .px(px(EDGE))
            .pt(px(TOP))
            .pb(px(self.below));
        let bottom = bottom.map(|bottom| {
            bottom
                .flex_none()
                .px(px(EDGE))
                .pt(px(BOTTOM))
                .pb(px(EDGE))
                .border_t_1()
                .border_color(line)
        });
        self.fill(title, colors, side, content, bottom, window, cx)
    }

    /// The same for content that takes all the room there is, and scrolls itself.
    #[expect(clippy::too_many_arguments)]
    pub fn fill<V>(
        &mut self,
        title: impl Into<Title>,
        colors: Colors,
        side: Option<Div>,
        content: impl IntoElement,
        bottom: Option<Div>,
        window: &mut Window,
        cx: &mut Context<V>,
    ) -> Div {
        #[cfg(windows)]
        crate::platform::graphics::tidy_soon();
        let Title(title, end) = title.into();
        let right = match end {
            Some(_) => BOTTOM + window_buttons_width(window, cx),
            None => EDGE,
        };
        let has_side = side.is_some();
        let page = root(colors)
            .track_focus(&self.focus)
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .flex()
            .children(side)
            .child(
                frame::round(div(), window, !has_side, true)
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(
                        title_bar()
                            .h(px(BAR))
                            .pl(px(EDGE))
                            .pr(px(right))
                            .justify_between()
                            .when(!title.is_empty(), |bar| {
                                bar.child(
                                    words("title", title)
                                        .role(Role::Heading)
                                        .aria_level(1)
                                        .text_size(px(TITLE))
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                            })
                            .children(end),
                    )
                    .child(content)
                    .children(bottom),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window)
    }

    /// How high the window has to be to show everything and no more. Known once it was drawn.
    pub fn whole_height(&self, window: &Window) -> Option<Pixels> {
        let first = self.sections.scroll.bounds_for_item(0)?;
        let last = (0..)
            .map_while(|index| self.sections.scroll.bounds_for_item(index))
            .last()?;
        let content = px(TOP) + (last.bottom() - first.top()) + px(self.below);
        let around = window.viewport_size().height - self.sections.scroll.bounds().size.height;
        Some((around + content).ceil())
    }

    /// For when what had it is gone.
    pub fn take_focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    /// Another page starts at its top.
    pub fn to_top(&self) {
        self.sections.to_top();
    }
}
