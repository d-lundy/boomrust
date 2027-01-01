//! The windows, drawn with GPUI. Each runs in a process of its own.

mod change;
mod check;
mod controls;
mod convert;
mod draw;
mod drop;
mod editor;
mod frame;
mod history;
pub(crate) mod icons;
mod keys;
mod main_window;
mod monitor;
mod motion;
mod outside;
mod page;
mod password;
mod permission_field;
mod ports;
#[cfg(any(target_os = "linux", test))]
mod question;
mod quick;
mod rename;
mod scene;
mod search_field;
mod settings;
mod shortcut_field;
mod snippets;
#[cfg(test)]
mod stand_in;
#[cfg(test)]
mod tests;
mod text_box;
mod tools;
mod trim;
mod welcome;

use std::{io::stdin, rc::Rc, sync::Arc};

use gpui::{
    AnyView, AnyWindowHandle, App, AsyncApp, Bounds, Context, PathPromptOptions, Pixels, QuitMode,
    RenderImage, Size, Task, TitlebarOptions, Window, WindowBounds, WindowHandle, WindowOptions,
    point, prelude::*, px, size,
};

use image::{Frame, RgbaImage};

use self::{
    change::ChangeWindow,
    check::CheckWindow,
    convert::ConvertWindow,
    editor::Editor,
    history::HistoryWindow,
    monitor::MonitorWindow,
    outside::{Computer, Shared},
    password::PasswordWindow,
    ports::PortsWindow,
    quick::QuickSearch,
    rename::RenameWindow,
    settings::SettingsWindow,
    snippets::SnippetsWindow,
    trim::TrimWindow,
    welcome::Welcome,
};
use crate::{
    core::{
        files,
        history::{Entry, Source},
        message::{self, ToWindow},
        picture::Picture,
        request::Request,
        vault::{Key, Part},
        words,
    },
    platform::{self, dialog},
};

