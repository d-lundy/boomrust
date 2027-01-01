//! Plain system dialogs.

use std::{
    cell::{Cell, RefCell},
    path::{Path, PathBuf},
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoTaskMemFree,
        },
        System::Threading::GetCurrentThreadId,
        UI::{
            Accessibility::NotifyWinEvent,
            Controls::{
                TASKDIALOG_BUTTON, TASKDIALOG_NOTIFICATIONS, TASKDIALOGCONFIG, TASKDIALOGCONFIG_0,
                TASKDIALOGCONFIG_1, TDF_ALLOW_DIALOG_CANCELLATION, TDF_SIZE_TO_CONTENT,
                TDN_CREATED, TaskDialogIndirect,
            },
            Shell::{
                Common::COMDLG_FILTERSPEC, FOLDERID_Pictures, FOS_FORCEFILESYSTEM,
                FOS_NOREADONLYRETURN, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FileSaveDialog,
                IFileSaveDialog, IShellItem, KF_FLAG_DEFAULT, SHCreateItemFromParsingName,
                SHGetKnownFolderItem, SIGDN_FILESYSPATH,
            },
            WindowsAndMessaging::{
                CHILDID_SELF, DLGTEMPLATE, DialogBoxIndirectParamW, EVENT_SYSTEM_ALERT, EndDialog,
                EnumThreadWindows, GetDlgItem, GetDlgItemTextW, ICON_BIG, ICON_SMALL, IDCANCEL,
                IDOK, IsWindowVisible, LoadIconW, OBJID_WINDOW, SW_RESTORE, SendMessageW,
                SetDlgItemTextW, SetForegroundWindow, SetWindowTextW, ShowWindowAsync, WM_COMMAND,
                WM_INITDIALOG, WM_SETICON,
            },
        },
    },
    core::{BOOL, HRESULT, PCWSTR, w},
};

use super::{MainThread, app, events, system::wide};
use crate::core::files::{Format, VIDEO};

thread_local! {
    static OPEN: Cell<u32> = const { Cell::new(0) };
}

/// Messages keep arriving while a dialog is open, so the app has to ask before it starts
/// anything that would get in its way.
pub fn is_open() -> bool {
    OPEN.get() > 0
}

fn while_open<R>(run: impl FnOnce() -> R) -> R {
    // It would cover the dialog.
    app::end_drawing();
    OPEN.set(OPEN.get() + 1);
    let result = run();
    OPEN.set(OPEN.get() - 1);
    result
}

/// Shows a message with one action and a "Not Now" button. Returns true for the action.
pub fn ask(mt: MainThread, title: &str, text: &str, action: &str) -> bool {
    show(mt, title, text, &[action, "Not Now"]) == Some(Pressed::First)
}

