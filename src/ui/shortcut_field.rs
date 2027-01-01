//! Shows the global shortcuts and lets the user change them by pressing new keys.
//!
//! The menu bar process owns the shortcut. After a change it reports when the new keys
//! arrive, because another app may catch them without the system saying so.

use gpui::{
    AnyElement, Context, Div, FontWeight, KeystrokeEvent, Role, Subscription, Window, div,
    prelude::*, px,
};

use super::{
    controls::{
        self, CONTROL, Colors, INNER_CORNER, Look, Urgency, button, callout, heading, icon_button,
        keycaps, main_button, message, pressable, words,
    },
    icons,
    main_window::{Area, switches_of},
    outside::Shared,
};
use crate::{
    core::{
        message::{FromWindow, ToWindow},
        settings::{Change, Settings, Switch},
        shortcut::{Keeper, Purpose, Shortcut},
        words,
    },
    platform,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Resting,
    /// Waiting for new keys.
    Listening,
    /// The menu bar is asking the system for these keys.
    Asking(Shortcut),
    /// The user should press them once.
    Trying(Shortcut),
    Works,
}

pub struct ShortcutField {
    outside: Shared,
    /// The ones to show here.
    purposes: Vec<Purpose>,
    shortcuts: [Option<Shortcut>; Purpose::COUNT],
    /// The one that the step is about.
    changing: Purpose,
    step: Step,
    error: Option<String>,
    /// Shown keys that the system keeps for itself.
    taken: Option<Shortcut>,
    keeper: Keeper,
    /// What the desktop calls the keys, once it has said so.
    kept: Option<[Option<String>; Purpose::COUNT]>,
    /// Sees keys before any command does.
    listener: Option<Subscription>,
}

