//! The list of tools, each with a switch. Settings and the first window show the same one.

use gpui::{AnyElement, App, ClickEvent, Div, Window, div, prelude::*, px};

use super::{
    controls::{Colors, STATUS_ICON, keycaps, rows, switch_with, unavailable},
    icons,
};
use crate::core::settings::{Settings, Switch};

/// Next to each other in the first window, so that it fits on a laptop.
const COLUMNS: usize = 3;

/// What it does, in one sentence, and its sign.
fn describe(tool: Switch) -> (&'static str, &'static str) {
    match tool {
        Switch::Recording => ("Record the screen as a video", icons::RECORD),
        Switch::ColorPicker => ("Copy any color on the screen", icons::PIPETTE),
        Switch::QuickSearch => ("Start programs, or calculate", icons::ROCKET),
        Switch::TextSnippets => ("Copy texts that you need often", icons::SNIPPET),
        Switch::SnapWindows => ("Put windows side by side", icons::SNAP),
        Switch::DrawOnScreen => ("Draw over everything", icons::DRAW),
        Switch::SystemMonitor => ("See how busy the computer is", icons::ACTIVITY),
        Switch::ScreenRuler => ("Measure anything on the screen", icons::RULER),
        Switch::CopyText => ("Copy text from the screen", icons::SCAN_TEXT),
        Switch::ChangeText => ("Sort lines, format JSON and more", icons::LETTERS),
        Switch::ConvertPictures => ("Save as PNG, JPEG or WebP", icons::CONVERT),
        Switch::PortFinder => ("See which program uses a port", icons::PORT),
        Switch::ClipboardHistory => ("Find what you copied before", icons::CLIPBOARD),
        Switch::FileCheck => ("Check a download's SHA-256", icons::FILE_CHECK),
        Switch::RenameFiles => ("Give many files new names", icons::RENAME),
        Switch::PasswordMaker => ("Make one that nobody guesses", icons::KEY),
        Switch::Timer => ("Say when the time is up", icons::TIMER),
        Switch::KeepAwake => ("Keep the computer from sleeping", icons::COFFEE),
        _ => ("Capture a part of the screen", icons::CAPTURE),
    }
}

/// With `is_wide`, there are several next to each other. `problem` says why a tool can't work
/// here. `keys` are those of a tool, if it has some, and `set` gets the tool and whether it
/// should be on.
pub fn list<F: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
    settings: &Settings,
    problem: impl Fn(Switch) -> Option<&'static str>,
    is_wide: bool,
    colors: Colors,
    keys: impl Fn(Switch) -> Option<String>,
    set: impl Fn(Switch, bool) -> F,
) -> Div {
    let row = |tool: Switch| -> AnyElement {
        let problem = problem(tool);
        let on = settings.is_on(tool) && problem.is_none();
        let (note, shape) = describe(tool);
        let name = tool.tool_name();
        let color = if on { colors.focus } else { colors.quiet };
        let keys = keys(tool).filter(|_| on);
        let more = match &keys {
            Some(keys) => format!("{note}. {keys}"),
            None => note.into(),
        };
        let keys = keys.map(|keys| keycaps(("keys", tool as usize), keys, colors));
        div()
            .flex()
            .items_center()
            .gap(px(12.0))
            .child(icons::icon(shape, color).size(px(STATUS_ICON)))
            .child(match problem {
                // There is nothing to switch.
                Some(reason) => unavailable(name, reason, colors).into_any_element(),
                None => {
                    let keys = keys.map(IntoElement::into_any_element);
                    switch_with(name, name, Some(note), keys, on, colors)
                        .aria_description(more)
                        .flex_1()
                        .min_w_0()
                        .on_click(set(tool, !on))
                        .into_any_element()
                }
            })
            .into_any_element()
    };
    let all = Switch::TOOLS.map(row);
    if !is_wide {
        return div().children(rows(all.into(), colors));
    }
    let mut all = all.into_iter();
    let mut lines = Vec::new();
    while all.len() > 0 {
        let cells = [(); COLUMNS].map(|()| div().flex_1().min_w_0().children(all.next()));
        let line = div().flex().items_center().gap(px(24.0)).children(cells);
        lines.push(line.into_any_element());
    }
    div().children(rows(lines, colors))
}
