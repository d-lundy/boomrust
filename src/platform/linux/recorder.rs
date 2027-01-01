//! Records a part of a display to a file.
//!
//! The work happens in a process of its own, `boomrust --record`, so that the process with the icon
//! never loads GStreamer. Closing its input tells it to finish. GStreamer and the encoder are those
//! of the system. boomrust brings none.

use std::{
    fmt::Write as _,
    io::{BufReader, Read, Write},
    os::{fd::AsRawFd, unix::ffi::OsStrExt},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use super::{
    events::on_main_thread,
    gstreamer::{self, Edges, Pipeline},
    recording_frame::RecordingFrame,
    screencast::{self, Cast},
    system,
};
use crate::core::{files, message::read_line, selection::PixelRect};

/// What to record.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    /// The name of the display, without spaces.
    pub display: String,
    /// Its top left corner on the desktop.
    pub place: (f64, f64),
    /// Whether there is no other one.
    pub is_only: bool,
    /// The size of the picture in which the user selected something, and what.
    pub shown: (u32, u32),
    pub area: PixelRect,
}

impl Order {
    pub fn to_line(&self) -> String {
        let PixelRect {
            x,
            y,
            width,
            height,
        } = self.area;
        let ((left, top), (across, down)) = (self.place, self.shown);
        let (display, is_only) = (&self.display, self.is_only);
        format!("{display} {left} {top} {is_only} {across} {down} {x} {y} {width} {height}")
    }

    pub fn from_line(line: &str) -> Option<Self> {
        let parts: Vec<&str> = line.split(' ').collect();
        let [display, left, top, is_only, ref numbers @ ..] = parts[..] else {
            return None;
        };
        let place = |text: &str| text.parse().ok().filter(|place: &f64| place.is_finite());
        let numbers: Option<Vec<u32>> = numbers.iter().map(|text| text.parse().ok()).collect();
        let &[across, down, x, y, width, height] = numbers?.as_slice() else {
            return None;
        };
        let area = PixelRect {
            x,
            y,
            width,
            height,
        };
        let is_usable = !display.is_empty() && area.is_inside((across, down));
        is_usable.then_some(Self {
            display: display.into(),
            place: (place(left)?, place(top)?),
            is_only: is_only.parse().ok()?,
            shown: (across, down),
            area,
        })
    }

    /// The size of the video.
    pub fn size(&self) -> (u32, u32) {
        (even(self.area.width), even(self.area.height))
    }

    /// The selection in pictures of this size, which is another one if the desktop scales them.
    pub fn edges(&self, width: u32, height: u32) -> Edges {
        let cut = |from: u32, length: u32, shown: u32, all: u32| {
            let scale = f64::from(all) / f64::from(shown.max(1));
            let start = (f64::from(from) * scale).round() as u32;
            let start = start.min(all.saturating_sub(2));
            let length = (f64::from(length) * scale).round() as u32;
            let length = even(length).min(all.saturating_sub(start) & !1);
            (start, all.saturating_sub(start + length))
        };
        let (left, right) = cut(self.area.x, self.area.width, self.shown.0, width);
        let (top, bottom) = cut(self.area.y, self.area.height, self.shown.1, height);
        [left, top, right, bottom]
    }
}

/// H.264 videos have even sides.
fn even(side: u32) -> u32 {
    (side & !1).max(2)
}

// The tray's side of it

/// What happened to a recording. Arrives on the main thread.
pub enum News {
    /// The first frame was recorded.
    Started,
    /// The user decided against it when the desktop asked.
    Cancelled,
    /// The file is finished. If something went wrong, this says what.
    Ended(Option<String>),
}

/// The number is the one that `start` got.
type Tell = fn(u32, News);

/// Letting go of a recorder never leaves a recording running.
pub struct Recorder {
    input: Option<ChildStdin>,
}

impl Recorder {
    pub fn start(
        number: u32,
        order: &Order,
        sounds: Sounds,
        with_pointer: bool,
        path: &Path,
        tell: Tell,
    ) -> Result<Self, String> {
        let pointer = if with_pointer { "" } else { NO_POINTER };
        let mut child = Command::new(system::PROGRAM)
            .args([
                "--record",
                &format!("{pointer}{} {}", sounds.key(), order.to_line()),
            ])
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| files::reason(&error))?;
        let input = child.stdin.take();
        thread::spawn(move || {
            let end = listen(child, number, tell);
            on_main_thread(move || tell(number, end));
        });
        Ok(Self { input })
    }

    /// The recorder finishes the file, and then the news arrives that the recording ended.
    pub fn stop(&mut self) {
        self.input = None;
    }
}

