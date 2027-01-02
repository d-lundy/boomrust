//! Records a moving picture like a person, and looks at the video afterwards with ffmpeg, a program
//! that boomrust itself does not use.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use boomrust::core::{recording, selection::PointRect, trim::Movie};

use super::*;

#[path = "frame.rs"]
mod frame;
#[path = "../recording_frame/trim.rs"]
mod trim;

/// Where the moving picture is, and what gets recorded: a part in the middle of it.
const PLACE: (i16, i16, u16, u16) = (200, 120, 640, 400);
const FROM: (i16, i16) = (240, 160);
const TO: (i16, i16) = (760, 471);
const SIZE: (usize, usize) = (520, 312);
/// The colors of its four quarters.
const COLORS: [[u8; 3]; 4] = [[200, 40, 40], [40, 170, 60], [40, 70, 200], [128; 3]];

/// A window in front of everything, in which a white bar moves to the right.
struct Moving {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Moving {
    /// Returns when it is on the screen, which can take a second on a slow computer.
    fn start() -> Self {
        let (shown, is_shown) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let is_over = stop.clone();
        let thread = std::thread::spawn(move || {
            let x11 = X11::connect().unwrap();
            let (left, top, width, height) = PLACE;
            let area = PointRect {
                x: left.into(),
                y: top.into(),
                width: width.into(),
                height: height.into(),
            };
            let mut board = Board::new(&x11, area, true, EventMask::NO_EVENT).unwrap();
            hide_pointer(&x11, board.window);
            x11.connection.map_window(board.window).unwrap();
            let start = Instant::now();
            while !is_over.load(Ordering::Relaxed) {
                // 300 pixels a second.
                let bar = (start.elapsed().as_millis() * 3 / 10) as usize % usize::from(width);
                let (across, down) = (usize::from(width), usize::from(height));
                let frame = board.frame();
                for (n, pixel) in frame.pixels.iter_mut().enumerate() {
                    let (x, y) = (n % across, n / across);
                    let quarter = usize::from(x >= across / 2) + 2 * usize::from(y >= down / 2);
                    let is_bar = x.abs_diff(bar) < 8;
                    let [r, g, b] = if is_bar { [255; 3] } else { COLORS[quarter] };
                    *pixel = u32::from_be_bytes([255, r, g, b]);
                }
                let all = frame.area();
                board.show(&x11, &[all]).unwrap();
                x11.finish().unwrap();
                let _ = shown.send(());
                sleep(Duration::from_millis(15));
            }
            let _ = x11.connection.destroy_window(board.window);
            let _ = x11.finish();
        });
        is_shown.recv().unwrap();
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Moving {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn output(program: &str, arguments: &[&str], file: &Path) -> Vec<u8> {
    let mut command = Command::new(program);
    let output = command
        .args(["-v", "error"])
        .args(arguments)
        .arg(file)
        .output();
    let output = output.unwrap_or_else(|error| panic!("{program}: {error}"));
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success() && said.is_empty(),
        "{program}: {said}"
    );
    output.stdout
}

/// What ffprobe says about the first stream of this kind.
fn look(file: &Path, stream: &str, value: &str) -> String {
    let show = format!("stream={value}");
    let arguments = [
        "-select_streams",
        stream,
        "-show_entries",
        &show,
        "-of",
        "csv=p=0",
    ];
    let text = String::from_utf8(output("ffprobe", &arguments, file)).unwrap();
    text.trim().trim_end_matches(',').to_owned()
}

/// Every picture of the video, as red, green and blue. Fails if one can't be played.
fn frames(file: &Path, size: (usize, usize)) -> Vec<Vec<u8>> {
    let mut command = Command::new("ffmpeg");
    let command = command.args(["-v", "error", "-xerror", "-i"]).arg(file);
    let command = command.args(["-map", "0:v", "-fps_mode", "passthrough"]);
    let output = command
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && said.is_empty(), "{said}");
    let size = size.0 * size.1 * 3;
    assert_eq!(output.stdout.len() % size, 0);
    output.stdout.chunks(size).map(<[u8]>::to_vec).collect()
}

/// Checks a video that shows the moving picture. Returns its length in seconds.
fn check_video(file: &Path) -> f64 {
    assert_eq!(look(file, "v:0", "codec_name"), "h264");
    let size = format!("{},{}", SIZE.0, SIZE.1);
    assert_eq!(look(file, "v:0", "width,height"), size);
    assert_eq!(look(file, "v:0", "avg_frame_rate"), "30/1");
    let length: f64 = look(file, "v:0", "duration").parse().unwrap();
    let frames = frames(file, SIZE);
    let expected = length * 30.0;
    assert!(
        (frames.len() as f64 - expected).abs() <= 1.0,
        "{} frames in {length} s",
        frames.len()
    );
    length
}

/// Checks the colors and that the bar moves. The first and the last moments may show something else.
fn check_movement(file: &Path) {
    let frames = frames(file, SIZE);
    let middle = &frames[frames.len() * 2 / 5..frames.len() * 3 / 4];
    let at = |frame: &[u8], x: usize, y: usize| {
        let n = (y * SIZE.0 + x) * 3;
        [frame[n], frame[n + 1], frame[n + 2]]
    };
    let mut bars = Vec::new();
    let mut furthest = 0;
    for frame in middle {
        let bar: Vec<_> = (0..SIZE.0)
            .filter(|x| at(frame, *x, 20).iter().all(|part| *part > 225))
            .collect();
        let bar = bar.first().copied();
        bars.push(bar);
        for (x, y, color) in [
            (100, 60, COLORS[0]),
            (420, 60, COLORS[1]),
            (100, 260, COLORS[2]),
            (420, 260, COLORS[3]),
        ] {
            if bar.is_none_or(|bar| (bar + 8).abs_diff(x) > 30) {
                for (seen, real) in at(frame, x, y).into_iter().zip(color) {
                    furthest = furthest.max(seen.abs_diff(real));
                }
            }
        }
    }
    assert!(furthest <= 6, "a color is wrong by {furthest} of 255");
    let changes = bars.windows(2).filter(|two| two[0] != two[1]).count();
    let part = changes * 100 / bars.len().max(1);
    println!("video: colors differ by up to {furthest} of 255, and {part}% of the frames are new");
    // A runner that also draws the desktop with its processor is slow.
    let least = if has_wayland() { 20 } else { 70 };
    assert!(part >= least, "it hardly moves: {bars:?}");
}

pub fn is_kde() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|name| name == "KDE")
}

