//! The area with the captures: all of them as small pictures, and next to them what one can do with the one that
//! is chosen.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, ClickEvent, Context, Div, FocusHandle, FontWeight, ObjectFit, PromptButton,
    PromptLevel, Role, ScrollStrategy, UniformListScrollHandle, Window, div, prelude::*, px,
    uniform_list,
};

use super::{
    Area, Hub, MainWindow, SIDE,
    shelf::{Facts, Item, Place},
};
use crate::{
    core::{
        files::{self, Target},
        history::{Source, ago},
        message::{Act, FromWindow},
        picture::Picture,
        recording::time_text,
        request::Request,
        settings::{Change, Settings, Switch},
        shortcut::{Purpose, Then},
        words,
    },
    ui::{
        controls::{
            self, CARD_CORNER, CORNER, Choice, Colors, INNER_CORNER, Look, SMALL, Urgency, button,
            choices, main_button, message, pressable, shade, words as text,
        },
        icons,
        keys::{CopyMarked, EditMarked, GRID, Nudge, RemoveMarked},
    },
};

/// Who asks for an editor again after this time wants another one.
const AGAIN: Duration = Duration::from_secs(1);
/// Between two tiles, and between the tiles and the card.
const GAP: f32 = 8.0;
/// Around the picture of a tile.
const PAD: f32 = 6.0;
/// Below the picture, for two lines.
const LINES: f32 = 42.0;
/// The least width of a tile.
const TILE: f32 = 152.0;
const CARD: f32 = 248.0;
/// Of the preview in the card.
const SHOWN: f32 = 140.0;
const SHOWN_LOW: f32 = 72.0;
const SECOND: i64 = 1_000_000_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    All,
    Pictures,
    Videos,
}

impl Kind {
    fn has(self, item: &Item) -> bool {
        match self {
            Self::All => true,
            Self::Pictures => !item.is_video(),
            Self::Videos => item.is_video(),
        }
    }
}

/// What the view remembers. The choice itself is in the `Hub`, so that it survives a capture.
pub struct Grid {
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    columns: usize,
    /// What happened to this one last.
    said: Option<(Item, Result<String, String>)>,
    /// What happened to one that is no longer here.
    gone: Option<String>,
    asks: bool,
    /// The one that an editor was opened for last, and when somebody asked for that.
    edited: Option<(Item, Instant)>,
    /// For the first capture, to give it the keyboard.
    waits: bool,
}

impl Grid {
    pub fn new<V>(cx: &mut Context<V>) -> Self {
        Self {
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            columns: 1,
            said: None,
            gone: None,
            asks: false,
            edited: None,
            waits: false,
        }
    }
}

/// What needs the whole picture.
#[derive(Clone, Copy, PartialEq)]
enum Doing {
    Copy,
    ReadText,
    Pin,
    SaveAs,
}

/// The size, and how long a video is.
pub fn measures(facts: &Facts) -> String {
    let (width, height) = facts.size;
    let size = format!("{width} × {height}");
    match facts.length {
        Some(length) => format!("{}, {size}", time_text((length / SECOND).max(0) as u64)),
        None => size,
    }
}

/// How it looks, or a sign until that is known. Videos have a mark in the middle.
pub fn preview(hub: &Hub, item: &Item, fit: ObjectFit, colors: Colors) -> Div {
    let facts = hub.shelf.facts(item);
    let area = div()
        .relative()
        .flex()
        .flex_none()
        .w_full()
        .items_center()
        .justify_center()
        .rounded(px(INNER_CORNER))
        .overflow_hidden()
        .bg(colors.control);
    let shape = if item.is_video() {
        icons::RECORD
    } else {
        icons::IMAGE
    };
    match facts {
        Some(Some(facts)) => {
            area.child(controls::image(facts.image.clone(), fit))
                .when(item.is_video(), |area| {
                    area.child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(32.0))
                                    .rounded_full()
                                    .bg(shade())
                                    .child(icons::icon(icons::PLAY, gpui::white())),
                            ),
                    )
                })
        }
        // Not yet, or never.
        None | Some(None) => area.child(icons::icon(shape, colors.quiet)),
    }
}

impl MainWindow {
    fn shown(&self, cx: &Context<Self>) -> Vec<Item> {
        let hub = self.hub.read(cx);
        let mut all = hub.items();
        all.retain(|item| hub.kind.has(item));
        all
    }