fn listen(mut child: Child, number: u32, tell: Tell) -> News {
    let mut end = News::Ended(Some("The recorder stopped unexpectedly.".into()));
    if let Some(output) = child.stdout.take() {
        let mut output = BufReader::new(output);
        while let Some(line) = read_line(&mut output) {
            match line.split_once(' ').unwrap_or((&line, "")) {
                ("started", _) => on_main_thread(move || tell(number, News::Started)),
                ("cancelled", _) => end = News::Cancelled,
                ("ended", _) => end = News::Ended(None),
                ("failed", reason) => end = News::Ended(Some(reason.replace('\t', "\n"))),
                _ => {}
            }
        }
    }
    let _ = child.wait();
    end
}

/// What to record besides the pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sounds {
    pub computer: bool,
    pub microphone: bool,
}

impl Sounds {
    const ALL: [(Self, &str); 4] = [
        (Self::new(false, false), "silent"),
        (Self::new(true, false), "computer"),
        (Self::new(false, true), "microphone"),
        (Self::new(true, true), "both"),
    ];

    const fn new(computer: bool, microphone: bool) -> Self {
        Self {
            computer,
            microphone,
        }
    }

    fn key(self) -> &'static str {
        let mut all = Self::ALL.iter();
        all.find(|(sounds, _)| *sounds == self)
            .map_or("", |(_, key)| key)
    }

    fn from_key(key: &str) -> Option<Self> {
        let mut all = Self::ALL.iter();
        all.find(|(_, known)| *known == key)
            .map(|(sounds, _)| *sounds)
    }

    /// As the sound server calls them. It is PipeWire on most desktops, which understands this too.
    fn sources(self) -> impl Iterator<Item = &'static str> {
        let computer = self.computer.then_some("@DEFAULT_MONITOR@");
        let microphone = self.microphone.then_some("@DEFAULT_SOURCE@");
        computer.into_iter().chain(microphone)
    }
}

// The process of the recorder

/// At the beginning of an order.
const NO_POINTER: &str = "no-pointer ";

fn say(text: &str) {
    let mut output = std::io::stdout();
    let _ = writeln!(output, "{text}");
    let _ = output.flush();
}

/// Runs until its input ends.
pub fn run(line: &str, path: &str) -> bool {
    // When the user logs out, everything gets these. The input ends then too, and the video must be
    // finished.
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        // SAFETY: ignoring a signal runs no code.
        unsafe { libc::signal(signal, libc::SIG_IGN) };
    }
    let without = line.strip_prefix(NO_POINTER);
    let order = without
        .unwrap_or(line)
        .split_once(' ')
        .and_then(|(sounds, order)| Some((Sounds::from_key(sounds)?, Order::from_line(order)?)));
    let result = order
        .ok_or_else(|| "The recorder got a wrong order.".to_string())
        .and_then(|(sounds, order)| record(&order, sounds, without.is_none(), Path::new(path)));
    match &result {
        Ok(true) => say("ended"),
        Ok(false) => say("cancelled"),
        // One line, as everything here.
        Err(reason) => say(&format!("failed {}", reason.replace(['\r', '\n'], "\t"))),
    }
    result.is_ok()
}

/// Whether the tray wants the recording to end. Before it has begun, that ends the process.
#[derive(Clone, Default)]
struct Wish {
    is_stop: Arc<AtomicBool>,
    is_running: Arc<AtomicBool>,
}

impl Wish {
    fn listen() -> Self {
        let wish = Self::default();
        let there = wish.clone();
        thread::spawn(move || {
            let _ = std::io::stdin().lock().read_to_end(&mut Vec::new());
            there.is_stop.store(true, Ordering::SeqCst);
            // An answer from before works only once, and the new one is about to arrive.
            const SOON: Duration = Duration::from_secs(3);
            if screencast::has_answer() && !there.is_running.load(Ordering::SeqCst) {
                thread::sleep(SOON);
            }
            if !there.is_running.load(Ordering::SeqCst) {
                // The desktop may still be asking. Its dialog closes with the process.
                say("cancelled");
                std::process::exit(0);
            }
        });
        wish
    }
}