/// Runs `boomrust --window <kind>` until its window closes.
pub fn run(kind: &str) {
    step("window: started");
    let kind = kind.to_owned();
    let app = gpui_platform::application();
    // No Dock icon, like the menu bar process. On Windows this would mean no windows at all.
    #[cfg(target_os = "macos")]
    let app = app.with_windowing(gpui::WindowingRequest::Headless);
    app.with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            keys::bind(cx);
            motion::follow_system(cx);
            #[cfg(target_os = "linux")]
            cx.set_prompt_builder(question::ask);
            #[cfg(windows)]
            platform::keyboard::watch(platform::main_thread());
            // The user started boomrust, but the system found only this window. Pass it on. GPUI
            // tells about this only while no window is open.
            platform::delegate::when_opened_again(platform::main_thread(), || {
                std::thread::spawn(|| platform::requests::send(&Request::Home));
            });
            let outside: Shared = Rc::new(Computer);
            match kind.as_str() {
                "editor" => {
                    // This process starts before the user has decided, so the picture may
                    // never come.
                    let picture = cx
                        .background_executor()
                        .spawn(async { message::read_picture(&mut stdin().lock()) });
                    edit_when_ready(picture, outside, cx);
                }
                "clipboard" => {
                    let picture = platform::clipboard::picture().map(Some);
                    edit_when_ready(Task::ready(picture), outside, cx);
                }
                "open" => edit_when_ready(choose_file(cx), outside, cx),
                "file" => {
                    let picture = cx.background_executor().spawn(async { named_file() });
                    edit_when_ready(picture, outside, cx);
                }
                "main" => main_window::open(outside, cx),
                "settings" | "tools" => open_panel(
                    "boomrust Settings",
                    size(px(720.0), px(640.0)),
                    cx,
                    move |window, cx| SettingsWindow::new(outside, kind == "tools", window, cx),
                    |view, news, cx| {
                        if let News::Message(message) = news {
                            view.hear(message, cx);
                        }
                    },
                ),
                kind if let Some(source) = Source::of_editor(kind) => {
                    let picture = cx
                        .background_executor()
                        .spawn(async move { kept_picture(source) });
                    edit_when_ready(picture, outside, cx);
                }
                kind if let Some(source) = Source::of_window(kind) => open_panel(
                    source.title(),
                    size(px(history::WIDTH), px(history::HEIGHT)),
                    cx,
                    move |window, cx| HistoryWindow::new(outside, source, window, cx),
                    |view, news, cx| match news {
                        News::Message(message) => view.hear(message, cx),
                        News::History(_, key, entries) => view.show(key, entries, cx),
                    },
                ),
                "change" => open_panel(
                    "Change Copied Text",
                    size(px(change::WIDTH), px(change::HEIGHT)),
                    cx,
                    |window, cx| ChangeWindow::new(outside, window, cx),
                    |view, news, cx| {
                        if let News::Message(message) = news {
                            view.hear(&message, cx);
                        }
                    },
                ),
                "check" => open_panel(
                    "Check a File",
                    size(px(check::WIDTH), px(check::HEIGHT)),
                    cx,
                    |window, cx| CheckWindow::new(outside, window, cx),
                    |view, news, cx| {
                        if let News::Message(message) = news {
                            view.hear(&message, cx);
                        }
                    },
                ),
                "password" => open_panel(
                    "Make a Password",
                    size(px(password::WIDTH), px(password::HEIGHT)),
                    cx,
                    |window, cx| PasswordWindow::new(outside, window, cx),
                    |_, news, cx| {
                        if let News::Message(ToWindow::Close) = news {
                            cx.quit();
                        }
                    },
                ),
                "rename" => open_panel(
                    "Rename Files",
                    size(px(rename::WIDTH), px(rename::HEIGHT)),
                    cx,
                    RenameWindow::new,
                    |view, news, cx| {
                        if let News::Message(ToWindow::Close) = news
                            && view.may_close()
                        {
                            cx.quit();
                        }
                    },
                ),
                "convert" => open_panel(
                    "Convert Pictures",
                    size(px(convert::WIDTH), px(convert::HEIGHT)),
                    cx,
                    |window, cx| ConvertWindow::new(outside, window, cx),
                    |view, news, cx| {
                        if let News::Message(ToWindow::Close) = news
                            && view.may_close()
                        {
                            cx.quit();
                        }
                    },
                ),
                "snippets" => open_panel(
                    "Text Snippets",
                    size(px(snippets::WIDTH), px(snippets::HEIGHT)),
                    cx,
                    |window, cx| SnippetsWindow::new(outside, window, cx),
                    |view, news, cx| {
                        if let News::Message(message) = news {
                            view.hear(&message, cx);
                        }
                    },
                ),
                "monitor" => open_panel(
                    "System Monitor",
                    size(px(monitor::WIDTH), px(monitor::HEIGHT)),
                    cx,
                    |window, cx| MonitorWindow::new(outside, window, cx),
                    |_, news, cx| {
                        if let News::Message(ToWindow::Close) = news {
                            cx.quit();
                        }
                    },
                ),
                "search" => open_panel(
                    "Quick Search",
                    size(px(quick::WIDTH), px(quick::HEIGHT)),
                    cx,
                    |window, cx| QuickSearch::new(outside, window, cx),
                    |view, news, cx| {
                        if let News::Message(message) = news {
                            view.hear(&message, cx);
                        }
                    },
                ),
                "draw" => draw::open(cx),
                "ports" => open_panel(
                    "Open Ports",
                    size(px(ports::WIDTH), px(ports::HEIGHT)),
                    cx,
                    |window, cx| PortsWindow::new(outside, window, cx),
                    |view, news, cx| {
                        if let News::Message(message) = news {
                            view.hear(&message, cx);
                        }
                    },
                ),
                "trim" => open_panel(
                    "Edit Recording",
                    size(px(trim::WIDTH), px(trim::HEIGHT)),
                    cx,
                    |window, cx| TrimWindow::new(outside, window, cx),
                    |view, news, cx| {
                        if let News::Message(message) = news {
                            view.hear(message, cx);
                        }
                    },
                ),
                "welcome" => open_panel(
                    "Welcome to boomrust",
                    size(px(welcome::WIDTH), px(welcome::height(&outside))),
                    cx,
                    |window, cx| Welcome::new(outside, window, cx),
                    |view, news, cx| {
                        if let News::Message(message) = news {
                            view.hear(message, cx);
                        }
                    },
                ),
                _ => cx.quit(),
            }
        });
    #[cfg(windows)]
    platform::graphics::forget();
}