impl ShortcutField {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // The user comes back to this window after changing the system's settings.
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.check(cx);
            }
        })
        .detach();
        let settings = outside.settings_file().load().settings;
        let mut this = Self {
            taken: None,
            keeper: outside.keeper(),
            kept: None,
            purposes: Vec::new(),
            shortcuts: Purpose::ALL.map(|purpose| settings.shortcut_for(purpose)),
            changing: Purpose::Choose,
            outside,
            step: Step::Resting,
            error: None,
            listener: None,
        };
        this.follow(&settings, cx);
        this
    }

    /// Shows the shortcuts of the tools that are on.
    pub fn follow(&mut self, settings: &Settings, cx: &mut Context<Self>) {
        let is_shown = |purpose: &Purpose| settings.is_on(purpose.tool());
        let purposes: Vec<_> = Purpose::ALL.into_iter().filter(is_shown).collect();
        if self.purposes != purposes {
            self.purposes = purposes;
            // If it still counts, the menu bar process says so again.
            self.error = None;
            if self.is_active() && !self.purposes.contains(&self.changing) {
                self.stop(cx);
            }
        }
        self.check(cx);
    }

    /// The keys the user sees.
    fn shown(&self, purpose: Purpose) -> Option<Shortcut> {
        match self.step {
            Step::Asking(shortcut) | Step::Trying(shortcut) if purpose == self.changing => {
                Some(shortcut)
            }
            _ => self.shortcuts[purpose as usize],
        }
    }

    fn check(&mut self, cx: &mut Context<Self>) {
        if self.keeper != Keeper::Boomrust {
            return cx.notify();
        }
        self.taken = self
            .purposes
            .iter()
            .filter_map(|purpose| self.shown(*purpose))
            .find(|shortcut| self.outside.is_used_by_system(*shortcut));
        cx.notify();
    }

    /// Turns off one that is not needed.
    fn remove(&mut self, purpose: Purpose, cx: &mut Context<Self>) {
        if self.is_active() {
            self.stop(cx);
        }
        self.step = Step::Resting;
        self.changing = purpose;
        self.error = None;
        match self
            .outside
            .settings_file()
            .save(&Change::Shortcut(purpose, None))
        {
            Ok(()) => {
                self.shortcuts[purpose as usize] = None;
                self.outside.send(FromWindow::DropShortcut(purpose));
            }
            Err(reason) => self.error = Some(format!("This could not be saved: {reason}")),
        }
        self.check(cx);
    }

    pub fn keeper(&self) -> Keeper {
        self.keeper
    }

    /// Whether the main shortcut can't work until the user does something.
    pub fn needs_help(&self) -> bool {
        self.taken.is_some() || self.error.is_some()
    }

    fn is_active(&self) -> bool {
        !matches!(self.step, Step::Resting | Step::Works)
    }

    #[cfg(test)]
    pub fn step(&self) -> &Step {
        &self.step
    }

    #[cfg(test)]
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn listen(&mut self, purpose: Purpose, cx: &mut Context<Self>) {
        if self.is_active() {
            self.stop(cx);
        }
        self.error = None;
        self.changing = purpose;
        self.outside.send(FromWindow::PauseShortcut);
        self.step = Step::Listening;
        let this = cx.weak_entity();
        self.listener = Some(cx.intercept_keystrokes(move |event, _, cx| {
            cx.stop_propagation();
            let _ = this.update(cx, |field, cx| field.pressed(event, cx));
        }));
        cx.notify();
    }

    fn pressed(&mut self, event: &KeystrokeEvent, cx: &mut Context<Self>) {
        if self.step != Step::Listening {
            return;
        }
        let held = event.keystroke.modifiers;
        if event.keystroke.key == "escape" && !held.modified() {
            return self.stop(cx);
        }
        let key = self.outside.pressed_key().unwrap_or(&event.keystroke.key);
        match Shortcut::new(held.platform, held.control, held.alt, held.shift, key) {
            Ok(shortcut) => {
                // The other one may belong to a tool that is off, so nobody else would notice.
                let other = Purpose::ALL.into_iter().find(|other| {
                    *other != self.changing && self.shortcuts[*other as usize] == Some(shortcut)
                });
                if let Some(other) = other {
                    self.error = Some(format!("{} Press other keys.", other.uses_it()));
                    return cx.notify();
                }
                self.ask(self.changing, shortcut, cx);
            }
            Err(reason) => {
                self.error = Some(reason);
                cx.notify();
            }
        }
    }

    fn ask(&mut self, purpose: Purpose, shortcut: Shortcut, cx: &mut Context<Self>) {
        self.listener = None;
        self.error = None;
        self.changing = purpose;
        self.step = Step::Asking(shortcut);
        self.outside
            .send(FromWindow::TryShortcut(purpose, shortcut));
        self.check(cx);
    }

    /// The user does something else now, so new keys are not waited for any more.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        if self.is_active() {
            self.stop(cx);
        }
    }

    /// Goes back to the shortcut from before.
    fn stop(&mut self, cx: &mut Context<Self>) {
        self.listener = None;
        self.error = None;
        self.step = Step::Resting;
        self.outside.send(FromWindow::ResumeShortcut);
        self.check(cx);
    }

    /// News from the menu bar.
    pub fn hear(&mut self, message: ToWindow, cx: &mut Context<Self>) {
        match (message, &self.step) {
            (ToWindow::ShortcutIs(purpose, keys), _) => {
                self.kept.get_or_insert_default()[purpose as usize] = keys;
            }
            (ToWindow::ShortcutReady, Step::Asking(shortcut)) => {
                self.step = Step::Trying(*shortcut);
            }
            (ToWindow::ShortcutRefused(reason), Step::Asking(shortcut)) => {
                let old = self.shortcuts[self.changing as usize].map(Shortcut::symbols);
                let old = old.map_or("nothing changed".into(), |old| format!("{old} still works"));
                self.error = Some(format!(
                    "{} can't be used, so {old}. {reason}",
                    shortcut.symbols()
                ));
                self.step = Step::Resting;
            }
            // boomrust has just started and could not use it.
            (ToWindow::ShortcutFailed(purpose, reason), Step::Resting) => {
                self.changing = purpose;
                let shortcut = self.shortcuts[purpose as usize].unwrap_or_default();
                let action = match purpose {
                    Purpose::Record => "record",
                    Purpose::Color => "color",
                    Purpose::Text => "text",
                    Purpose::History => "history",
                    Purpose::Change => "change",
                    Purpose::Ports => "ports",
                    Purpose::Convert => "convert",
                    Purpose::Ruler => "measure",
                    Purpose::Search => "search",
                    Purpose::Snippets => "snippets",
                    Purpose::Monitor => "monitor",
                    Purpose::Draw => "draw",
                    _ => "capture",
                };
                let other = if let Some(place) = purpose.place() {
                    let action = format!("snap {}", place.key());
                    format!("use the command {}", self.outside.own_command(&action))
                } else if self.outside.has_tray() {
                    let verb = match purpose {
                        Purpose::Color => "pick a color",
                        Purpose::Text => "copy text",
                        Purpose::History => "open the clipboard history",
                        Purpose::Change => "change text",
                        Purpose::Ports => "see the open ports",
                        Purpose::Convert => "convert pictures",
                        Purpose::Ruler => "measure the screen",
                        Purpose::Search => "open the quick search",
                        Purpose::Snippets => "show your text snippets",
                        Purpose::Monitor => "show the system monitor",
                        Purpose::Draw => "draw on the screen",
                        _ => action,
                    };
                    format!("{verb} from the {} icon", words::TRAY)
                } else {
                    format!("use the command {}", self.outside.own_command(action))
                };
                self.error = Some(format!(
                    "{} does not work now. {reason} Choose other keys, or {other}.",
                    shortcut.symbols()
                ));
            }
            (ToWindow::ShortcutArrived, Step::Trying(shortcut)) => {
                let shortcut = *shortcut;
                self.outside.send(FromWindow::KeepShortcut);
                self.step = Step::Works;
                self.shortcuts[self.changing as usize] = Some(shortcut);
                let change = Change::Shortcut(self.changing, Some(shortcut));
                if let Err(reason) = self.outside.settings_file().save(&change) {
                    self.error = Some(format!(
                        "The shortcut works now, but could not be saved: {reason}"
                    ));
                }
            }
            _ => {}
        }
        self.check(cx);
    }
}