/// Returns false if the user decided against it.
fn record(order: &Order, sounds: Sounds, with_pointer: bool, path: &Path) -> Result<bool, String> {
    let wish = Wish::listen();
    let is_wayland = system::has_wayland();
    // Before the desktop asks anything, because without them its question would be for nothing.
    if let Some(reason) = what_is_missing(is_wayland) {
        return Err(reason);
    }
    has_room(path)?;
    let size = order.size();
    let encoder = working_encoder(size)?;
    let cast = if is_wayland {
        let Some(cast) = screencast::ask(&order.display, order.place, order.is_only, with_pointer)?
        else {
            return Ok(false);
        };
        Some(cast)
    } else {
        None
    };
    wish.is_running.store(true, Ordering::SeqCst);
    let mut pipeline = Pipeline::new(&description(
        order,
        size,
        cast.as_ref(),
        &encoder,
        sounds,
        with_pointer,
    ))?;
    pipeline.set(
        "file",
        "location",
        path.to_str().ok_or("The recording has no usable path.")?,
    );
    let clock = Instant::now();
    // In milliseconds of that clock. Zero means that there was no picture yet.
    let started = Arc::new(AtomicU64::new(0));
    let begins = started.clone();
    let edges = {
        let (order, is_whole) = (order.clone(), cast.is_some());
        // On X11, only the selection arrives.
        move |width, height| {
            if is_whole {
                order.edges(width, height)
            } else {
                [0; 4]
            }
        }
    };
    pipeline.watch("crop", edges, move || {
        begins.store(clock.elapsed().as_millis().max(1) as u64, Ordering::SeqCst);
        say("started");
    });
    pipeline.stamp("screen");
    pipeline.play();
    let result = until_the_end(&pipeline, &wish, order, path, || {
        let started = started.load(Ordering::SeqCst);
        let length = (clock.elapsed().as_millis() as u64).saturating_sub(started);
        (started != 0).then(|| Duration::from_millis(length))
    });
    drop(pipeline);
    drop(cast);
    result.map(|()| true)
}

/// Waits for a reason to stop, and then until the file is finished. `length` is that of the video,
/// and none before its first picture.
fn until_the_end(
    pipeline: &Pipeline,
    wish: &Wish,
    order: &Order,
    path: &Path,
    length: impl Fn() -> Option<Duration>,
) -> Result<(), String> {
    const LOOK: Duration = Duration::from_millis(100);
    // A video needs a few pictures.
    const SHORTEST: Duration = Duration::from_millis(300);
    const LONGEST_WAIT: Duration = Duration::from_secs(10);
    let begin = Instant::now();
    let mut problem = None;
    let mut ending: Option<Instant> = None;
    // It appears with the first picture. If the desktop can't show it, nothing tries again.
    let mut frame = None;
    let mut had_frame = false;
    loop {
        match pipeline.news(LOOK) {
            Some(gstreamer::News::Ended) => break,
            Some(gstreamer::News::Failed(reason)) => {
                problem.get_or_insert(reason);
                if ending.is_some() {
                    break;
                }
                // What is there may still become a video.
                pipeline.end();
                ending = Some(Instant::now());
            }
            None => {}
        }
        let is_stopped = wish.is_stop.load(Ordering::SeqCst) || screencast::has_ended();
        if is_stopped || ending.is_some() {
            frame = None;
        } else if !had_frame && length().is_some() {
            frame = RecordingFrame::show(order);
            had_frame = true;
        } else if frame.as_mut().is_some_and(|frame| !frame.is_right()) {
            frame = None;
        }
        if let Some(since) = ending {
            let longest = Duration::from_secs(if problem.is_some() { 5 } else { 15 });
            if since.elapsed() > longest {
                problem.get_or_insert("GStreamer did not finish the video.".into());
                break;
            }
            continue;
        }
        let length = length();
        if length.is_none() && begin.elapsed() > LONGEST_WAIT {
            // There is nothing to finish.
            return Err("The desktop sent no pictures.".into());
        }
        let room = has_room(path);
        if room.is_err() || is_stopped && length.is_some_and(|length| length > SHORTEST) {
            problem = room.err();
            pipeline.end();
            ending = Some(Instant::now());
        }
    }
    problem.map_or(Ok(()), Err)
}