pub fn is_kde_5() -> bool {
    is_kde() && std::env::var("KDE_SESSION_VERSION").is_ok_and(|version| version == "5")
}

/// Selects the moving picture and presses the key for recording.
fn begin(desktop: &Desktop, program: &Program) {
    start_capture(desktop, program);
    desktop.drag(FROM, TO);
    sleep(Duration::from_millis(100));
    desktop.keys(&[CONTROL, R]);
    if super::drawing::problem_now().is_none() {
        wait_until("the bar", || program.helper("--window record").is_some());
        sleep(Duration::from_secs(2));
        desktop.keep("7-bar");
        assert!(program.helper("--record").is_none(), "it waits");
        desktop.keys(&[super::ENTER]);
    }
    wait_until("the recorder", || program.helper("--record").is_some());
    static IS_ALLOWED: AtomicBool = AtomicBool::new(false);
    if (is_slow_to_look() || is_kde()) && !IS_ALLOWED.swap(true, Ordering::Relaxed) {
        allow(desktop);
    }
}

/// The desktop asks which display to show. The next time it must not ask again.
fn allow(desktop: &Desktop) {
    sleep(Duration::from_secs(1));
    wait_until("the question of the desktop", || !desktop.is_free());
    sleep(Duration::from_secs(2));
    desktop.keep("7-question");
    if is_kde_5() {
        // The first picture is a new display. The second is this one, and then the button says yes.
        desktop.click((756, 370));
        sleep(Duration::from_millis(500));
        desktop.click((757, 646));
    } else if is_kde() {
        // The picture of the display is the answer.
        desktop.click((460, 245));
    } else {
        click_blue(desktop);
    }
    desktop.move_to((60, 700));
    sleep(Duration::from_secs(1));
    desktop.keep("8-answered");
}

fn is_running(folder: &Path) -> bool {
    std::fs::metadata(folder.join("recording.mp4")).is_ok()
}