/// Shows a message with two buttons, and returns true for the first. Closing it with Esc also counts as
/// the first, so the second can be something that can't be undone. `None` if it could not be shown.
pub fn choose(mt: MainThread, title: &str, text: &str, first: &str, second: &str) -> Option<bool> {
    show(mt, title, text, &[first, second]).map(|pressed| pressed != Pressed::Second)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pressed {
    First,
    Second,
    /// Esc, or the button in the title bar.
    Nothing,
}

const FIRST: i32 = 100;

impl Pressed {
    fn new(button: i32) -> Self {
        match button - FIRST {
            0 => Self::First,
            1 => Self::Second,
            _ => Self::Nothing,
        }
    }
}

pub fn error(mt: MainThread, title: &str, reason: &str) {
    show(mt, title, reason, &["OK"]);
}

/// Brings the window of this program to the front.
pub fn bring_window_forward() {
    if let Some(window) = own_window() {
        come_forward(window);
    }
}

/// Makes a maximized window as large as it was before. GPUI has no call for this.
pub fn restore_window() {
    if let Some(window) = own_window() {
        // SAFETY: the window belongs to this process.
        let _ = unsafe { ShowWindowAsync(window, SW_RESTORE) };
    }
}

/// Has screen readers read the window of this program aloud, although it does not have the keyboard.
pub fn say(text: &str) {
    let Some(window) = own_window() else {
        return;
    };
    let title = wide(text);
    // SAFETY: the window belongs to this process, and the title ends with a zero.
    unsafe {
        let _ = SetWindowTextW(window, PCWSTR(title.as_ptr()));
        NotifyWinEvent(
            EVENT_SYSTEM_ALERT,
            window,
            OBJID_WINDOW.0,
            CHILDID_SELF as i32,
        );
    }
}

fn own_window() -> Option<HWND> {
    unsafe extern "system" fn first(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: Windows passes on the address from below, which is still valid.
        unsafe {
            if !IsWindowVisible(window).as_bool() {
                return true.into();
            }
            *(found.0 as *mut HWND) = window;
        }
        false.into()
    }
    let mut window = HWND::default();
    // SAFETY: `window` lives until the search is over.
    unsafe {
        let _ = EnumThreadWindows(
            GetCurrentThreadId(),
            Some(first),
            LPARAM(&raw mut window as isize),
        );
    }
    (!window.0.is_null()).then_some(window)
}

/// Brings a dialog to the front, although another program is there.
pub fn come_forward(window: HWND) {
    use windows::Win32::UI::{
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
        },
        WindowsAndMessaging::GetForegroundWindow,
    };
    /// No keyboard has this key, and no program knows it.
    const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xe8);
    // SAFETY: the window belongs to this process, and the input is complete.
    unsafe {
        if SetForegroundWindow(window).as_bool() && GetForegroundWindow() == window {
            return;
        }
        // Windows allows it only to the program that got the last key.
        let key = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: NOTHING,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        let keys = [key(Default::default()), key(KEYEVENTF_KEYUP)];
        SendInput(&keys, size_of::<INPUT>() as i32);
        let _ = SetForegroundWindow(window);
    }
}

unsafe extern "system" fn opened(
    window: HWND,
    what: TASKDIALOG_NOTIFICATIONS,
    _: WPARAM,
    _: LPARAM,
    _: isize,
) -> HRESULT {
    if what == TDN_CREATED {
        // Else the dialog shows the picture for programs without an icon.
        // SAFETY: the window is valid. Icons that come from the program are never freed.
        unsafe {
            if let Ok(icon) = LoadIconW(Some(events::instance()), PCWSTR(1 as _)) {
                for size in [ICON_SMALL, ICON_BIG] {
                    let (size, icon) = (WPARAM(size as usize), LPARAM(icon.0 as isize));
                    SendMessageW(window, WM_SETICON, Some(size), Some(icon));
                }
            }
        }
        come_forward(window);
    }
    HRESULT(0)
}

fn show(_: MainThread, title: &str, text: &str, buttons: &[&str]) -> Option<Pressed> {
    let (title, text) = (wide(title), wide(text));
    let names: Vec<Vec<u16>> = buttons.iter().map(wide).collect();
    let buttons: Vec<TASKDIALOG_BUTTON> = names
        .iter()
        .zip(FIRST..)
        .map(|(name, id)| TASKDIALOG_BUTTON {
            nButtonID: id,
            pszButtonText: PCWSTR(name.as_ptr()),
        })
        .collect();
    let config = TASKDIALOGCONFIG {
        cbSize: size_of::<TASKDIALOGCONFIG>() as u32,
        dwFlags: TDF_ALLOW_DIALOG_CANCELLATION | TDF_SIZE_TO_CONTENT,
        pszWindowTitle: w!("boomrust"),
        pszMainInstruction: PCWSTR(title.as_ptr()),
        pszContent: PCWSTR(text.as_ptr()),
        cButtons: buttons.len() as u32,
        pButtons: buttons.as_ptr(),
        nDefaultButton: FIRST,
        pfCallback: Some(opened),
        Anonymous1: TASKDIALOGCONFIG_0::default(),
        Anonymous2: TASKDIALOGCONFIG_1::default(),
        ..Default::default()
    };
    let mut pressed = 0;
    // SAFETY: all texts and buttons live until the dialog is closed.
    let shown =
        while_open(|| unsafe { TaskDialogIndirect(&config, Some(&mut pressed), None, None) });
    shown.ok().map(|()| Pressed::new(pressed))
}

