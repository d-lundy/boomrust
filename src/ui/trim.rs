//! The window that cuts the beginning and the end off a video, or makes a GIF of what stays.

use std::{
    cell::Cell,
    fs::File,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, mpsc},
};

use gpui::{
    AccessibleAction, Bounds, Context, CursorStyle, Div, Entity, FocusHandle, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, RenderImage, Role,
    SharedString, Stateful, Window, canvas, div, img, prelude::*, px, relative,
};

use super::{
    controls::{
        BAR, CORNER, Colors, INNER_CORNER, SMALL, alert, button, dimmed, keep_focus, main_button,
        root, title_bar, window_buttons, window_buttons_width, words,
    },
    frame,
    keys::{CloseWindow, HANDLE, Nudge, Save, TRIM},
    outside::Shared,
};
use crate::core::{
    files,
    gif::{self, Gif},
    message::{FromWindow, ToWindow},
    picture::Picture,
    trim::{Movie, Time, nearest},
};

const SECOND: Time = 1_000_000_000;
pub const WIDTH: f32 = 760.0;
pub const HEIGHT: f32 = 476.0;
/// How wide a handle is.
const GRIP: f32 = 12.0;
const STRIP: f32 = 52.0;
/// How many small pictures the strip has.
const SMALL_ONES: usize = 10;
/// The longer side of the two large pictures and of the small ones, in pixels.
const LARGE: u32 = 960;
const TINY: u32 = 160;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Start,
    Stop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Video,
    Gif,
}

/// Reads one picture after the other. The system's decoder stays on the thread that opened it.
#[derive(Clone)]
struct Reader {
    ask: mpsc::Sender<Time>,
    answers: Arc<Mutex<mpsc::Receiver<Result<Picture, String>>>>,
}

impl Reader {
    fn new(path: PathBuf, outside: &Shared) -> Self {
        let (ask, asked) = mpsc::channel();
        let (answer, answers) = mpsc::channel();
        let open = outside.video();
        std::thread::spawn(move || {
            let mut video = open(&path, LARGE);
            // It ends with the window.
            while let Ok(at) = asked.recv() {
                let picture = match &mut video {
                    Ok(read) => read(at),
                    Err(reason) => Err(reason.clone()),
                };
                if answer.send(picture).is_err() {
                    return;
                }
            }
        });
        Self {
            ask,
            answers: Arc::new(Mutex::new(answers)),
        }
    }
}

/// A picture on the screen, and the time in the video that it is from.
type Shown = Option<(Time, Arc<RenderImage>)>;

impl Reader {
    /// Waits for the picture at this time.
    fn read(&self, at: Time) -> Result<Picture, String> {
        let gone = || "The pictures can't be read.".to_owned();
        self.ask.send(at).map_err(|_| gone())?;
        let answers = self.answers.lock().map_err(|_| gone())?;
        answers.recv().map_err(|_| gone())?
    }
}

struct Opened {
    path: PathBuf,
    movie: Arc<Movie>,
    reader: Reader,
    is_reading: bool,
    /// Why there are no pictures. The video can be cut without them.
    no_pictures: Option<String>,
    from: Time,
    to: Time,
    large: [Shown; 2],
    small: Vec<Arc<RenderImage>>,
}

impl Opened {
    fn length(&self) -> Time {
        self.movie.ends().last().copied().unwrap_or(1).max(1)
    }

    fn at(&self, end: End) -> Time {
        match end {
            End::Start => self.from,
            End::Stop => self.to,
        }
    }

    /// Where this end can go without passing the other one.
    fn places(&self, end: End) -> &[Time] {
        match end {
            End::Start => {
                let all = self.movie.starts();
                &all[..all.partition_point(|at| *at < self.to)]
            }
            End::Stop => {
                let all = self.movie.ends();
                &all[all.partition_point(|at| *at <= self.from)..]
            }
        }
    }

    fn is_cut(&self) -> bool {
        self.movie.starts().first() != Some(&self.from)
            || self.movie.ends().last() != Some(&self.to)
    }

    /// The time of the picture to show for this end. The last one is shown before the end.
    fn shown_at(&self, end: End) -> Time {
        match end {
            End::Start => self.from + SECOND / 1000,
            End::Stop => (self.to - SECOND / 1000).max(self.from),
        }
    }

