//! What can be started from the main window: its name, its sign, its keys, and how.

use gpui::{AnyElement, Context, FontWeight, Role, div, prelude::*, px};

use super::{Area, MainWindow};
use crate::{
    core::{
        request::Request,
        settings::{Settings, Switch},
        shortcut::{Purpose, Then},
    },
    ui::{
        controls::{Colors, Look, SMALL, STATUS_ICON, pressable},
        icons,
    },
};

#[derive(Clone)]
pub struct Start {
    pub shape: &'static str,
    pub name: &'static str,
    /// What it does, in one sentence.
    pub note: &'static str,
    pub request: Request,
    /// Whose keys it has.
    pub purpose: Option<Purpose>,
}

const fn start(
    shape: &'static str,
    name: &'static str,
    note: &'static str,
    request: Request,
    purpose: Option<Purpose>,
) -> Start {
    Start {
        shape,
        name,
        note,
        request,
        purpose,
    }
}

impl Start {
    pub fn is_on(&self, settings: &Settings) -> bool {
        let is_kept = self.request != Request::Recent || settings.recent_captures;
        is_kept && self.request.tool().is_none_or(|tool| settings.is_on(tool))
    }

    /// Whether it looks at the screen, or at another window. Then this one would be in the way.
    pub fn needs_screen(request: &Request) -> bool {
        matches!(
            request,
            Request::Capture(_) | Request::Draw | Request::Snap(_)
        )
    }

    pub fn keys(&self, settings: &Settings) -> Option<String> {
        let keys = self.purpose.and_then(|one| settings.active_shortcut(one));
        keys.map(|keys| keys.symbols())
    }
}

/// What Home has on top.
pub fn of_home() -> [Start; 6] {
    [
        start(
            icons::CAPTURE,
            "Capture",
            "Drag over anything, then copy it, draw on it or save it",
            Request::Capture(Then::Choose),
            Some(Purpose::Choose),
        ),
        start(
            icons::RECORD,
            "Record",
            "Record a part of the screen as a video",
            Request::Capture(Then::Record),
            Some(Purpose::Record),
        ),
        start(
            icons::SCAN_TEXT,
            "Copy text",
            "Copy text or a QR code that you can only see",
            Request::Capture(Then::Text),
            Some(Purpose::Text),
        ),
        start(
            icons::PIPETTE,
            "Pick color",
            "Copy any color on the screen",
            Request::Capture(Then::Color),
            Some(Purpose::Color),
        ),
        start(
            icons::DRAW,
            "Draw",
            "Draw over everything, for example to explain something",
            Request::Draw,
            Some(Purpose::Draw),
        ),
        start(
            icons::RULER,
            "Measure",
            "Measure anything on the screen",
            Request::Capture(Then::Measure),
            Some(Purpose::Ruler),
        ),
    ]
}

impl MainWindow {
    /// A card that starts it.
    pub(super) fn start_card(
        &self,
        what: Start,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let keys = what.keys(&self.hub.read(cx).settings);
        let more = match &keys {
            Some(keys) => format!("{}. {keys}", what.note),
            None => what.note.into(),
        };
        let sign = icons::icon(what.shape, colors.focus).size(px(STATUS_ICON));
        let name = div()
            .truncate()
            .font_weight(FontWeight::SEMIBOLD)
            .child(what.name);
        let small = |text: String| {
            div()
                .text_size(px(SMALL))
                .text_color(colors.quiet)
                .child(text)
        };
        let request = what.request.clone();
        let card = pressable(what.name, what.name, Look::Card, colors)
            .role(Role::Button)
            .aria_description(more)
            .flex_1()
            .min_w_0()
            .h_auto()
            .p(px(12.0))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.hub.update(cx, |hub, _| hub.start(&request, window));
            }));
        // Two words have to fit next to five other cards.
        card.flex_col()
            .items_start()
            .px(px(8.0))
            .gap(px(8.0))
            .child(sign)
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .child(name)
                    // The same height with and without.
                    .child(small(keys.unwrap_or_else(|| " ".into()))),
            )
            .into_any_element()
    }
}

/// The tools of an area. It is there as long as one of them is on.
pub fn tools_of(area: Area) -> &'static [Switch] {
    match area {
        Area::Home | Area::Settings => &[],
        Area::Captures => &[Switch::Screenshots, Switch::Recording],
        Area::Colors => &[Switch::ColorPicker],
        Area::Clipboard => &[
            Switch::ClipboardHistory,
            Switch::TextSnippets,
            Switch::ChangeText,
            Switch::PasswordMaker,
        ],
        Area::Files => &[Switch::ConvertPictures, Switch::RenameFiles],
        Area::Windows => &[Switch::SnapWindows],
        Area::System => &[
            Switch::SystemMonitor,
            Switch::PortFinder,
            Switch::KeepAwake,
            Switch::Timer,
        ],
    }
}

/// What the switch of an area in Settings turns on and off. Some of it has no page, only a card on Home.
pub fn switches_of(area: Area) -> &'static [Switch] {
    match area {
        Area::Captures => &[
            Switch::Screenshots,
            Switch::Recording,
            Switch::CopyText,
            Switch::DrawOnScreen,
            Switch::ScreenRuler,
        ],
        area => tools_of(area),
    }
}