/// Asks for a line of text. `None` means that the user cancelled.
pub fn ask_text(_: MainThread, title: &str, text: &str, now: &str) -> Option<String> {
    const STYLE: u32 = 0x80c8_0880; // popup, caption, system menu, modal frame, centered
    const FONT: u32 = 0x40;
    const CHILD: u32 = 0x5000_0000;
    const TAB: u32 = 0x0001_0000;
    let mut template = Template::default();
    // The usual header, in the units of dialogs: a quarter and an eighth of a letter.
    template.long(STYLE | FONT);
    template.long(0);
    template.short(4);
    template.place(0, 0, 280, 96);
    template.short(0);
    template.short(0);
    template.text("boomrust");
    template.short(9);
    template.text("Segoe UI");
    let texts = format!("{title}\n\n{text}").replace('&', "&&");
    template.item(CHILD, (8, 8, 264, 40), 0x82, 200, &texts);
    // It scrolls sideways, and has a frame.
    template.item(CHILD | TAB | 0x0080_0080, (8, 52, 264, 13), 0x81, FIELD, "");
    template.item(
        CHILD | TAB | 1,
        (168, 74, 50, 14),
        0x80,
        IDOK.0 as u16,
        "Save",
    );
    template.item(
        CHILD | TAB,
        (222, 74, 50, 14),
        0x80,
        IDCANCEL.0 as u16,
        "Cancel",
    );
    TEXT.set(Some(now.to_owned()));
    // SAFETY: the template is complete and lies where whole numbers can.
    let answer = while_open(|| unsafe {
        DialogBoxIndirectParamW(
            Some(events::instance()),
            template.words.as_ptr().cast::<DLGTEMPLATE>(),
            None,
            Some(on_text_dialog),
            LPARAM(0),
        )
    });
    let text = TEXT.take();
    text.filter(|_| answer == IDOK.0 as isize)
}

const FIELD: u16 = 201;

thread_local! {
    /// What the field shows first, and what is in it at the end.
    static TEXT: RefCell<Option<String>> = const { RefCell::new(None) };
}

