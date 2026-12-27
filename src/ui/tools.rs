//! The list of tools, each with a switch. Settings and the first window show the same one.

use gpui::{AnyElement, App, ClickEvent, Div, Window, div, prelude::*, px};

use super::{
    controls::{Colors, STATUS_ICON, keycaps, rows, switch_with, unavailable},
    icons,
};
use crate::core::settings::{Settings, Switch};

/// What it does, in one sentence, and its sign.
fn describe(tool: Switch) -> (&'static str, &'static str) {
    match tool {
        Switch::Recording => ("Record a part of the screen as a video", icons::RECORD),
        Switch::ColorPicker => (
            "Click anywhere on the screen to copy its color",
            icons::PIPETTE,
        ),
        Switch::CopyText => ("Copy text or a QR code from the screen", icons::SCAN_TEXT),
        Switch::ClipboardHistory => (
            "Find what you copied before, and copy it again",
            icons::CLIPBOARD,
        ),
        Switch::KeepAwake => ("Stop the computer from going to sleep", icons::COFFEE),
        _ => (
            "Capture a part of the screen and draw on it",
            icons::CAPTURE,
        ),
    }
}

/// `no_history` says why the clipboard history can't work here. `keys` are those of a tool, if it has
/// some, and `set` gets the tool and whether it should be on.
pub fn list<F: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(
    settings: &Settings,
    no_history: Option<&'static str>,
    colors: Colors,
    keys: impl Fn(Switch) -> Option<String>,
    set: impl Fn(Switch, bool) -> F,
) -> Div {
    let row = |tool: Switch| -> AnyElement {
        let problem = no_history.filter(|_| tool == Switch::ClipboardHistory);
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
    div().children(rows(Switch::TOOLS.map(row).into(), colors))
}