/// Stops before the disk is full, because the list of the frames is written last.
fn has_room(path: &Path) -> Result<(), String> {
    const LEAST: u64 = 32 << 20;
    let folder = path.parent().unwrap_or(Path::new("/"));
    let Ok(folder) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else {
        return Ok(());
    };
    // SAFETY: plain numbers, which the call fills in. The path outlives it.
    let (result, room) = unsafe {
        let mut room: libc::statvfs = std::mem::zeroed();
        (libc::statvfs(folder.as_ptr(), &mut room), room)
    };
    #[allow(clippy::unnecessary_cast)] // Not the same type everywhere.
    if result == 0 && room.f_bavail as u64 * (room.f_frsize as u64) < LEAST {
        return Err("The disk is full.".into());
    }
    Ok(())
}

// What GStreamer has to do

/// A way to make H.264, best first. Those of graphics cards need the least power.
const ENCODERS: [(&str, &str); 5] = [
    ("vah264enc", "NV12"),
    ("vah264lpenc", "NV12"),
    ("nvh264enc", "NV12"),
    ("x264enc", "I420"),
    ("openh264enc", "I420"),
];

/// Ways to make sound. AAC plays everywhere, and Opus nearly everywhere.
const SOUND_ENCODERS: [&str; 5] = ["avenc_aac", "fdkaacenc", "voaacenc", "faac", "opusenc"];

const FRAMES: u32 = 30;
/// How many pictures there are until one that needs no other. A trimmed video can begin only there.
const KEY_EVERY: u32 = FRAMES;

/// From raw pictures to H.264.
fn encoding((width, height): (u32, u32), encoder: &str, format: &str) -> String {
    // A tenth of a bit for each pixel keeps small text sharp.
    let bits = u64::from(width) * u64::from(height) * u64::from(FRAMES) / 10;
    let kilobits = (bits / 1000).max(500);
    let how = match encoder {
        // The quality stays the same, and the size depends on how much moves.
        "x264enc" => format!(
            "x264enc pass=qual quantizer=20 bitrate={} speed-preset=veryfast bframes=0 \
             rc-lookahead=10 key-int-max={KEY_EVERY}",
            kilobits * 6
        ),
        "openh264enc" => format!(
            "openh264enc bitrate={} complexity=low gop-size={KEY_EVERY} ! h264parse",
            kilobits * 1000
        ),
        "nvh264enc" => format!("nvh264enc bitrate={kilobits} gop-size={KEY_EVERY} ! h264parse"),
        name => format!("{name} bitrate={kilobits} key-int-max={KEY_EVERY} ! h264parse"),
    };
    format!("video/x-raw,format={format},framerate={FRAMES}/1,colorimetry=bt709 ! {how}")
}

fn has_encoder(name: &str) -> bool {
    gstreamer::has(name) && (name == "x264enc" || gstreamer::has("h264parse"))
}

/// The first one that can encode pictures of this size here. Being installed is not enough: it may
/// need another graphics card.
fn working_encoder(size: (u32, u32)) -> Result<String, String> {
    let mut problem = None;
    for (name, format) in ENCODERS.iter().filter(|(name, _)| has_encoder(name)) {
        let encoding = encoding(size, name, format);
        match try_out(size, &encoding) {
            Ok(()) => {
                eprintln!("The encoder is {name}.");
                return Ok(encoding);
            }
            Err(reason) => problem = Some(reason),
        }
    }
    let reason = problem.unwrap_or_else(|| "There is none.".into());
    Err(format!("No encoder for H.264 works here. {reason}"))
}

fn try_out((width, height): (u32, u32), encoding: &str) -> Result<(), String> {
    let test = Pipeline::new(&format!(
        "videotestsrc num-buffers=3 ! video/x-raw,width={width},height={height} ! videoconvert \
         ! {encoding} ! fakesink"
    ))?;
    test.play();
    match test.news(Duration::from_secs(5)) {
        Some(gstreamer::News::Ended) => Ok(()),
        Some(gstreamer::News::Failed(reason)) => Err(reason),
        None => Err(test
            .news(Duration::ZERO)
            .map_or_else(|| "It did not answer.".into(), |news| format!("{news:?}"))),
    }
}