    /// The one in the card. Without a choice, it is the newest.
    fn chosen(&self, shown: &[Item], cx: &Context<Self>) -> Option<Item> {
        let chosen = self.hub.read(cx).chosen.as_ref();
        let place = |item: &&Item| Some(&item.place) == chosen.map(|chosen| &chosen.place);
        shown.iter().find(place).or(shown.first()).cloned()
    }

    fn now_chosen(&self, cx: &Context<Self>) -> Option<Item> {
        self.chosen(&self.shown(cx), cx)
    }

    fn choose(&mut self, item: Item, cx: &mut Context<Self>) {
        self.grid.gone = None;
        self.hub.update(cx, |hub, cx| {
            hub.chosen = Some(item);
            cx.notify();
        });
        cx.notify();
    }

    fn step(&mut self, by: &Nudge, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        let Some(chosen) = self.chosen(&shown, cx) else {
            return;
        };
        let now = shown.iter().position(|item| *item == chosen).unwrap_or(0);
        let by = isize::from(by.x) + isize::from(by.y) * self.grid.columns as isize;
        let next = now.saturating_add_signed(by);
        // Below the last row there is nothing, but a shorter last row can still be reached.
        let last = shown.len() - 1;
        let next = match next > last && now / self.grid.columns == last / self.grid.columns {
            true => now,
            false => next.min(last),
        };
        let row = next / self.grid.columns;
        self.grid
            .scroll
            .scroll_to_item(row, ScrollStrategy::Nearest);
        self.choose(shown[next].clone(), cx);
    }

    /// Chooses the one that will be in its place, and says what happened to it.
    fn leave(&mut self, item: &Item, what: String, cx: &mut Context<Self>) {
        let shown = self.shown(cx);
        if let Some(at) = shown.iter().position(|one| one == item) {
            let next = shown.get(at + 1).or(at.checked_sub(1).map(|at| &shown[at]));
            if let Some(next) = next {
                self.choose(next.clone(), cx);
            }
        }
        self.grid.gone = Some(what);
        cx.notify();
    }