    /// The picture that is needed most: those of the two ends, and then the small ones.
    fn wanted(&self) -> Option<(Option<End>, Time)> {
        for (end, shown) in [End::Start, End::Stop].into_iter().zip(&self.large) {
            let at = self.shown_at(end);
            if shown.as_ref().is_none_or(|(old, _)| *old != at) {
                return Some((Some(end), at));
            }
        }
        let next = self.small.len();
        let middle = (2 * next + 1) as Time * self.length() / (2 * SMALL_ONES) as Time;
        (next < SMALL_ONES).then_some((None, middle))
    }
}

pub struct TrimWindow {
    outside: Shared,
    video: Option<Opened>,
    /// Of the two handles.
    focus: [FocusHandle; 2],
    /// Where the strip was drawn, without the room for the handles.
    strip: Rc<Cell<Bounds<Pixels>>>,
    /// The handle that is being moved, and how far from its place the pointer took it.
    drag: Option<(End, Pixels)>,
    is_saving: bool,
    /// The user has closed the window, and it goes as soon as the file is complete.
    closes: bool,
    /// How much of the GIF is done, from 0 to 1. Without it, the work on it ends.
    gif: Option<f32>,
    /// The new file, until something changes.
    saved: Option<(Kind, SharedString)>,
    problem: Option<String>,
}

impl TrimWindow {
    pub fn new(outside: Shared, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = [(); 2].map(|()| cx.focus_handle().tab_stop(true));
        window.focus(&focus[0], cx);
        keep_focus(&focus[0], window, cx);
        let view = cx.weak_entity();
        window.on_window_should_close(cx, move |_, cx| {
            let may_close = view.update(cx, |this, cx| this.may_close(cx));
            may_close.unwrap_or(true)
        });
        Self {
            outside,
            video: None,
            focus,
            strip: Rc::default(),
            drag: None,
            is_saving: false,
            closes: false,
            gif: None,
            saved: None,
            problem: None,
        }
    }

    pub fn hear(&mut self, message: ToWindow, cx: &mut Context<Self>) {
        match message {
            ToWindow::Open(path) => self.open(path, cx),
            ToWindow::Close if self.may_close(cx) => cx.quit(),
            _ => {}
        }
    }

    /// The process ends with its window, and would leave half a file behind. A GIF takes long, and
    /// nothing of it is written before its end, so it is only stopped.
    fn may_close(&mut self, cx: &mut Context<Self>) -> bool {
        self.closes = self.is_saving;
        self.gif = None;
        cx.notify();
        !self.is_saving
    }

    fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let reading = cx.background_executor().spawn({
            let path = path.clone();
            async move {
                let mut file = File::open(&path).map_err(|error| files::reason(&error))?;
                Movie::read(&mut file)
            }
        });
        cx.spawn(async move |this, cx| {
            let movie = reading.await;
            let _ = this.update(cx, |this, cx| {
                match movie {
                    Ok(movie) => {
                        this.video = Some(Opened {
                            reader: Reader::new(path.clone(), &this.outside),
                            path,
                            from: movie.starts()[0],
                            to: movie.ends().last().copied().unwrap_or_default(),
                            movie: Arc::new(movie),
                            is_reading: false,
                            no_pictures: None,
                            large: [None, None],
                            small: Vec::new(),
                        });
                        this.read_next(cx);
                    }
                    Err(reason) => this.problem = Some(reason),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Reads one picture at a time, so that a fast hand on a handle does not leave a long queue.
    fn read_next(&mut self, cx: &mut Context<Self>) {
        let Some(video) = &mut self.video else {
            return;
        };
        if video.is_reading || video.no_pictures.is_some() {
            return;
        }
        let Some((end, at)) = video.wanted() else {
            return;
        };
        video.is_reading = true;
        let reader = video.reader.clone();
        let reading = cx.background_executor().spawn(async move {
            reader.read(at).map(|picture| {
                let picture = match end {
                    Some(_) => picture,
                    None => picture.smaller(TINY),
                };
                let (width, height) = picture.size();
                super::to_texture(width, height, picture.rgba())
            })
        });
        cx.spawn(async move |this, cx| {
            let picture = reading.await;
            let _ = this.update(cx, |this, cx| {
                let Some(video) = &mut this.video else {
                    return;
                };
                video.is_reading = false;
                match picture {
                    Ok(image) => match end {
                        Some(end) => {
                            let old = video.large[end as usize].replace((at, image));
                            if let Some((_, old)) = old {
                                cx.drop_image(old, None);
                            }
                        }
                        None => video.small.push(image),
                    },
                    Err(reason) => video.no_pictures = Some(reason),
                }
                this.read_next(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Moves an end to the nearest place that is possible.
    fn put(&mut self, end: End, to: Time, cx: &mut Context<Self>) {
        let Some(video) = self.video.as_mut().filter(|_| !self.is_saving) else {
            return;
        };
        let Some(place) = nearest(video.places(end), to) else {
            return;
        };
        if place == video.at(end) {
            return;
        }
        match end {
            End::Start => video.from = place,
            End::Stop => video.to = place,
        }
        self.saved = None;
        self.problem = None;
        self.read_next(cx);
        cx.notify();
    }

    /// To the next place, a second further, or as far as possible.
    fn step(&mut self, end: End, nudge: Nudge, cx: &mut Context<Self>) {
        let Some(video) = &self.video else {
            return;
        };
        let (now, places) = (video.at(end), video.places(end));
        let far = match (nudge.x.abs() > 1, nudge.resize) {
            (true, _) => Time::MAX / 4,
            (false, true) => SECOND,
            (false, false) => 1,
        };
        let to = if nudge.x > 0 {
            let next = places.get(places.partition_point(|at| *at < now.saturating_add(far)));
            next.or(places.last())
        } else {
            let next = places.partition_point(|at| *at <= now.saturating_sub(far));
            next.checked_sub(1)
                .and_then(|at| places.get(at))
                .or(places.first())
        };
        if let Some(to) = to.copied() {
            self.put(end, to, cx);
        }
    }

    fn grab(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(video) = &self.video else {
            return;
        };
        let x = event.position.x;
        let [start, stop] = [End::Start, End::Stop].map(|end| self.x_of(video, end));
        // Both can be in the same place. Then the side decides.
        let (end, place) = if x - start < stop - x {
            (End::Start, start)
        } else {
            (End::Stop, stop)
        };
        let off = x - place;
        let is_on_it = off.abs() <= px(GRIP);
        self.drag = Some((end, if is_on_it { off } else { px(0.0) }));
        window.focus(&self.focus[end as usize], cx);
        window.prevent_default();
        self.pull(x, cx);
    }

    fn x_of(&self, video: &Opened, end: End) -> Pixels {
        let strip = self.strip.get();
        strip.left() + strip.size.width * share(video.at(end), video.length())
    }

    fn pull(&mut self, x: Pixels, cx: &mut Context<Self>) {
        let (Some((end, off)), Some(video)) = (self.drag, &self.video) else {
            return;
        };
        let strip = self.strip.get();
        let along = f64::from((x - off - strip.left()) / strip.size.width.max(px(1.0)));
        let to = along.clamp(0.0, 1.0) * video.length() as f64;
        self.put(end, to as Time, cx);
    }

    fn can_save(&self) -> bool {
        let is_cut = self.video.as_ref().is_some_and(Opened::is_cut);
        is_cut && self.has_no(Kind::Video)
    }

    fn can_make_gif(&self) -> bool {
        let video = self.video.as_ref();
        video.is_some_and(|video| video.no_pictures.is_none()) && self.has_no(Kind::Gif)
    }

    /// Whether this was not just saved, and nothing is being saved.
    fn has_no(&self, kind: Kind) -> bool {
        !self.is_saving && self.saved.as_ref().is_none_or(|(saved, _)| *saved != kind)
    }

    fn make_gif(&mut self, cx: &mut Context<Self>) {
        let Some(video) = self.video.as_ref().filter(|_| self.can_make_gif()) else {
            return;
        };
        let (path, from, to) = (video.path.clone(), video.from, video.to);
        self.problem = None;
        if to - from > gif::LONGEST {
            self.problem = Some("A GIF can be one minute long. Move the handles closer.".into());
            cx.notify();
            return;
        }
        self.is_saving = true;
        self.gif = Some(0.0);
        // The other reader may be busy with the handles.
        let reader = Reader::new(path.clone(), &self.outside);
        cx.spawn(async move |this, cx| {
            let work = cx.background_executor().clone();
            let mut gif: Option<Gif> = None;
            let mut new = Ok(None);
            let times = gif::times(from, to);
            let count = times.len();
            for (done, at) in times.enumerate() {
                let share = done as f32 / count as f32;
                let goes_on = this.update(cx, |this, cx| {
                    cx.notify();
                    this.gif.as_mut().map(|gif| *gif = share).is_some()
                });
                if !goes_on.unwrap_or(false) {
                    gif = None;
                    break;
                }
                let reader = reader.clone();
                let next = work.spawn(async move {
                    let picture = reader.read((at + SECOND / 1000).min(to - 1))?;
                    let mut gif = match gif {
                        Some(gif) => gif,
                        None => Gif::new(&picture)?,
                    };
                    gif.add(&picture, at - from)?;
                    Ok::<_, String>(gif)
                });
                match next.await {
                    Ok(next) => gif = Some(next),
                    Err(reason) => {
                        gif = None;
                        new = Err(reason);
                        break;
                    }
                }
            }
            if let Some(gif) = gif {
                let write = move || gif::save_beside(&path, &gif.finish(to - from)?);
                new = work.spawn(async move { write() }).await.map(Some);
            }
            let _ = this.update(cx, |this, cx| {
                this.gif = None;
                this.finish(Kind::Gif, new, cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// Without a file or a reason, the user stopped it.
    fn finish(&mut self, kind: Kind, new: Result<Option<PathBuf>, String>, cx: &mut Context<Self>) {
        self.is_saving = false;
        // Somebody has to see what went wrong.
        if std::mem::take(&mut self.closes) && new.is_ok() {
            cx.quit();
        }
        match new {
            Ok(Some(new)) => {
                self.saved = Some((kind, name_of(&new)));
                self.outside.send(FromWindow::Trimmed(new));
            }
            Ok(None) => {}
            Err(reason) => {
                let what = match kind {
                    Kind::Video => "video",
                    Kind::Gif => "GIF",
                };
                self.problem = Some(format!("The {what} could not be saved: {reason}"));
            }
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(video) = self.video.as_ref().filter(|_| self.can_save()) else {
            return;
        };
        let (path, movie) = (video.path.clone(), video.movie.clone());
        let (from, to) = (video.from, video.to);
        self.is_saving = true;
        self.problem = None;
        let writing = cx
            .background_executor()
            .spawn(async move { movie.save_beside(&path, from, to) });
        cx.spawn(async move |this, cx| {
            let new = writing.await;
            let _ = this.update(cx, |this, cx| {
                this.finish(Kind::Video, new.map(Some), cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn large(video: &Opened, end: End, colors: Colors) -> Div {
        let (name, at) = match end {
            End::Start => ("Start", video.from),
            End::Stop => ("End", video.to),
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(8.0))
            .child(
                div()
                    .id(name)
                    .role(Role::Image)
                    .aria_label(match end {
                        End::Start => "The first picture that stays",
                        End::Stop => "The last picture that stays",
                    })
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(CORNER))
                    .overflow_hidden()
                    .bg(colors.control)
                    .children(video.large[end as usize].as_ref().map(|(_, image)| {
                        img(image.clone())
                            .size_full()
                            .object_fit(ObjectFit::Contain)
                    })),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_size(px(SMALL))
                    .child(words(("name", end as usize), name).text_color(colors.quiet))
                    .child(words(("time", end as usize), clock(at))),
            )
    }

    fn handle(
        &self,
        video: &Opened,
        end: End,
        colors: Colors,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let name = match end {
            End::Start => "Start of the video",
            End::Stop => "End of the video",
        };
        let seconds = |time: Time| time as f64 / SECOND as f64;
        let places = video.places(end);
        let step = |x| {
            cx.listener(move |this: &mut Self, _: &_, _, cx| {
                let nudge = Nudge {
                    x,
                    y: 0,
                    resize: false,
                };
                this.step(end, nudge, cx);
            })
        };
        let (more, less) = (step(1), step(-1));
        div()
            .id(name)
            .debug_selector(|| name.into())
            .role(Role::Slider)
            .aria_label(name)
            .aria_numeric_value(seconds(video.at(end)))
            .aria_min_numeric_value(seconds(places.first().copied().unwrap_or(0)))
            .aria_max_numeric_value(seconds(places.last().copied().unwrap_or(0)))
            .aria_value(clock(video.at(end)))
            .on_a11y_action(AccessibleAction::Increment, move |_, window, cx| {
                more(&(), window, cx);
            })
            .on_a11y_action(AccessibleAction::Decrement, move |_, window, cx| {
                less(&(), window, cx);
            })
            .track_focus(&self.focus[end as usize])
            .key_context(HANDLE)
            .on_action(cx.listener(move |this, nudge: &Nudge, _, cx| this.step(end, *nudge, cx)))
            .absolute()
            .top_0()
            .bottom_0()
            .w(px(GRIP))
            .left(relative(share(video.at(end), video.length())))
            .map(|handle| match end {
                End::Start => handle.ml(px(-GRIP)).rounded_l(px(INNER_CORNER)),
                End::Stop => handle.rounded_r(px(INNER_CORNER)),
            })
            .flex()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .bg(colors.accent)
            .border_2()
            .border_color(colors.accent)
            .focus_visible(|style| style.border_color(colors.text))
            .child(
                div()
                    .w(px(2.0))
                    .h(px(16.0))
                    .rounded_full()
                    .bg(colors.on_accent),
            )
    }

    fn strip(&self, video: &Opened, colors: Colors, cx: &mut Context<Self>) -> Div {
        let (left, right) = (
            share(video.from, video.length()),
            1.0 - share(video.to, video.length()),
        );
        let away = || {
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .bg(colors.window.opacity(0.7))
        };
        let this = cx.entity();
        let place = self.strip.clone();
        div()
            .flex_none()
            .h(px(STRIP))
            .px(px(GRIP))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::grab))
            .child(
                div()
                    .relative()
                    .size_full()
                    .child(
                        canvas(
                            move |bounds, _, _| place.set(bounds),
                            move |_, (), window, _| listen(&this, window),
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .overflow_hidden()
                            .bg(colors.control)
                            .children(video.small.iter().map(|image| {
                                div()
                                    .w(relative(1.0 / SMALL_ONES as f32))
                                    .h_full()
                                    .flex_none()
                                    .child(
                                        img(image.clone()).size_full().object_fit(ObjectFit::Cover),
                                    )
                            })),
                    )
                    .child(away().left_0().w(relative(left)))
                    .child(away().right_0().w(relative(right)))
                    .child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(relative(left))
                            .right(relative(right))
                            .border_y_2()
                            .border_color(colors.accent),
                    )
                    .child(self.handle(video, End::Start, colors, cx))
                    .child(self.handle(video, End::Stop, colors, cx)),
            )
    }

    fn bottom(&self, colors: Colors, cx: &mut Context<Self>) -> Div {
        let text: SharedString = match (&self.saved, &self.video) {
            _ if self.gif.is_some() => {
                let done = self.gif.unwrap_or_default() * 100.0;
                format!("Making the GIF: {done:.0}%").into()
            }
            (Some((_, name)), _) => format!("Saved as {name}").into(),
            (None, Some(video)) if video.is_cut() => format!(
                "{} stays. The old file is kept.",
                clock(video.to - video.from)
            )
            .into(),
            (None, Some(_)) => {
                "Drag a handle, or use the arrow keys. The start moves in steps.".into()
            }
            (None, None) => "".into(),
        };
        let save = main_button("save", "Save as New Video", colors)
            .px(px(16.0))
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        let gif = if self.gif.is_some() {
            button("stop", "Stop", colors).on_click(cx.listener(|this, _, _, cx| {
                this.gif = None;
                cx.notify();
            }))
        } else {
            let gif = button("gif", "Save as GIF", colors)
                .on_click(cx.listener(|this, _, _, cx| this.make_gif(cx)));
            dimmed(gif, !self.can_make_gif())
        };
        div()
            .flex_none()
            .px(px(16.0))
            .py(px(12.0))
            .border_t_1()
            .border_color(colors.line)
            .children(self.problem.clone().map(|problem| alert(problem, colors)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(
                        words("hint", text)
                            .min_w_0()
                            .truncate()
                            .text_size(px(SMALL))
                            .text_color(colors.quiet),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .gap(px(8.0))
                            .child(gif.px(px(16.0)))
                            .child(dimmed(save, !self.can_save())),
                    ),
            )
    }
}

/// Follows a handle even outside the window.
fn listen(this: &Entity<TrimWindow>, window: &mut Window) {
    let view = this.downgrade();
    window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
        if phase.bubble() {
            let _ = view.update(cx, |this, cx| {
                // The button may have been let go where this window could not see it.
                if event.pressed_button.is_none() {
                    this.drag = None;
                }
                this.pull(event.position.x, cx);
            });
        }
    });
    let view = this.downgrade();
    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
        if phase.bubble() {
            let _ = view.update(cx, |this, _| this.drag = None);
        }
    });
}

fn share(at: Time, length: Time) -> f32 {
    (at as f64 / length as f64).clamp(0.0, 1.0) as f32
}

/// Minutes, seconds and tenths.
fn clock(time: Time) -> String {
    let tenths = (time.max(0) + SECOND / 20) / (SECOND / 10);
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

fn name_of(path: &Path) -> SharedString {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned().into()
}

impl Render for TrimWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(windows)]
        crate::platform::graphics::tidy_soon();
        let colors = Colors::of(window);
        // On a Mac, its three buttons are on the left.
        let left = if cfg!(target_os = "macos") {
            88.0
        } else {
            16.0
        };
        let name = match &self.video {
            Some(video) => format!("Edit {}", name_of(&video.path)),
            None => "Edit Recording".into(),
        };
        let bar = title_bar()
            .h(px(BAR))
            .pl(px(left))
            .pr(px(16.0 + window_buttons_width(window, cx)))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(name),
            );
        let mut middle = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(16.0))
            .px(px(16.0))
            .pb(px(16.0));
        if let Some(video) = &self.video {
            middle = middle
                .child(match &video.no_pictures {
                    Some(reason) => div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(words("no pictures", reason.clone()).text_color(colors.quiet)),
                    None => div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .gap(px(16.0))
                        .child(Self::large(video, End::Start, colors))
                        .child(Self::large(video, End::Stop, colors)),
                })
                .child(self.strip(video, colors, cx));
        }
        let page = root(colors)
            .key_context(TRIM)
            .on_action(cx.listener(|this, _: &CloseWindow, window, cx| {
                if this.may_close(cx) {
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(|this, _: &Save, _, cx| this.save(cx)))
            .child(
                frame::round(div(), window, true, true)
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(colors.list)
                    .child(bar)
                    .child(middle)
                    .child(self.bottom(colors, cx)),
            )
            .children(window_buttons(colors, window, cx));
        frame::around(page, colors, window)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, size};

    use ::gif as gif_file;

    use super::*;
    use crate::ui::{
        keys::bind,
        stand_in::{self, StandIn, check_controls, keys},
    };

    const TENTH: Time = SECOND / 10;
    /// Three seconds with ten pictures each. It can begin at each full second.
    const SAMPLE: &str = "tests/samples/brighter.mp4";

    type Opened<'a> = (Entity<TrimWindow>, Rc<StandIn>, &'a mut VisualTestContext);

    fn open<'a>(name: &str, cx: &'a mut TestAppContext) -> Opened<'a> {
        cx.update(bind);
        let outside = StandIn::new();
        let path = outside.folder.path().join(name);
        fs::copy(SAMPLE, &path).unwrap();
        let shared: Shared = outside.clone();
        let (view, cx) = cx.add_window_view(|window, cx| TrimWindow::new(shared, window, cx));
        cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
        view.update(cx, |view, cx| view.hear(ToWindow::Open(path), cx));
        cx.run_until_parked();
        (view, outside, cx)
    }

    /// The two places in tenths of a second, and the times of the two pictures.
    fn state(view: &Entity<TrimWindow>, cx: &mut VisualTestContext) -> ([Time; 2], [Time; 2]) {
        view.read_with(cx, |view, _| {
            let video = view.video.as_ref().unwrap();
            let shown = |at: usize| video.large[at].as_ref().map_or(-1, |(at, _)| at / TENTH);
            ([video.from / TENTH, video.to / TENTH], [shown(0), shown(1)])
        })
    }

    #[gpui::test]
    fn keys_move_the_ends(cx: &mut TestAppContext) {
        let (view, _, cx) = open("a.mp4", cx);
        assert_eq!(state(&view, cx), ([0, 30], [0, 29]));
        view.read_with(cx, |view, _| {
            assert_eq!(view.video.as_ref().unwrap().small.len(), SMALL_ONES);
        });
        // The start is what the keyboard moves first.
        keys(cx, "right");
        assert_eq!(state(&view, cx), ([10, 30], [10, 29]));
        keys(cx, "end");
        assert_eq!(state(&view, cx), ([20, 30], [20, 29]));
        keys(cx, "right left");
        assert_eq!(state(&view, cx), ([10, 30], [10, 29]));
        keys(cx, "tab left left");
        let ([_, end], _) = state(&view, cx);
        let ends = Movie::read(&mut File::open(SAMPLE).unwrap()).unwrap();
        let ends: Vec<Time> = ends.ends().iter().map(|at| at / TENTH).collect();
        assert_eq!(end, ends[ends.len() - 3]);
        // It never passes the start.
        keys(cx, "home");
        let ([start, end], _) = state(&view, cx);
        let first = *ends.iter().find(|end| **end > 10).unwrap();
        assert_eq!((start, end), (10, first));
        keys(cx, "shift-right");
        let ([_, later], _) = state(&view, cx);
        assert_eq!(Some(&later), ends.iter().find(|at| **at >= end + 10));
    }

    #[gpui::test]
    fn the_mouse_moves_the_nearer_handle(cx: &mut TestAppContext) {
        let (view, _, cx) = open("a.mp4", cx);
        let strip = view.read_with(cx, |view, _| view.strip.get());
        let at = |tenth: f32| {
            let across = strip.size.width * (tenth / 30.0);
            point(strip.left() + across, strip.center().y)
        };
        let none = Modifiers::default();
        // On the handle itself, which lies before the strip. Nothing jumps.
        let grip = at(0.0) - point(px(5.0), px(0.0));
        cx.simulate_mouse_down(grip, MouseButton::Left, none);
        assert_eq!(state(&view, cx).0, [0, 30]);
        cx.simulate_mouse_move(at(11.0), MouseButton::Left, none);
        assert_eq!(state(&view, cx).0, [10, 30]);
        // Far away from the strip it still follows, as far as it can.
        cx.simulate_mouse_move(point(px(5000.0), px(1.0)), MouseButton::Left, none);
        assert_eq!(state(&view, cx).0, [20, 30]);
        cx.simulate_mouse_up(at(11.0), MouseButton::Left, none);
        cx.simulate_mouse_move(at(1.0), None, none);
        assert_eq!(state(&view, cx).0, [20, 30]);
        // A press on the strip takes the nearer one there.
        cx.simulate_click(at(27.0), none);
        let ([_, end], _) = state(&view, cx);
        assert!((26..29).contains(&end), "{end}");
    }

    #[gpui::test]
    fn a_new_file_is_saved_next_to_the_old_one(cx: &mut TestAppContext) {
        let (view, outside, cx) = open("My day.mp4", cx);
        let old = fs::read(SAMPLE).unwrap();
        // There is nothing to save yet.
        keys(cx, "cmd-s");
        assert!(outside.sent.borrow().is_empty());
        for (key, name) in [
            ("right", "My day trimmed.mp4"),
            ("right", "My day trimmed 2.mp4"),
        ] {
            keys(cx, key);
            keys(cx, "cmd-s cmd-s");
            cx.run_until_parked();
            let new = outside.folder.path().join(name);
            let sent = outside.sent.take();
            assert_eq!(sent, [FromWindow::Trimmed(new.clone())]);
            let movie = Movie::read(&mut File::open(new).unwrap()).unwrap();
            let start = state(&view, cx).0[0];
            assert_eq!(movie.ends().last().unwrap() / TENTH, 30 - start);
            view.read_with(cx, |view, _| {
                assert_eq!(view.saved, Some((Kind::Video, name.into())))
            });
        }
        let path = outside.folder.path().join("My day.mp4");
        assert_eq!(fs::read(&path).unwrap(), old);
        // Now the video is gone.
        fs::remove_file(path).unwrap();
        keys(cx, "left cmd-s");
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(view.problem.is_some() && view.saved.is_none() && !view.is_saving);
        });
        assert!(outside.sent.borrow().is_empty());
    }

    #[gpui::test]
    fn the_window_waits_for_the_file(cx: &mut TestAppContext) {
        let (view, _, cx) = open("a.mp4", cx);
        view.update(cx, |view, _| (view.is_saving, view.gif) = (true, Some(0.5)));
        keys(cx, "escape");
        assert_eq!(cx.windows().len(), 1);
        view.update(cx, |view, cx| {
            assert!(view.closes && view.gif.is_none());
            view.finish(Kind::Video, Err("it is only a test".into()), cx);
            assert!(!view.closes && view.problem.is_some());
        });
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    fn press(cx: &mut VisualTestContext, name: &'static str) {
        let at = cx.debug_bounds(name).unwrap().center();
        cx.simulate_click(at, Modifiers::default());
    }

    #[gpui::test]
    fn a_gif_has_the_part_that_stays(cx: &mut TestAppContext) {
        let (view, outside, cx) = open("My day.mp4", cx);
        keys(cx, "right");
        press(cx, "Save as GIF");
        cx.run_until_parked();
        let new = outside.folder.path().join("My day.gif");
        assert_eq!(outside.sent.take(), [FromWindow::Trimmed(new.clone())]);
        let mut options = gif_file::DecodeOptions::new();
        options.set_color_output(gif_file::ColorOutput::RGBA);
        let mut played = options.read_info(File::open(&new).unwrap()).unwrap();
        // The pictures of the stand-in differ too little to be all there.
        let (mut length, mut last) = (0, 0);
        while let Some(frame) = played.read_next_frame().unwrap() {
            length += frame.delay;
            if last == 0 {
                assert_eq!(frame.buffer[0], 10);
            }
            last = frame.buffer[0];
        }
        assert_eq!(length, 200);
        assert!(last > 20);
        // The video itself can still be saved, and the same GIF not again.
        view.read_with(cx, |view, _| {
            assert!(!view.can_make_gif() && view.can_save() && view.gif.is_none());
        });
        keys(cx, "cmd-s");
        cx.run_until_parked();
        assert_eq!(outside.sent.borrow().len(), 1);
    }

    #[gpui::test]
    fn the_keyboard_works_while_buttons_change(cx: &mut TestAppContext) {
        let (view, outside, cx) = open("a.mp4", cx);
        // This button is another one while it works.
        keys(cx, "tab tab");
        stand_in::press(cx, "enter");
        assert!(outside.folder.path().join("a.gif").exists());
        keys(cx, "right");
        assert_eq!(state(&view, cx).0, [10, 30]);
        keys(cx, "tab tab");
        stand_in::press(cx, "enter");
        keys(cx, "escape");
        assert!(cx.windows().is_empty());
    }

    #[gpui::test]
    fn making_a_gif_can_be_stopped(cx: &mut TestAppContext) {
        let (view, outside, cx) = open("a.mp4", cx);
        view.update(cx, |view, cx| {
            view.make_gif(cx);
            assert!(!view.can_save() && !view.can_make_gif());
            view.gif = None;
        });
        cx.run_until_parked();
        assert!(!outside.folder.path().join("a.gif").exists());
        view.read_with(cx, |view, _| {
            assert!(view.can_make_gif() && view.problem.is_none() && view.saved.is_none());
        });
    }

    #[gpui::test]
    fn it_works_without_pictures(cx: &mut TestAppContext) {
        let (view, outside, cx) = open("dark.mp4", cx);
        assert!(cx.debug_bounds("text: There is no decoder.").is_some());
        keys(cx, "right cmd-s");
        cx.run_until_parked();
        assert_eq!(outside.sent.borrow().len(), 1);
        assert_eq!(state(&view, cx), ([10, 30], [-1, -1]));
        view.read_with(cx, |view, _| assert!(!view.can_make_gif()));
    }

    #[gpui::test]
    fn other_files_are_refused(cx: &mut TestAppContext) {
        let (view, outside, cx) = open("a.mp4", cx);
        let odd = outside.folder.path().join("b.mp4");
        fs::write(&odd, b"not a video").unwrap();
        let (view, cx) = {
            drop(view);
            let shared: Shared = outside.clone();
            cx.add_window_view(|window, cx| TrimWindow::new(shared, window, cx))
        };
        view.update(cx, |view, cx| view.hear(ToWindow::Open(odd), cx));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(view.video.is_none() && view.problem.is_some());
        });
    }

    #[gpui::test]
    fn controls_have_names_and_tab_reaches_them(cx: &mut TestAppContext) {
        let (_, _, cx) = open("a.mp4", cx);
        check_controls(cx, 1);
    }

    #[test]
    fn times_are_readable() {
        for (tenths, text) in [(0, "0:00.0"), (72, "0:07.2"), (6011, "10:01.1")] {
            assert_eq!(clock(tenths * TENTH), text);
        }
    }
}