const SYSTEM_KEYS_HELP: &str = if cfg!(windows) {
    "Until you turn that off, boomrust may not get it. For the Print Screen key alone, turn off \
     “Use the Print screen key to open screen capture” in Keyboard Settings. Windows keeps its \
     other shortcuts, so choose other keys here."
} else {
    "Until you turn that off, boomrust can't use it. In Keyboard Settings, click Keyboard \
     Shortcuts, then Screenshots, and turn it off. Or choose other keys here."
};

/// What a shortcut does, and what to call it in a button's name.
fn describe(purpose: Purpose) -> (&'static str, &'static str) {
    let name = match purpose {
        Purpose::Choose => "the shortcut",
        Purpose::Copy => "the copy shortcut",
        Purpose::Save => "the save shortcut",
        Purpose::Record => "the record shortcut",
        Purpose::Color => "the color shortcut",
        Purpose::Text => "the text shortcut",
        Purpose::History => "the history shortcut",
        Purpose::Change => "the change shortcut",
        Purpose::Ports => "the ports shortcut",
        Purpose::Convert => "the convert shortcut",
        Purpose::Ruler => "the ruler shortcut",
        Purpose::Search => "the search shortcut",
        Purpose::Snippets => "the snippets shortcut",
        Purpose::Monitor => "the monitor shortcut",
        Purpose::Draw => "the draw shortcut",
        _ => purpose.name(),
    };
    (purpose.name(), name)
}