unsafe extern "system" fn on_text_dialog(
    dialog: HWND,
    message: u32,
    wparam: WPARAM,
    _: LPARAM,
) -> isize {
    // SAFETY: the dialog is valid during its messages.
    unsafe {
        match message {
            WM_INITDIALOG => {
                let text = wide(TEXT.with_borrow(|text| text.clone().unwrap_or_default()));
                let _ = SetDlgItemTextW(dialog, FIELD.into(), PCWSTR(text.as_ptr()));
                if let Ok(field) = GetDlgItem(Some(dialog), FIELD.into()) {
                    const EM_SETSEL: u32 = 0xb1;
                    SendMessageW(field, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                }
                come_forward(dialog);
                1
            }
            WM_COMMAND => {
                let id = (wparam.0 & 0xffff) as i32;
                if id == IDOK.0 {
                    let mut text = [0u16; 4096];
                    let length = GetDlgItemTextW(dialog, FIELD.into(), &mut text) as usize;
                    TEXT.set(Some(String::from_utf16_lossy(&text[..length])));
                }
                if id == IDOK.0 || id == IDCANCEL.0 {
                    let _ = EndDialog(dialog, id as isize);
                }
                1
            }
            _ => 0,
        }
    }
}

/// A dialog as Windows wants it described.
#[derive(Default)]
struct Template {
    /// Whole numbers, so that it lies where they can. Two short ones are in each.
    words: Vec<u32>,
    half: bool,
}

impl Template {
    fn short(&mut self, number: u16) {
        match self.words.last_mut().filter(|_| self.half) {
            Some(last) => *last |= u32::from(number) << 16,
            None => self.words.push(number.into()),
        }
        self.half = !self.half;
    }

    fn long(&mut self, number: u32) {
        self.short(number as u16);
        self.short((number >> 16) as u16);
    }

    fn place(&mut self, x: u16, y: u16, width: u16, height: u16) {
        for number in [x, y, width, height] {
            self.short(number);
        }
    }

    fn text(&mut self, text: &str) {
        for unit in wide(text) {
            self.short(unit);
        }
    }

    fn item(
        &mut self,
        style: u32,
        (x, y, width, height): (u16, u16, u16, u16),
        class: u16,
        id: u16,
        text: &str,
    ) {
        if self.half {
            self.short(0);
        }
        self.long(style);
        self.long(0);
        self.place(x, y, width, height);
        self.short(id);
        self.short(0xffff);
        self.short(class);
        self.text(text);
        self.short(0);
    }
}

/// Asks where to save a picture.
pub fn save_path(
    _: MainThread,
    name: &str,
    format: Format,
    folder: Option<&Path>,
) -> Option<PathBuf> {
    let others = Format::ALL.into_iter().filter(|other| *other != format);
    let extensions: Vec<_> = std::iter::once(format)
        .chain(others)
        .map(Format::extension)
        .collect();
    ask_where(name, &extensions, folder)
}

/// Asks where to save a recording.
pub fn save_video_path(_: MainThread, name: &str, folder: Option<&Path>) -> Option<PathBuf> {
    ask_where(name, &[VIDEO], folder)
}

/// Pictures, if there is no other folder or it is gone. Windows would start in Documents, or where
/// boomrust was started.
fn start_folder(folder: Option<&Path>) -> Option<IShellItem> {
    let chosen = folder.filter(|folder| folder.is_dir()).and_then(|folder| {
        let folder = wide(folder);
        // SAFETY: the path ends with a zero and lives during the call.
        unsafe { SHCreateItemFromParsingName(PCWSTR(folder.as_ptr()), None) }.ok()
    });
    // SAFETY: it only takes the name of a folder that Windows knows.
    chosen
        .or_else(|| unsafe { SHGetKnownFolderItem(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) }.ok())
}

/// The first extension is the one to start with. Windows itself asks before replacing a file.
fn ask_where(name: &str, extensions: &[&str], folder: Option<&Path>) -> Option<PathBuf> {
    let texts: Vec<_> = extensions
        .iter()
        .map(|extension| {
            let kind = if *extension == VIDEO {
                "video"
            } else {
                "picture"
            };
            let title = format!("{} {kind}", extension.to_uppercase());
            (wide(title), wide(format!("*.{extension}")))
        })
        .collect();
    let types: Vec<_> = texts
        .iter()
        .map(|(title, pattern)| COMDLG_FILTERSPEC {
            pszName: PCWSTR(title.as_ptr()),
            pszSpec: PCWSTR(pattern.as_ptr()),
        })
        .collect();
    let name = wide(format!("{name}.{}", extensions[0]));
    let ending = wide(extensions[0]);
    // SAFETY: all texts live until the end, and the path is freed after copying it.
    unsafe {
        // GPUI has done this in its own processes, and then it changes nothing.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileSaveDialog =
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog.SetFileTypes(&types).ok()?;
        dialog.SetDefaultExtension(PCWSTR(ending.as_ptr())).ok()?;
        dialog.SetFileName(PCWSTR(name.as_ptr())).ok()?;
        let options =
            FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST | FOS_NOREADONLYRETURN;
        dialog.SetOptions(options).ok()?;
        if let Some(folder) = start_folder(folder) {
            let _ = dialog.SetFolder(&folder);
        }
        // A window in front lets the dialog come there too.
        let owner = events::window();
        let owner = (!owner.0.is_null()).then_some(owner);
        if let Some(owner) = owner {
            come_forward(owner);
        }
        while_open(|| dialog.Show(owner)).ok()?;
        let path = dialog
            .GetResult()
            .and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH))
            .ok()?;
        let copy = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        copy.map(PathBuf::from)
    }
}