/// GPUI takes sRGB, like the picture has, but with blue first.
fn to_texture(width: u32, height: u32, rgba: &[u8]) -> Arc<RenderImage> {
    let mut pixels = rgba.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image = RgbaImage::from_raw(width, height, pixels).expect("tiles have four bytes a pixel");
    Arc::new(RenderImage::new([Frame::new(image)]))
}

/// Opens the editor once there is a picture, or quits if there will be none.
fn edit_when_ready(picture: Task<Result<Option<Picture>, String>>, outside: Shared, cx: &mut App) {
    cx.spawn(async move |cx| match picture.await {
        Ok(Some(picture)) => {
            step("window: has the picture");
            cx.update(|cx| open_editor(picture, outside, cx));
        }
        Ok(None) => cx.update(|cx| cx.quit()),
        Err(reason) => {
            fail("The picture could not be opened", &reason, cx);
        }
    })
    .detach();
}

/// Call this only where nothing of GPUI is borrowed, because the dialog runs its own loop.
fn fail(title: &str, reason: &str, cx: &mut AsyncApp) {
    dialog::error(platform::main_thread(), title, reason);
    cx.update(|cx| cx.quit());
}

/// Opens the file that the menu bar process names.
fn named_file() -> Result<Option<Picture>, String> {
    let line = message::read_line(&mut stdin().lock());
    match line.as_deref().and_then(ToWindow::from_line) {
        Some(ToWindow::Open(path)) => files::open(&path).map(Some),
        _ => Ok(None),
    }
}

/// Opens the picture that the menu bar process names, from the files of its history.
fn kept_picture(source: Source) -> Result<Option<Picture>, String> {
    let Some(News::History(_, key, entries)) = next_news() else {
        return Ok(None);
    };
    let picture = entries
        .first()
        .and_then(|entry| outside::kept(source, &key, entry.id, Part::Picture));
    picture.map(Some).ok_or_else(|| GONE.into())
}

const GONE: &str = "This picture is no longer there.";

fn choose_file(cx: &mut App) -> Task<Result<Option<Picture>, String>> {
    cx.activate(true);
    let paths = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Open".into()),
    });
    cx.spawn(async move |cx| {
        let paths = match paths.await {
            Ok(Ok(paths)) => paths,
            Ok(Err(_)) => return Err(format!("{} did not show the dialog.", words::SYSTEM)),
            Err(_) => None,
        };
        let Some(path) = paths.and_then(|paths| paths.into_iter().next()) else {
            return Ok(None);
        };
        cx.background_executor()
            .spawn(async move { files::open(&path).map(Some) })
            .await
    })
}

/// Test windows press their own keys, and must not take the keyboard from the user.
fn is_test_window() -> bool {
    cfg!(debug_assertions) && std::env::var_os("BOOMRUST_KEYS").is_some()
}

/// In the middle of the screen. A test window goes to the bottom edge, where other windows
/// rarely cover all of it. macOS does not draw a window that is covered.
fn place(size: Size<Pixels>, cx: &App) -> Bounds<Pixels> {
    let mut bounds = Bounds::centered(None, size, cx);
    if let Some(display) = cx.primary_display().filter(|_| is_test_window()) {
        bounds.origin.y = display.bounds().bottom() - size.height;
    }
    if cfg!(target_os = "linux") {
        frame::with_shadow(bounds)
    } else {
        bounds
    }
}