/// Where the pictures come from. On X11, that is only the selection, and on Wayland the whole display.
pub fn screen(
    order: &Order,
    (width, height): (u32, u32),
    cast: Option<&Cast>,
    with_pointer: bool,
) -> String {
    match cast {
        // Without news from the screen, the last picture comes again.
        Some(cast) => format!(
            "pipewiresrc name=screen fd={} path={} keepalive-time=100 ! video/x-raw",
            cast.remote.as_raw_fd(),
            cast.node
        ),
        None => {
            let left = order.place.0 as u32 + order.area.x;
            let top = order.place.1 as u32 + order.area.y;
            format!(
                "ximagesrc use-damage=false show-pointer={with_pointer} startx={left} \
                 starty={top} endx={} endy={} ! video/x-raw,framerate={FRAMES}/1",
                left + width - 1,
                top + height - 1
            )
        }
    }
}

/// Everything from the screen to the file, as GStreamer's own language describes it.
fn description(
    order: &Order,
    size: (u32, u32),
    cast: Option<&Cast>,
    encoding: &str,
    sounds: Sounds,
    with_pointer: bool,
) -> String {
    let mut all = screen(order, size, cast, with_pointer);
    // If the computer is too slow, pictures are left out instead of filling the memory.
    let _ = write!(
        all,
        " ! queue max-size-buffers=3 max-size-bytes=0 max-size-time=0 leaky=downstream \
         ! videocrop name=crop ! videoconvert ! videorate ! {encoding} ! queue ! mux. \
         mp4mux name=mux ! filesink name=file async=false"
    );
    let sources: Vec<_> = sounds.sources().collect();
    if let Some(encoder) = SOUND_ENCODERS.iter().find(|name| gstreamer::has(name))
        && !sources.is_empty()
    {
        let _ = write!(
            all,
            " audiomixer name=mix ! audioconvert ! audioresample ! {encoder} ! queue ! mux."
        );
        for source in sources {
            let _ = write!(
                all,
                " pulsesrc device={source} ! queue ! audioconvert ! audioresample \
                 ! audio/x-raw,rate=48000,channels=2 ! mix."
            );
        }
    }
    all
}

// What to install

/// A package with parts that a recording needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Package {
    Base,
    Good,
    Encoder,
    PipeWire,
}

impl Package {
    const ALL: [Self; 4] = [Self::Base, Self::Good, Self::Encoder, Self::PipeWire];

    fn is_there(self) -> bool {
        let has_all = |names: &[&str]| names.iter().all(|name| gstreamer::has(name));
        match self {
            Self::Base => has_all(&["videoconvert", "videorate", "audiomixer", "opusenc"]),
            Self::Good => has_all(&["ximagesrc", "videocrop", "mp4mux", "pulsesrc"]),
            Self::Encoder => ENCODERS.iter().any(|(name, _)| has_encoder(name)),
            Self::PipeWire => gstreamer::has("pipewiresrc"),
        }
    }
}

/// The families of distributions, with the command and the names of the packages in the order above.
const FAMILIES: [(&[&str], &str, [&str; 4]); 4] = [
    (
        &["debian", "ubuntu"],
        "sudo apt install",
        [
            "gstreamer1.0-plugins-base",
            "gstreamer1.0-plugins-good",
            "gstreamer1.0-plugins-ugly",
            "gstreamer1.0-pipewire",
        ],
    ),
    (
        &["fedora"],
        "sudo dnf install",
        [
            "gstreamer1-plugins-base",
            "gstreamer1-plugins-good",
            "gstreamer1-plugin-openh264 gstreamer1-plugins-bad-free",
            "pipewire-gstreamer",
        ],
    ),
    (
        &["arch"],
        "sudo pacman -S",
        [
            "gst-plugins-base",
            "gst-plugins-good",
            "gst-plugins-ugly",
            "gst-plugin-pipewire",
        ],
    ),
    (
        &["suse", "opensuse"],
        "sudo zypper install",
        [
            "gstreamer-plugins-base",
            "gstreamer-plugins-good",
            "gstreamer-plugin-openh264 gstreamer-plugins-bad",
            "gstreamer-plugin-pipewire",
        ],
    ),
];

fn what_is_missing(is_wayland: bool) -> Option<String> {
    missing_of(&Package::ALL, is_wayland)
}

/// As above, but for pictures without a video.
pub fn what_is_missing_to_look(is_wayland: bool) -> Option<String> {
    let parts = [Package::Base, Package::Good, Package::PipeWire];
    missing_of(&parts, is_wayland)
}