    /// The arrow keys work at once, or as soon as the list has arrived.
    pub(super) fn focus_captures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.grid.waits = self.shown(cx).is_empty();
        if !self.grid.waits {
            window.focus(&self.grid.focus, cx);
        }
    }

    pub(super) fn follow_captures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_here = self.hub.read(cx).area == Area::Captures && self.search.is_none();
        self.grid.waits &= is_here;
        if self.grid.waits {
            self.focus_captures(window, cx);
        }
    }

    fn say(&mut self, about: Item, what: Result<String, String>, cx: &mut Context<Self>) {
        self.grid.said = Some((about, what));
        cx.notify();
    }

    fn edit(&mut self, item: &Item, cx: &mut Context<Self>) {
        // A key that is held asks again and again, until the editor is in front.
        let last = self.grid.edited.replace((item.clone(), Instant::now()));
        if last.is_some_and(|(last, when)| last == *item && when.elapsed() < AGAIN) {
            return;
        }
        let hub = self.hub.read(cx);
        hub.outside.send(match &item.place {
            Place::File(path) if item.is_video() => {
                FromWindow::Now(Request::Trim(Some(path.clone())))
            }
            Place::File(path) => FromWindow::Now(Request::Edit(path.clone())),
            Place::Kept(id) => FromWindow::History(Source::Recent, Act::Edit(*id)),
        });
    }

    fn act(&mut self, item: Item, doing: Doing, window: &mut Window, cx: &mut Context<Self>) {
        if item.is_video() {
            return;
        }
        let hub = self.hub.read(cx);
        let (outside, settings) = (hub.outside.clone(), hub.settings.clone());
        let open = hub.open_picture(&item);
        let recognize = outside.recognize();
        if doing == Doing::ReadText {
            self.say(item.clone(), Ok("Reading the text…".into()), cx);
        }
        let name = match &item.place {
            Place::File(path) => path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            Place::Kept(_) => files::name_for(outside.local_time()),
        };
        cx.spawn_in(window, async move |this, cx| {
            let opened = cx.background_executor().spawn(async move {
                let picture = open()?;
                let text = (doing == Doing::ReadText).then(|| recognize(&picture));
                Ok((picture, text.transpose()?))
            });
            let opened: Result<(Picture, Option<String>), String> = opened.await;
            let done = match (opened, doing) {
                (Err(reason), _) => Err(reason),
                (Ok((picture, _)), Doing::Copy) => {
                    outside.copy_picture(&picture).map(|()| "Copied".into())
                }
                (Ok((picture, _)), Doing::Pin) => outside
                    .pin(&picture)
                    .map(|()| "It stays on top now. Esc on it takes it away.".into()),
                (Ok((_, text)), Doing::ReadText) => {
                    let text = text.unwrap_or_default();
                    match text.trim().is_empty() {
                        true => Ok("No text found".into()),
                        false => outside.copy_text(&text).map(|()| copied(&text)),
                    }
                }
                (Ok((picture, _)), Doing::SaveAs) => {
                    let (format, folder) = (settings.format, settings.last_folder.as_deref());
                    let Some(path) = outside.ask_where_to_save(&name, format, folder).await else {
                        return;
                    };
                    outside.settings_file().remember_choice(&path, &settings);
                    let saving = cx.background_executor().spawn(async move {
                        files::save(&picture, &Target::File(path), format, settings.jpeg_quality)
                    });
                    saving.await.map(|path| {
                        outside.send(FromWindow::Saved(path));
                        "Saved".into()
                    })
                }
            };
            let _ = this.update(cx, |this, cx| this.say(item, done, cx));
        })
        .detach();
    }

    /// The file can go to the trash, but only if the user says so again.
    fn ask_to_remove(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) {
        let path = match &item.place {
            Place::Kept(id) => {
                let act = FromWindow::History(Source::Recent, Act::Remove(*id));
                self.hub.read(cx).outside.send(act);
                return self.leave(&item, "Removed".into(), cx);
            }
            Place::File(path) => path.clone(),
        };
        if std::mem::replace(&mut self.grid.asks, true) {
            return;
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let move_it = format!("Move to {}", words::TRASH);
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Remove “{name}”?"),
            Some("From the list only, the file stays where it is."),
            &[
                PromptButton::ok("Remove from List"),
                PromptButton::new(move_it),
                PromptButton::cancel("Cancel"),
            ],
            cx,
        );
        let trash = self.hub.read(cx).outside.trash();
        cx.spawn(async move |this, cx| {
            let done = match answer.await {
                Ok(0) => Ok(Some("Removed from the list".to_owned())),
                Ok(1) => {
                    let path = path.clone();
                    let moving = cx.background_executor().spawn(async move { trash(&path) });
                    let done = format!("Moved to {}", words::TRASH);
                    moving.await.map(|()| Some(done))
                }
                _ => Ok(None),
            };
            let _ = this.update(cx, |this, cx| {
                this.grid.asks = false;
                match done {
                    Ok(Some(done)) => {
                        let forget = FromWindow::Forget(Some(path));
                        this.hub.read(cx).outside.send(forget);
                        this.leave(&item, done, cx);
                    }
                    Ok(None) => {}
                    Err(reason) => {
                        let reason = format!("The file could not be moved. {reason}");
                        this.say(item, Err(reason), cx);
                    }
                }
            });
        })
        .detach();
    }

    fn ask_to_clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.grid.asks, true) {
            return;
        }
        let answer = window.prompt(
            PromptLevel::Warning,
            "Clear the list?",
            Some("The files stay where they are. Captures that were never saved are gone."),
            &[
                PromptButton::ok("Clear List"),
                PromptButton::cancel("Cancel"),
            ],
            cx,
        );
        cx.spawn(async move |this, cx| {
            let is_sure = answer.await == Ok(0);
            let _ = this.update(cx, |this, cx| {
                this.grid.asks = false;
                let hub = this.hub.read(cx);
                if is_sure {
                    hub.outside.send(FromWindow::Forget(None));
                    if hub.recent.is_some() {
                        let clear = FromWindow::History(Source::Recent, Act::Clear);
                        hub.outside.send(clear);
                    }
                }
            });
        })
        .detach();
    }

    /// The card shows this one.
    pub(super) fn show_capture(&mut self, item: Item, cx: &mut Context<Self>) {
        self.hub.update(cx, |hub, _| hub.kind = Kind::All);
        self.choose(item, cx);
        self.go_to(Area::Captures, cx);
    }

    /// The choices on the left, and how to make a new one on the right.
    fn captures_top(&self, has_starts: bool, colors: Colors, cx: &mut Context<Self>) -> Div {
        let hub = self.hub.read(cx);
        let (kind, settings) = (hub.kind, hub.settings.clone());
        let choice = |label: &'static str, name: &'static str, one: Kind| {
            let choose = cx.listener(move |this: &mut Self, _: &(), _, cx| {
                this.hub.update(cx, |hub, cx| {
                    hub.kind = one;
                    cx.notify();
                });
                this.grid.scroll.scroll_to_item(0, ScrollStrategy::Top);
            });
            Choice::new(label, name, kind == one, choose)
        };
        let kinds = vec![
            choice("All", "All captures", Kind::All),
            choice("Pictures", "Only pictures", Kind::Pictures),
            choice("Videos", "Only videos", Kind::Videos),
        ];
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .pb(px(12.0))
            .child(choices("Show", kinds, colors))
            .when(has_starts, |row| {
                row.child(Self::new_ones(&settings, colors, cx))
            })
    }

    /// How to get another one. The main one is at the end.
    fn new_ones(settings: &Settings, colors: Colors, cx: &mut Context<Self>) -> Div {
        let go = |request: Request| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, window, cx| {
                this.open(&request, window, cx);
            })
        };
        let record = Request::Capture(Then::Record);
        let record = match settings.screenshots {
            true => button("record", "Record", colors).px(px(12.0)),
            false => main_button("record", "Record", colors).px(px(16.0)),
        }
        .on_click(go(record));
        div()
            .flex()
            .gap(px(8.0))
            .when(settings.screenshots, |row| {
                row.child(
                    button("open", "Open Picture…", colors)
                        .px(px(12.0))
                        .on_click(go(Request::Open)),
                )
            })
            .when(settings.recording, |row| row.child(record))
            .when(settings.screenshots, |row| {
                row.child(
                    main_button("capture", "Capture", colors)
                        .px(px(16.0))
                        .on_click(go(Request::Capture(Then::Choose))),
                )
            })
    }

    fn tile(
        &self,
        item: &Item,
        (at, count): (usize, usize),
        is_chosen: bool,
        high: f32,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hub = self.hub.read(cx);
        let name = hub.name(item);
        let note = match hub.shelf.facts(item) {
            Some(Some(facts)) => measures(facts),
            Some(None) => "Can't be shown".into(),
            None => " ".into(),
        };
        let (around, colors) = (colors, colors.on_marked(is_chosen));
        let (choose, edit) = (item.clone(), item.clone());
        div()
            .id(("capture", at))
            .debug_selector(move || format!("capture {at}"))
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_description(note.clone())
            .aria_selected(is_chosen)
            .when(is_chosen, |tile| tile.aria_active_descendant())
            .aria_position_in_set(at + 1)
            .aria_size_of_set(count)
            .flex_1()
            .min_w_0()
            .p(px(PAD))
            .rounded(px(CORNER))
            .map(|tile| match is_chosen {
                true => tile.bg(around.selected).text_color(around.on_selected),
                false => tile.hover(|tile| tile.bg(around.hover)),
            })
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                window.focus(&this.grid.focus, cx);
                this.choose(choose.clone(), cx);
                if event.click_count() == 2 {
                    this.edit(&edit, cx);
                }
            }))
            .child(preview(hub, item, ObjectFit::Cover, colors).h(px(high)))
            .child(div().pt(px(4.0)).truncate().child(name))
            .child(
                div()
                    .truncate()
                    .text_size(px(SMALL))
                    .text_color(colors.quiet)
                    .child(note),
            )
            .into_any_element()
    }

    fn tiles(
        &mut self,
        shown: &[Item],
        colors: Colors,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let room = f32::from(window.viewport_size().width) - SIDE - 2.0 * 24.0 - CARD - 16.0;
        self.grid.columns = (((room + GAP) / (TILE + GAP)) as usize).max(2);
        let columns = self.grid.columns;
        let wide = (room - GAP * (columns - 1) as f32) / columns as f32;
        let high = ((wide - 2.0 * PAD) * 0.62).round();
        let (count, chosen) = (shown.len(), self.chosen(shown, cx));
        let rows = count.div_ceil(columns);
        let all = shown.to_vec();
        let draw = cx.processor(move |this: &mut Self, rows: Range<usize>, window, cx| {
            let seen = rows.start * columns..(rows.end * columns).min(all.len());
            let mut wanted = all[seen].to_vec();
            wanted.extend(chosen.clone());
            this.hub.update(cx, |hub, cx| hub.want(wanted, window, cx));
            rows.map(|row| {
                let from = row * columns;
                let items = all[from..(from + columns).min(all.len())].iter();
                let tiles: Vec<_> = (from..)
                    .zip(items)
                    .map(|(at, item)| {
                        let is_chosen = chosen.as_ref() == Some(item);
                        this.tile(item, (at, all.len()), is_chosen, high, colors, cx)
                    })
                    .collect();
                let missing = columns - tiles.len();
                div()
                    .flex()
                    .w_full()
                    .h(px(high + 2.0 * PAD + LINES + GAP))
                    .pb(px(GAP))
                    .gap(px(GAP))
                    .children(tiles)
                    .children((0..missing).map(|_| div().flex_1().p(px(PAD))))
                    .into_any_element()
            })
            .collect()
        });
        div().flex().flex_col().flex_1().min_w_0().child(
            div()
                .id("captures")
                .debug_selector(|| "captures".into())
                .role(Role::ListBox)
                .aria_label("Captures")
                .key_context(GRID)
                .track_focus(&self.grid.focus)
                .tab_stop(true)
                .rounded(px(CORNER))
                .focus_visible(|style| colors.ring(style, colors.focus))
                .on_action(cx.listener(|this, by: &Nudge, _, cx| this.step(by, cx)))
                .on_action(cx.listener(|this, _: &EditMarked, _, cx| {
                    if let Some(item) = this.now_chosen(cx) {
                        this.edit(&item, cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &CopyMarked, window, cx| {
                    if let Some(item) = this.now_chosen(cx) {
                        this.act(item, Doing::Copy, window, cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &RemoveMarked, window, cx| {
                    if let Some(item) = this.now_chosen(cx) {
                        this.ask_to_remove(item, window, cx);
                    }
                }))
                .flex_1()
                .min_h_0()
                .child(
                    uniform_list("rows", rows, draw)
                        .track_scroll(&self.grid.scroll)
                        .size_full(),
                ),
        )
    }

    /// The chosen one and everything that can be done with it.
    fn card(
        &self,
        item: &Item,
        colors: Colors,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hub = self.hub.read(cx);
        let facts = hub.shelf.facts(item).flatten();
        let ago = ago(hub.outside.now().saturating_sub(item.time));
        let about = match facts {
            Some(facts) => format!("{}, {ago}", measures(facts)),
            None => ago,
        };
        let name = hub.name(item);
        // All buttons should be seen without scrolling.
        let is_low = window.viewport_size().height < px(580.0);
        let high = if is_low { SHOWN_LOW } else { SHOWN };
        let reads_text = hub.outside.text_problem().is_none();
        let is_video = item.is_video();
        // What can't be read can't be copied either.
        let is_broken = matches!(hub.shelf.facts(item), Some(None));
        let does = |id: &'static str, label: &'static str, doing: Doing| {
            let item = item.clone();
            button(id, label, colors).flex_1().on_click(
                cx.listener(move |this, _, window, cx| this.act(item.clone(), doing, window, cx)),
            )
        };
        let pair = |left: AnyElement, right: AnyElement| {
            div().flex().gap(px(8.0)).child(left).child(right)
        };
        let edit = item.clone();
        let main = main_button(
            "edit",
            if is_video {
                "Cut or Make a GIF…"
            } else {
                "Edit"
            },
            colors,
        )
        .w_full()
        .on_click(cx.listener(move |this, _, _, cx| this.edit(&edit, cx)));
        let show = match &item.place {
            Place::File(path) => {
                let path = path.clone();
                Some(
                    button("show", "Show File", colors)
                        .flex_1()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.hub.read(cx).outside.show_file(&path);
                        })),
                )
            }
            Place::Kept(_) => None,
        };
        let remove = item.clone();
        let remove = button("remove", "Remove…", colors)
            .flex_1()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.ask_to_remove(remove.clone(), window, cx);
            }));
        let said = self.grid.said.as_ref().filter(|(about, _)| about == item);
        let said = said.map(|(_, said)| match said {
            Ok(text) => message("said", text.clone(), Urgency::WhenQuiet).text_color(colors.quiet),
            Err(text) => message("said", text.clone(), Urgency::AtOnce).text_color(colors.error),
        });
        div()
            .id("chosen")
            .role(Role::Group)
            .aria_label(name.clone())
            .flex()
            .flex_col()
            .flex_none()
            .w(px(CARD))
            .max_h_full()
            .self_start()
            .overflow_y_scroll()
            .gap(px(8.0))
            .p(px(12.0))
            .rounded(px(CARD_CORNER))
            .border_1()
            .border_color(colors.line)
            .bg(colors.raised)
            .child(preview(hub, item, ObjectFit::Contain, colors).h(px(high)))
            .child(
                div()
                    .child(
                        text("name", name)
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        text("about", about)
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    ),
            )
            .when(!is_broken, |card| card.child(main))
            .when(!is_broken && !is_video, |card| {
                let copy = does("copy", "Copy", Doing::Copy).into_any_element();
                let read = does("text", "Copy Text", Doing::ReadText).into_any_element();
                let pin = does("pin", "Pin", Doing::Pin).into_any_element();
                let save = does("save", "Save as…", Doing::SaveAs).into_any_element();
                match reads_text {
                    true => card.child(pair(copy, read)).child(pair(pin, save)),
                    false => card.child(pair(copy, pin)).child(div().flex().child(save)),
                }
            })
            .child(div().flex().gap(px(8.0)).children(show).child(remove))
            .children(said)
            .into_any_element()
    }

    /// Nothing is there. Says why, and what to do.
    fn no_captures(&self, settings: &Settings, colors: Colors, cx: &mut Context<Self>) -> Div {
        let hub = self.hub.read(cx);
        let (title, note, turns_on) = if !settings.list_captures && hub.kind == Kind::All {
            (
                "The list is off",
                "With it, you find here what you captured and saved.".to_owned(),
                true,
            )
        } else if settings.recording && (hub.kind == Kind::Videos || !settings.screenshots) {
            (
                "No videos yet",
                "Record a part of the screen or all of it. What you save appears here.".into(),
                false,
            )
        } else {
            let keys = settings.active_shortcut(Purpose::Choose);
            let keys = keys.map(|keys| format!(" {} does it from anywhere.", keys.symbols()));
            (
                "No captures yet",
                format!(
                    "Drag over anything on the screen. What you save appears here.{}",
                    keys.unwrap_or_default()
                ),
                false,
            )
        };
        let start = match turns_on {
            true => main_button("first", "Turn It On", colors)
                .px(px(16.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.save(&Change::Switch(Switch::ListCaptures, true), cx);
                }))
                .into_any_element(),
            false => Self::new_ones(settings, colors, cx).into_any_element(),
        };
        nothing(icons::IMAGES, title, note, colors).child(start)
    }

    pub(super) fn captures(
        &mut self,
        colors: Colors,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let shown = self.shown(cx);
        let hub = self.hub.read(cx);
        let (settings, is_known) = (hub.settings.clone(), hub.shelf.is_known());
        let area = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .px(px(24.0))
            .pt(px(4.0));
        let Some(chosen) = self.chosen(&shown, cx) else {
            // Until the list was read there is nothing to say.
            let has_others = self.hub.read(cx).kind != Kind::All;
            return area
                .when(has_others, |area| {
                    area.child(self.captures_top(false, colors, cx))
                })
                .when(is_known, |area| {
                    area.child(self.no_captures(&settings, colors, cx))
                });
        };
        let count = match shown.len() {
            1 => "1 capture".into(),
            count => format!("{count} captures"),
        };
        let tiles = self.tiles(&shown, colors, window, cx);
        area.child(self.captures_top(true, colors, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .gap(px(16.0))
                    .child(tiles)
                    .child(self.card(&chosen, colors, window, cx)),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_between()
                    .py(px(8.0))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.0))
                            .text_size(px(SMALL))
                            .child(text("count", count).text_color(colors.quiet))
                            .children(self.grid.gone.clone().map(|gone| {
                                message("gone", gone, Urgency::WhenQuiet).text_color(colors.focus)
                            })),
                    )
                    .child(
                        pressable("clear", "Clear List…", Look::Bare, colors)
                            .role(Role::Button)
                            .px(px(8.0))
                            .text_color(colors.quiet)
                            .child("Clear List…")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.ask_to_clear(window, cx)),
                            ),
                    ),
            )
    }
}

/// In the middle of an area that has nothing to show. What goes below it says how to change that.
pub fn nothing(shape: &'static str, title: &'static str, note: String, colors: Colors) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .pb(px(24.0))
        .child(icons::icon(shape, colors.quiet).size(px(32.0)))
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .child(controls::heading(title))
                .child(
                    message("nothing", note, Urgency::WhenQuiet)
                        .max_w(px(360.0))
                        .text_center()
                        .text_color(colors.quiet),
                ),
        )
}

fn copied(text: &str) -> String {
    match text.trim().lines().count() {
        1 => "Copied the text, 1 line".into(),
        lines => format!("Copied the text, {lines} lines"),
    }
}