/// How small a window can get. On Linux its shadow is a part of it.
fn least(size: Size<Pixels>) -> Size<Pixels> {
    if cfg!(target_os = "linux") {
        size + gpui::size(px(2.0 * frame::SHADOW), px(2.0 * frame::SHADOW))
    } else {
        size
    }
}

fn usual_options() -> WindowOptions {
    #[cfg(target_os = "linux")]
    return WindowOptions {
        window_decorations: Some(gpui::WindowDecorations::Client),
        app_id: Some(platform::APP_ID.into()),
        ..Default::default()
    };
    #[cfg(not(target_os = "linux"))]
    WindowOptions::default()
}

fn come_to_front(cx: &mut App) {
    if !is_test_window() {
        cx.activate(true);
    }
}

/// What the menu bar process sends to a small window.
enum News {
    Message(ToWindow),
    History(Source, Key, Vec<Entry>),
}

/// Waits for it. `None` at the end.
fn next_news() -> Option<News> {
    let mut input = stdin().lock();
    loop {
        let line = message::read_line(&mut input)?;
        match ToWindow::from_line(&line) {
            Some(ToWindow::History(source)) => {
                let (key, entries) = message::read_history(&mut input)?;
                return Some(News::History(source, key, entries));
            }
            Some(message) => return Some(News::Message(message)),
            // From another version, perhaps.
            None => {}
        }
    }
}

/// What every window shows. GPUI's code for windows is compiled for each kind of view that is in one
/// directly, so with a single kind the program is much smaller.
struct Shown(AnyView);

impl Render for Shown {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.clone()
    }
}

/// Makes what a window shows.
type Build<T = AnyView> = Box<dyn FnOnce(&mut Window, &mut App) -> T>;
type Hear = Box<dyn Fn(News, &mut App)>;

fn open_window(
    options: WindowOptions,
    build: Build,
    cx: &mut App,
) -> Task<gpui::Result<WindowHandle<Shown>>> {
    cx.open_window(options, move |window, cx| {
        let view = build(window, cx);
        cx.new(|_| Shown(view))
    })
}

/// Opens a small window that listens to the menu bar process.
fn open_panel<V: Render>(
    title: &'static str,
    size: Size<Pixels>,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V + 'static,
    hear: fn(&mut V, News, &mut Context<V>),
) {
    let build = move |window: &mut Window, cx: &mut App| {
        let view = cx.new(|cx| build(window, cx));
        let listener = view.downgrade();
        let hear = move |news, cx: &mut App| {
            let _ = listener.update(cx, |view, cx| hear(view, news, cx));
        };
        (view.into(), Box::new(hear) as Hear)
    };
    open_any_panel(title, size, cx, Box::new(build));
}

fn open_any_panel(
    title: &'static str,
    size: Size<Pixels>,
    cx: &mut App,
    build: Build<(AnyView, Hear)>,
) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(place(size, cx))),
        window_min_size: Some(least(gpui::size(size.width, px(320.0)))),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(19.0), px(19.0))),
        }),
        ..usual_options()
    };
    come_to_front(cx);
    let build = |window: &mut Window, cx: &mut App| {
        let (view, hear) = build(window, cx);
        listen(window.window_handle(), hear, cx);
        view
    };
    let opening = open_window(options, Box::new(build), cx);
    finish_opening(opening, cx);
}

fn listen(handle: AnyWindowHandle, hear: Hear, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            let news = cx.background_executor().spawn(async { next_news() });
            let Some(news) = news.await else {
                // Without the menu bar process this window can do nothing.
                cx.update(|cx| cx.quit());
                return;
            };
            if matches!(
                news,
                News::Message(ToWindow::ComeForward | ToWindow::ShowTools)
            ) {
                let _ = handle.update(cx, |_, window, cx| {
                    window.activate_window();
                    come_to_front(cx);
                });
                #[cfg(windows)]
                dialog::bring_window_forward();
            }
            cx.update(|cx| hear(news, cx));
        }
    })
    .detach();
}

