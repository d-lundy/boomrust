//! What can be started from the main window: its name, its sign, its keys, and how.

use gpui::{AnyElement, Context, Div, FontWeight, Role, Window, div, prelude::*, px};

use super::{Area, MainWindow};
use crate::{
    core::{
        request::Request,
        settings::{Settings, Switch},
        shortcut::{Purpose, Then},
        snap::Place,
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

/// What an area has that does not have its own page yet.
pub fn of_area(area: Area) -> Vec<Start> {
    let snap = |shape, name, place, purpose| {
        start(
            shape,
            name,
            "Move the window in front",
            Request::Snap(place),
            Some(purpose),
        )
    };
    match area {
        Area::Home => Vec::new(),
        Area::Captures => vec![
            start(
                icons::IMAGES,
                "Recent captures",
                "Find what you captured since boomrust started",
                Request::Recent,
                None,
            ),
            start(
                icons::SCISSORS,
                "Cut last recording",
                "Cut the beginning and the end off, or make a GIF",
                Request::Trim(None),
                None,
            ),
            start(
                icons::FOLDER,
                "Open picture…",
                "Draw on a picture that you have already",
                Request::Open,
                None,
            ),
        ],
        Area::Colors => vec![start(
            icons::PIPETTE,
            "Pick color",
            "Copy any color on the screen",
            Request::Capture(Then::Color),
            Some(Purpose::Color),
        )],
        Area::Clipboard => vec![
            start(
                icons::CLIPBOARD,
                "History",
                "Find what you copied before, and copy it again",
                Request::History,
                Some(Purpose::History),
            ),
            start(
                icons::SNIPPET,
                "Snippets",
                "Keep texts that you need often",
                Request::Snippets,
                Some(Purpose::Snippets),
            ),
            start(
                icons::LETTERS,
                "Change copied text",
                "Sort lines, format JSON, compare, and more",
                Request::Change,
                Some(Purpose::Change),
            ),
            start(
                icons::KEY,
                "Make a password",
                "One that nobody guesses. boomrust never saves it.",
                Request::Password,
                None,
            ),
        ],
        Area::Files => vec![
            start(
                icons::CONVERT,
                "Convert pictures",
                "Save them as PNG, JPEG or WebP, or smaller",
                Request::Convert,
                Some(Purpose::Convert),
            ),
            start(
                icons::RENAME,
                "Rename files",
                "Give many files new names at once",
                Request::Rename,
                None,
            ),
            start(
                icons::FILE_CHECK,
                "Check a file",
                "See if a download is the right file",
                Request::Check,
                None,
            ),
        ],
        Area::Windows => vec![
            snap(icons::SNAP, "Left half", Place::Left, Purpose::SnapLeft),
            snap(icons::SNAP, "Right half", Place::Right, Purpose::SnapRight),
            snap(icons::SNAP, "Top half", Place::Top, Purpose::SnapTop),
            snap(
                icons::SNAP,
                "Bottom half",
                Place::Bottom,
                Purpose::SnapBottom,
            ),
            snap(icons::SNAP, "Whole screen", Place::Full, Purpose::SnapFull),
            snap(icons::SNAP, "Middle", Place::Center, Purpose::SnapCenter),
            snap(icons::UNDO, "Put it back", Place::Back, Purpose::SnapBack),
        ],
        Area::System => vec![
            start(
                icons::ACTIVITY,
                "Load and programs",
                "See what the computer is busy with",
                Request::Monitor,
                Some(Purpose::Monitor),
            ),
            start(
                icons::PORT,
                "Open ports",
                "See which program uses a port",
                Request::Ports,
                Some(Purpose::Ports),
            ),
        ],
    }
}

/// How many cards are next to each other when they also have a sentence.
const COLUMNS: usize = 2;

impl MainWindow {
    /// A card that starts it. With `is_wide` it also says what it does.
    pub(super) fn start_card(
        &self,
        what: Start,
        is_wide: bool,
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
        if is_wide {
            return card
                .justify_start()
                .gap(px(12.0))
                .child(sign)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(name)
                        .child(small(what.note.into())),
                )
                .children(keys.map(|keys| small(keys).flex_none()))
                .into_any_element();
        }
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

    /// The page of an area that only starts things.
    pub(super) fn starts(
        &self,
        area: Area,
        colors: Colors,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Div> {
        let settings = self.hub.read(cx).settings.clone();
        let all = of_area(area).into_iter();
        let all: Vec<_> = all.filter(|one| one.is_on(&settings)).collect();
        let mut rows = Vec::new();
        for some in all.chunks(COLUMNS) {
            let cards = some
                .iter()
                .map(|one| self.start_card(one.clone(), true, colors, cx))
                .collect::<Vec<_>>();
            let missing = COLUMNS - cards.len();
            let row = div().flex().gap(px(12.0)).pb(px(12.0)).children(cards);
            rows.push(row.children((0..missing).map(|_| div().flex_1())));
        }
        rows
    }
}

/// The tools of an area. It is there as long as one of them is on.
pub fn tools_of(area: Area) -> &'static [Switch] {
    match area {
        Area::Home => &[],
        Area::Captures => &[Switch::Screenshots, Switch::Recording],
        Area::Colors => &[Switch::ColorPicker],
        Area::Clipboard => &[
            Switch::ClipboardHistory,
            Switch::TextSnippets,
            Switch::ChangeText,
            Switch::PasswordMaker,
        ],
        Area::Files => &[
            Switch::ConvertPictures,
            Switch::RenameFiles,
            Switch::FileCheck,
        ],
        Area::Windows => &[Switch::SnapWindows],
        Area::System => &[
            Switch::SystemMonitor,
            Switch::PortFinder,
            Switch::KeepAwake,
            Switch::Timer,
        ],
    }
}