fn missing_of(packages: &[Package], is_wayland: bool) -> Option<String> {
    let missing: Vec<_> = packages
        .iter()
        .copied()
        .filter(|package| is_wayland || *package != Package::PipeWire)
        .filter(|package| !package.is_there())
        .collect();
    let system = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    (!missing.is_empty()).then(|| advice(&missing, &system))
}

fn advice(missing: &[Package], system: &str) -> String {
    let names = system
        .lines()
        .filter_map(|line| line.strip_prefix("ID=").or(line.strip_prefix("ID_LIKE=")))
        .flat_map(|names| names.trim_matches('"').split(' '));
    let names: Vec<_> = names.collect();
    let mut families = FAMILIES.iter();
    let family = families.find(|(known, ..)| known.iter().any(|name| names.contains(name)));
    let Some((_, command, packages)) = family else {
        let parts = missing.iter().map(|package| match package {
            Package::Base => "the \"base\" plug-ins",
            Package::Good => "the \"good\" plug-ins",
            Package::Encoder => "an encoder for H.264 (x264 or OpenH264)",
            Package::PipeWire => "the plug-in for PipeWire",
        });
        let parts: Vec<_> = parts.collect();
        return format!(
            "boomrust records with GStreamer, and parts of it are not installed: {}. Install \
             them, and try again.",
            parts.join(", ")
        );
    };
    let packages: Vec<_> = missing
        .iter()
        .map(|package| packages[*package as usize])
        .collect();
    format!(
        "boomrust records with GStreamer, and parts of it are not installed. Run this in a \
         terminal, and try again:\n{command} {}",
        packages.join(" ")
    )
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn order() -> Order {
        Order {
            display: "DP-1".into(),
            place: (-1706.5, 0.0),
            is_only: false,
            shown: (1280, 800),
            area: PixelRect {
                x: 101,
                y: 50,
                width: 301,
                height: 200,
            },
        }
    }

    proptest! {
        #[test]
        fn the_selection_stays_inside_pictures_of_any_size(
            width in 2u32..9000, height in 2u32..9000, x in 0u32..1279, y in 0u32..799,
        ) {
            let area = PixelRect { x, y, width: 1280 - x, height: 800 - y };
            let [left, top, right, bottom] = Order { area, ..order() }.edges(width, height);
            let size = (width - left - right, height - top - bottom);
            prop_assert!(size.0 >= 2 && size.1 >= 2 && size.0 % 2 == 0 && size.1 % 2 == 0);
        }

        #[test]
        fn any_line_is_read(line in ".{0,60}") {
            let _ = Order::from_line(&line);
        }
    }

    #[test]
    fn an_order_arrives_as_it_was_given() {
        assert_eq!(Order::from_line(&order().to_line()), Some(order()));
        for wrong in [
            "",
            "DP-1 0 0 true 10 10 0 0 11 10",
            "DP-1 0 0 maybe 10 10 0 0 5 5",
            "DP-1 NaN 0 true 10 10 0 0 5 5",
            "DP-1 0 0 true 10 10 0 0 5 5 6",
        ] {
            assert_eq!(Order::from_line(wrong), None, "{wrong}");
        }
        for (sounds, key) in Sounds::ALL {
            assert_eq!((sounds.key(), Sounds::from_key(key)), (key, Some(sounds)));
        }
    }

    #[test]
    fn the_selection_is_cut_out() {
        // As it was selected, but with even sides.
        assert_eq!(order().edges(1280, 800), [101, 50, 879, 550]);
        // The desktop gives larger pictures.
        assert_eq!(order().edges(2560, 1600), [202, 100, 1756, 1100]);
    }

    #[test]
    fn everybody_is_told_what_to_install() {
        let missing = [Package::Encoder, Package::PipeWire];
        let say = |system| advice(&missing, system);
        let ubuntu = say("NAME=\"Ubuntu\"\nID=ubuntu\nID_LIKE=debian\n");
        let packages = "gstreamer1.0-plugins-ugly gstreamer1.0-pipewire";
        assert!(ubuntu.ends_with(&format!("\nsudo apt install {packages}")));
        assert!(say("ID=linuxmint\nID_LIKE=\"ubuntu debian\"").contains(packages));
        assert!(say("ID=\"opensuse-tumbleweed\"\nID_LIKE=\"opensuse suse\"").contains("zypper"));
        assert!(say("ID=nixos").contains("an encoder for H.264"));
    }
}