fn open_editor(picture: Picture, outside: Shared, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(editor_bounds(picture.size(), cx))),
        window_min_size: Some(least(size(px(760.0), px(480.0)))),
        titlebar: Some(TitlebarOptions {
            title: Some("boomrust".into()),
            // The editor draws the bar itself, around the three buttons of the window.
            appears_transparent: true,
            traffic_light_position: Some(point(px(19.0), px(19.0))),
        }),
        ..usual_options()
    };
    come_to_front(cx);
    let build = |window: &mut Window, cx: &mut App| {
        let editor = cx.new(|cx| Editor::new(picture, outside, window, cx));
        editor.into()
    };
    let opening = open_window(options, Box::new(build), cx);
    finish_opening(opening, cx);
}

/// For `tools/measure.ps1`, which has no other way to see where an editor's time goes.
fn step(name: &'static str) {
    #[cfg(windows)]
    platform::timing::mark(name);
    #[cfg(not(windows))]
    let _ = name;
}

fn finish_opening(opening: Task<gpui::Result<WindowHandle<Shown>>>, cx: &mut App) {
    // The window opens after this function, so it is not too late.
    #[cfg(windows)]
    let next = platform::first_frame::NextWindow::hide();
    cx.spawn(async move |cx| match opening.await {
        Ok(window) => {
            step("window: window open");
            #[cfg(windows)]
            next.show();
            step("window: drawn");
            // GPUI does this with a made-up Alt key, which can open a menu in another program.
            #[cfg(windows)]
            if !is_test_window() {
                dialog::bring_window_forward();
            }
            #[cfg(debug_assertions)]
            press_keys(window.into(), cx).await;
            #[cfg(not(debug_assertions))]
            let _ = window;
        }
        Err(error) => {
            // Written for programmers, so it goes to the terminal.
            eprintln!("The window could not be opened: {error}");
            let advice = if cfg!(target_os = "linux") {
                "boomrust found no way to draw. It needs Vulkan or OpenGL ES. On Ubuntu and Debian, \
                 the package mesa-vulkan-drivers brings that, also for computers without a graphics \
                 card."
                    .into()
            } else {
                format!(
                    "Try again. If it keeps failing, restart the {}.",
                    words::COMPUTER
                )
            };
            fail("The window could not be opened", &advice, cx);
        }
    })
    .detach();
}

/// Debug builds only: `BOOMRUST_KEYS="x enter cmd-c"` presses these keys in a new window, to
/// look at a state without a hand on the keyboard.
#[cfg(debug_assertions)]
async fn press_keys(window: AnyWindowHandle, cx: &mut gpui::AsyncApp) {
    let Ok(keys) = std::env::var("BOOMRUST_KEYS") else {
        return;
    };
    for key in keys.leak().split(' ') {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(30))
            .await;
        if let Ok(key) = gpui::Keystroke::parse(keys::native(key)) {
            let _ = window.update(cx, |_, window, cx| {
                window.dispatch_keystroke(key.clone().with_simulated_ime(), cx);
                // Letting go is what presses a button.
                let up = gpui::KeyUpEvent { keystroke: key };
                window.dispatch_event(gpui::PlatformInput::KeyUp(up), cx);
            });
        }
    }
}

/// Large enough for the picture at 100% and the controls, if the screen allows it.
fn editor_bounds((width, height): (u32, u32), cx: &App) -> Bounds<gpui::Pixels> {
    let screen = cx
        .primary_display()
        .map_or(size(px(1280.0), px(800.0)), |display| display.bounds().size);
    let fit = |wanted: f32, least: f32, most: gpui::Pixels| {
        px(wanted.max(least).min(f32::from(most) * 0.85).max(least))
    };
    let wanted = size(
        fit(width as f32 + 64.0, 880.0, screen.width),
        fit(height as f32 + 222.0, 640.0, screen.height),
    );
    place(wanted, cx)
}