/// What the shortcut does.
fn stop(program: &Program) {
    program.run(&["capture"]);
}

fn wait_for_end(program: &Program) {
    wait_until("the end of the recorder", || {
        program.helper("--record").is_none()
    });
    // It may tell something first, and nobody here takes messages.
    wait_until("the video to go to its place", || {
        !is_running(program.folder.path())
    });
    sleep(Duration::from_millis(200));
}

fn videos(program: &Program) -> Vec<PathBuf> {
    let mut saved = program.saved();
    saved.retain(|path| path.extension().is_some_and(|name| name == "mp4"));
    saved
}

/// Takes the video that has just been saved.
fn take_video(program: &Program) -> PathBuf {
    let mut videos = videos(program).into_iter();
    let video = videos.next().expect("a video is saved");
    assert!(videos.next().is_none(), "only one");
    let taken = program.folder.path().join("taken.mp4");
    std::fs::rename(video, &taken).unwrap();
    assert!(!is_running(program.folder.path()), "nothing is left behind");
    taken
}

/// Records for some seconds, and stops with the shortcut.
fn record(desktop: &Desktop, program: &Program, seconds: u64) -> PathBuf {
    begin(desktop, program);
    let moving = Moving::start();
    wait_until("the recording", || is_running(program.folder.path()));
    sleep(Duration::from_secs(seconds));
    desktop.keep("7-recording");
    if let Some(id) = program.helper("--record") {
        tell_memory("recorder", id);
    }
    tell_memory("tray while recording", program.child.id());
    let maps = std::fs::read_to_string(format!("/proc/{}/maps", program.child.id())).unwrap();
    assert!(!maps.contains("libgst"), "the tray must not load GStreamer");
    if has_shortcut() {
        desktop.keys(&[CONTROL, SHIFT, X]);
    } else {
        stop(program);
    }
    wait_for_end(program);
    drop(moving);
    wait_until("the free screen", || desktop.is_free());
    take_video(program)
}