impl ShortcutField {
    /// A click on the keys changes them. What happens then is said right below.
    fn row(&self, purpose: Purpose, colors: Colors, cx: &mut Context<Self>) -> Div {
        let (label, name) = describe(purpose);
        let is_here = self.changing == purpose;
        let is_active = self.is_active() && is_here;
        let is_listening = is_active && self.step == Step::Listening;
        let shown = self.shown(purpose);
        let button = |id: &'static str, text: &'static str, verb: &str| {
            button((id, purpose as usize), text, colors).aria_label(format!("{verb} {name}"))
        };
        let listen = cx.listener(move |this: &mut Self, _, _, cx| this.listen(purpose, cx));
        let keys = match shown {
            _ if is_listening => words(label, "Press new keys")
                .h(px(24.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .rounded(px(INNER_CORNER))
                .border_1()
                .border_color(colors.focus)
                .into_any_element(),
            Some(shortcut) => {
                let id = ("change", purpose as usize);
                let keys = shortcut.symbols();
                pressable(id, format!("Change {name}"), Look::Bare, colors)
                    .role(Role::Button)
                    .aria_description(format!("{label}: {keys}"))
                    .px(px(4.0))
                    .child(keycaps(label, keys, colors))
                    .on_click(listen)
                    .into_any_element()
            }
            // As many as there are, they would be all that one sees.
            None => pressable(
                ("change", purpose as usize),
                format!("Change {name}"),
                Look::Bare,
                colors,
            )
            .role(Role::Button)
            .aria_description(label)
            .px(px(8.0))
            .text_color(colors.quiet)
            .child("Choose keys")
            .on_click(listen)
            .into_any_element(),
        };
        let end = if is_active {
            let stop = button("stop", "Cancel", "Do not change");
            Some(stop.on_click(cx.listener(|this, _, _, cx| this.stop(cx))))
        } else {
            shown.map(|shortcut| match purpose {
                // One has to stay.
                Purpose::Choose => button("test", "Test", "Test")
                    .on_click(cx.listener(move |this, _, _, cx| this.ask(purpose, shortcut, cx))),
                _ => icon_button(
                    ("remove", purpose as usize),
                    icons::CLOSE,
                    "Remove these keys",
                    Look::Bare,
                    colors,
                )
                .aria_label(format!("Remove {name}"))
                .on_click(cx.listener(move |this, _, _, cx| this.remove(purpose, cx))),
            })
        };
        let line = div()
            .flex()
            .items_center()
            .min_h(px(CONTROL))
            .gap(px(8.0))
            .child(div().flex_1().child(label))
            .child(keys)
            .children(end);
        let advice = self.advice().filter(|_| is_here);
        let error = self.error.clone().filter(|_| is_here);
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(line)
            .children(advice.map(|advice| {
                message("shortcut-advice", advice, Urgency::WhenQuiet).text_color(colors.quiet)
            }))
            .children(error.map(|error| {
                message("shortcut-error", error, Urgency::AtOnce).text_color(colors.error)
            }))
    }

    /// What to do next, about the one that is being changed.
    fn advice(&self) -> Option<String> {
        match &self.step {
            Step::Resting => None,
            Step::Listening => Some(if cfg!(target_os = "macos") {
                "Hold ⌘, ⌃ or ⌥ and press a key. Esc changes nothing.".into()
            } else {
                "Hold Ctrl or Alt and press a key. Esc changes nothing.".into()
            }),
            // The system uses them, which is said above.
            _ if self.taken.is_some() => None,
            Step::Asking(_) => Some(format!("Asking {}…", words::SYSTEM)),
            Step::Trying(shortcut) => Some(format!(
                "Now press {} once, to check that it arrives. If nothing happens, another app \
                 catches it, so choose other keys.",
                shortcut.symbols()
            )),
            Step::Works => self.shortcuts[self.changing as usize]
                .map(|shortcut| format!("{} works.", shortcut.symbols())),
        }
    }

    /// The shown ones, each with the area it belongs to.
    fn groups(&self) -> Vec<(&'static str, Vec<Purpose>)> {
        let of = |tools: &[Switch]| {
            let some = self.purposes.iter().copied();
            some.filter(|one| tools.contains(&one.tool())).collect()
        };
        let areas = Area::ALL.map(|area| (area.name(), of(switches_of(area))));
        let all = areas
            .into_iter()
            .chain([("Search", of(&[Switch::QuickSearch]))]);
        all.filter(|(_, some): &(_, Vec<_>)| !some.is_empty())
            .collect()
    }

    /// Which of the `sections` has the name of this area, if it has any keys.
    pub fn place_of(&self, area: Area) -> Option<usize> {
        // What is above the first name.
        let above = match self.keeper {
            Keeper::Boomrust => 1 + usize::from(self.taken.is_some()),
            Keeper::Desktop => 1,
            Keeper::User => return None,
        };
        let groups = self.groups();
        let at = groups.iter().position(|(name, _)| *name == area.name())?;
        // Each has its name and one line for each thing.
        let before = groups[..at].iter().map(|(_, some)| 1 + some.len());
        Some(above + before.sum::<usize>())
    }

    /// Everything about shortcuts, in parts that a page can scroll to.
    pub fn sections(&self, colors: Colors, cx: &mut Context<Self>) -> Vec<Div> {
        if self.purposes.is_empty() {
            let text = "There is nothing that could have keys. Turn on an area first.";
            return vec![div().child(words("no-shortcuts", text).text_color(colors.quiet))];
        }
        match self.keeper {
            Keeper::Boomrust => {}
            Keeper::Desktop => return self.of_desktop(colors),
            Keeper::User => return vec![self.of_user(colors, cx)],
        }
        let taken = self.taken.filter(|_| self.step != Step::Listening);
        let taken =
            taken.map(|shortcut| format!("{} uses {} itself", words::SYSTEM, shortcut.symbols()));
        let taken = taken.map(|taken| {
            let callout = callout(colors)
                .child(
                    message("shortcut-taken", taken, Urgency::WhenQuiet)
                        .font_weight(FontWeight::SEMIBOLD),
                )
                .child(words("shortcut-steps", SYSTEM_KEYS_HELP))
                .child(
                    main_button("open-keyboard", "Open Keyboard Settings", colors)
                        .mt(px(4.0))
                        .on_click(
                            cx.listener(|this, _, _, _| this.outside.open_keyboard_settings()),
                        ),
                );
            div().pb(px(12.0)).child(callout)
        });
        let row = |purpose: Purpose| self.row(purpose, colors, cx).into_any_element();
        let mut row = row;
        let lists = grouped(self.groups(), colors, &mut row);
        let hint = "Click the keys to choose others. They work in every program.";
        let hint = words("shortcut-hint", hint).text_color(colors.quiet);
        let hint = Some(div().pb(px(12.0)).child(hint));
        taken.into_iter().chain(hint).chain(lists).collect()
    }
}

/// One card for each area, with its name above.
fn grouped(
    groups: Vec<(&'static str, Vec<Purpose>)>,
    colors: Colors,
    row: &mut dyn FnMut(Purpose) -> AnyElement,
) -> Vec<Div> {
    let mut all = Vec::new();
    for (at, (name, purposes)) in groups.into_iter().enumerate() {
        let above = if at == 0 { 0.0 } else { 20.0 };
        all.push(div().pt(px(above)).pb(px(8.0)).child(heading(name)));
        let rows = purposes.into_iter().map(&mut *row).collect();
        all.extend(controls::rows(rows, colors));
    }
    all
}

/// Where boomrust can't set the shortcuts itself.
impl ShortcutField {
    fn of_desktop(&self, colors: Colors) -> Vec<Div> {
        let mut row = |purpose: Purpose| {
            let (label, _) = describe(purpose);
            let keys = self
                .kept
                .as_ref()
                .map(|kept| kept[purpose as usize].clone());
            let text = match keys {
                None => "Asking the desktop…".into(),
                Some(None) => "None".into(),
                Some(Some(keys)) => keys,
            };
            div()
                .flex()
                .items_center()
                .min_h(px(CONTROL))
                .child(div().flex_1().child(label))
                .child(words(label, text).text_color(colors.quiet))
                .into_any_element()
        };
        let has_none = |kept: &[Option<String>; Purpose::COUNT]| kept.iter().all(Option::is_none);
        let advice = match &self.kept {
            None => "Your desktop asks whether boomrust may have this shortcut. Allow it.",
            Some(kept) if has_none(kept) => {
                "Your desktop has no keys for boomrust. It asks again when boomrust starts the next \
                 time."
            }
            Some(_) => {
                "Your desktop keeps these shortcuts. Change them in its settings, where it lists \
                 boomrust."
            }
        };
        let advice = words("shortcut-advice", advice).text_color(colors.quiet);
        let mut all = vec![div().pb(px(12.0)).child(advice)];
        all.extend(grouped(self.groups(), colors, &mut row));
        all
    }

    fn of_user(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        // The words for the command, what else they do, and what to know if they come first.
        let first = format!(
            "On other desktops, boomrust uses {}. Add --copy or --save to the command to copy or save at \
             once.",
            Shortcut::default().symbols()
        );
        let mut actions = [
            (Purpose::Choose, "capture", "captures", first.as_str()),
            (
                Purpose::Record,
                "record",
                "records",
                "The same command stops a recording.",
            ),
            (
                Purpose::Color,
                "color",
                "picks a color",
                "The color that you click is copied.",
            ),
            (
                Purpose::Text,
                "text",
                "copies text",
                "The text in the area that you select is copied.",
            ),
            (
                Purpose::History,
                "history",
                "shows what you copied",
                "It shows what you copied before.",
            ),
            (
                Purpose::Change,
                "change",
                "changes copied text",
                "It shows what can be done with the text that you copied.",
            ),
            (
                Purpose::Ports,
                "ports",
                "shows open ports",
                "It shows which programs have a port open.",
            ),
            (
                Purpose::Convert,
                "convert",
                "converts pictures",
                "It opens a window for pictures that need another format or size.",
            ),
            (
                Purpose::Ruler,
                "measure",
                "measures the screen",
                "The size of what you click is copied.",
            ),
            (
                Purpose::Search,
                "search",
                "opens the quick search",
                "It finds programs and starts them.",
            ),
            (
                Purpose::Snippets,
                "snippets",
                "shows your text snippets",
                "Return copies one.",
            ),
            (
                Purpose::Monitor,
                "monitor",
                "shows the system monitor",
                "It says what the computer is busy with.",
            ),
            (Purpose::Draw, "draw", "draws on the screen", "Esc ends it."),
            (
                Purpose::SnapLeft,
                "snap left",
                "snaps a window",
                "It moves the window in front to the left half. The guide lists the other places.",
            ),
        ]
        .into_iter()
        .filter(|(purpose, ..)| self.purposes.contains(purpose));
        let (_, action, _, advice) = actions
            .next()
            .unwrap_or((Purpose::Choose, "capture", "", ""));
        let mut advice = String::from(advice);
        for (_, other, does, _) in actions {
            advice.push_str(&format!(
                " With “{other}” instead of “{action}”, it {does}."
            ));
        }
        let (steps, command) = self.outside.shortcut_steps(action);
        let copy = command.clone();
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(12.0))
            .child(words("shortcut-steps", steps))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        words("capture-command", command)
                            .min_w_0()
                            .font_family(platform::text::fixed_width()),
                    )
                    .child(
                        button("copy-command", "Copy", colors)
                            .aria_label("Copy the command")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.error = this.outside.copy_text(&copy).err();
                                cx.notify();
                            })),
                    ),
            )
            .child(words("shortcut-advice", advice).text_color(colors.quiet))
            .children(self.error.clone().map(|error| {
                message("shortcut-error", error, Urgency::AtOnce).text_color(colors.error)
            }))
    }
}

impl Render for ShortcutField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = Colors::of(window);
        div().children(self.sections(colors, cx))
    }
}