/// Without GStreamer's parts, the user hears what to install.
fn without_encoder(program: &Program) {
    let order = "silent DP-1 0 0 true 1280 800 0 0 100 100";
    let file = program.folder.path().join("none.mp4");
    let mut recorder = Command::new(super::program())
        .args(["--record", order])
        .arg(&file)
        .env("GST_PLUGIN_SYSTEM_PATH_1_0", "/none")
        .env("GST_REGISTRY_1_0", program.folder.path().join("registry"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // The end of its input would stop it.
    let input = recorder.stdin.take();
    let said = String::from_utf8(recorder.wait_with_output().unwrap().stdout).unwrap();
    drop(input);
    assert!(
        said.contains("sudo apt install gstreamer1.0-"),
        "it said: {said}"
    );
    assert!(
        said.contains("gstreamer1.0-plugins-ugly"),
        "it said: {said}"
    );
    assert!(!file.exists());
    println!("ok: without an encoder, it says what to install");
}

/// Stops while the disk still has room for the end of the file.
fn full_disk(desktop: &Desktop, folder: &str) {
    let program = Program::start_in(Path::new(folder));
    wait_until("the program", || {
        program.folder.path().join("requests").exists()
    });
    sleep(Duration::from_millis(500));
    begin(desktop, &program);
    let moving = Moving::start();
    wait_until("the recording", || is_running(program.folder.path()));
    sleep(Duration::from_secs(2));
    let filler = program.folder.path().join("filler");
    std::fs::write(&filler, vec![1; 40 << 20]).unwrap();
    wait_for_end(&program);
    drop(moving);
    let video = take_video(&program);
    let length = check_video(&video);
    assert!(length > 1.0);
    println!("ok: before the disk is full, it stops, and {length:.1} s can be played");

    wait_until("the free screen", || desktop.is_free());
    start_capture(desktop, &program);
    desktop.drag(FROM, TO);
    desktop.keys(&[CONTROL, R]);
    sleep(Duration::from_secs(2));
    assert!(program.helper("--record").is_none());
    assert!(!is_running(program.folder.path()));
    assert!(program.saved().is_empty());
    println!("ok: on a full disk, it does not begin");
}

/// Opens the window, moves the start one step with the keyboard, and saves.
fn trim_like_a_person(desktop: &Desktop, program: &Program, video: &Path) {
    let new = video.with_file_name("taken trimmed.mp4");
    let before = std::fs::read(video).unwrap();
    program.run(&["trim", video.to_str().unwrap()]);
    wait_until("the window", || {
        program.helper("--window trim").is_some() && has_window(desktop)
    });
    sleep(Duration::from_secs(5));
    desktop.keep("8-trim");
    desktop.keys(&[RIGHT]);
    sleep(Duration::from_secs(1));
    desktop.keep("8-trim-later");
    desktop.keys(&[CONTROL, S]);
    wait_until("the trimmed video", || {
        std::fs::File::open(&new).is_ok_and(|mut file| Movie::read(&mut file).is_ok())
    });
    let movie = Movie::read(&mut std::fs::File::open(video).unwrap()).unwrap();
    let from = movie.starts()[1] as f64 / 1e9;
    let (old, cut) = (frames(video, SIZE), frames(&new, SIZE));
    let gone = old.len() - cut.len();
    assert!(
        (gone as f64 - from * 30.0).abs() < 2.0,
        "{gone} for {from} s"
    );
    assert!(old[gone..] == cut[..], "only the beginning is gone");
    assert_eq!(std::fs::read(video).unwrap(), before);
    // The other handle comes next, and then the button for a GIF.
    let picture = video.with_file_name("taken.gif");
    for key in [TAB, TAB, ENTER] {
        desktop.keys(&[key]);
    }
    let read = || {
        let mut played = gif::DecodeOptions::new()
            .read_info(std::fs::File::open(&picture).ok()?)
            .ok()?;
        let mut length = 0;
        while let Some(frame) = played.next_frame_info().ok()? {
            length += u32::from(frame.delay);
        }
        Some(f64::from(length) / 100.0)
    };
    // Its last bytes are written last.
    wait_until("the GIF", || read().is_some());
    let stays = cut.len() as f64 / 30.0;
    assert!((read().unwrap() - stays).abs() < 0.2, "{stays} s");
    std::fs::remove_file(&picture).unwrap();
    println!("ok: the window makes a GIF of what stays");
    desktop.keys(&[ESCAPE]);
    wait_until("the window to close", || {
        program.helper("--window trim").is_none()
    });
    wait_until("the end of the window", || desktop.is_free());
    std::fs::remove_file(new).unwrap();
    println!("ok: the window cuts off the first {from:.1} s and keeps the old video");
}

/// Draws a line before the recording and one while it runs.
fn drawing_is_recorded(desktop: &Desktop, program: &Program) {
    if has_wayland() && !wayland::has_layers() {
        return;
    }
    let _compositor = Compositor::start();
    start_drawing(desktop, program);
    desktop.drag((300, 250), (600, 250));
    wait_until("the line", || is_red(desktop, (450, 250)));
    begin(desktop, program);
    wait_until("the recording", || is_running(program.folder.path()));
    sleep(Duration::from_secs(2));
    desktop.drag((300, 350), (600, 350));
    wait_until("the second line", || is_red(desktop, (450, 350)));
    sleep(Duration::from_secs(2));
    stop(program);
    wait_for_end(program);
    program.run(&["draw"]);
    wait_for_end_of_drawing(desktop, program);
    let frames = frames(&take_video(program), SIZE);
    let is_drawn = |frame: &[u8], y: usize| {
        let n = ((y - 160) * SIZE.0 + 450 - 240) * 3;
        let mut parts = frame[n..n + 3].iter().zip(RED);
        parts.all(|(seen, real)| seen.abs_diff(real) < 12)
    };
    let (early, last) = (&frames[frames.len() / 5], &frames[frames.len() - 1]);
    assert!(is_drawn(early, 250) && !is_drawn(early, 350));
    assert!(is_drawn(last, 250) && is_drawn(last, 350));
    println!("ok: a recording shows what is drawn, before it and while it runs");
}

pub fn test(desktop: &Desktop, program: &mut Program) {
    without_encoder(program);
    if is_kde_5() {
        // Without a graphics card, KWin 5 agrees to everything, but sends no pictures.
        begin(desktop, program);
        wait_for_end(program);
        assert!(videos(program).is_empty());
        println!(
            "ok: the desktop asks, and without pictures from it nothing broken is left behind"
        );
        wait_until("the free screen", || desktop.is_free());
        return;
    }
    let start = Instant::now();
    let video = record(desktop, program, 4);
    let length = check_video(&video);
    // It begins a moment before the test sees the file.
    let most = start.elapsed().as_secs_f64();
    assert!(length > 3.5 && length < most, "{length} s of {most}");
    check_movement(&video);
    let (new, shorter) = trim::cut(&video);
    let (old, new) = (frames(&video, SIZE), frames(&new, SIZE));
    assert!((new.len() as f64 - shorter * 30.0).abs() < 1.5);
    let is_same = |all: &[Vec<u8>]| all == new;
    assert!(old.windows(new.len()).any(is_same), "every picture stays");
    println!("ok: trimmed to {shorter:.1} s, every picture is as before");
    trim_like_a_person(desktop, program, &video);
    let size = std::fs::metadata(&video).unwrap().len() / 1000;
    println!(
        "ok: records {}, {size} KB, and the shortcut stops it",
        recording::time_text(length as u64)
    );

    // A screen on which nothing moves sends no new pictures.
    begin(desktop, program);
    wait_until("the recording", || is_running(program.folder.path()));
    let start = Instant::now();
    sleep(Duration::from_secs(4));
    stop(program);
    wait_for_end(program);
    let most = start.elapsed().as_secs_f64() + 1.0;
    let length = check_video(&take_video(program));
    assert!(length > 3.0 && length < most, "{length} s of {most}");
    println!("ok: records {length:.1} s of a screen that stands still");
    wait_until("the free screen", || desktop.is_free());

    frame::test(desktop, program);
    drawing_is_recorded(desktop, program);

    // At once, before there is much.
    begin(desktop, program);
    stop(program);
    wait_for_end(program);
    assert!(!is_running(program.folder.path()));
    if !videos(program).is_empty() {
        let video = take_video(program);
        println!(
            "ok: stopped at once, {:.1} s can be played",
            check_video(&video)
        );
    } else {
        println!("ok: stopped at once, nothing is left behind");
    }
    wait_until("the free screen", || desktop.is_free());

    if std::env::var_os("BOOMRUST_SOUND").is_some() {
        let settings = SettingsFile::new(program.folder.path().join("settings.toml"));
        for switch in [Switch::RecordSound, Switch::RecordMicrophone] {
            settings.save(&Change::Switch(switch, true)).unwrap();
        }
        let video = record(desktop, program, 3);
        check_video(&video);
        let codec = look(&video, "a:0", "codec_name");
        let mut command = Command::new("ffmpeg");
        let command = command.args(["-i"]).arg(&video);
        let heard = command.args(["-af", "volumedetect", "-vn", "-f", "null", "-"]);
        let heard = String::from_utf8(heard.output().unwrap().stderr).unwrap();
        let loudest = heard.split("max_volume: ").nth(1).unwrap();
        let loudest: f64 = loudest.split(' ').next().unwrap().parse().unwrap();
        assert!(loudest > -30.0, "the tone is missing: {heard}");
        println!("ok: records the computer's sound as {codec}, {loudest} dB at most");
        for switch in [Switch::RecordSound, Switch::RecordMicrophone] {
            settings.save(&Change::Switch(switch, false)).unwrap();
        }
    }

    // The next start offers what was not saved.
    begin(desktop, program);
    wait_until("the recording", || is_running(program.folder.path()));
    sleep(Duration::from_secs(2));
    program.child.kill().unwrap();
    program.child.wait().unwrap();
    sleep(Duration::from_secs(2));
    program.child = Program::spawn(program.folder.path());
    sleep(Duration::from_secs(5));
    let length = check_video(&take_video(program));
    println!("ok: after a crash, the next start saves the {length:.1} s");

    if let Ok(folder) = std::env::var("BOOMRUST_SMALL_DISK") {
        // Only one copy can have the shortcut.
        program.child.kill().unwrap();
        program.child.wait().unwrap();
        full_disk(desktop, &folder);
        program.child = Program::spawn(program.folder.path());
        sleep(Duration::from_secs(2));
    }
}
