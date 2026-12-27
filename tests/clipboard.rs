//! Tests of the real clipboard on Windows. They run in a window station of their own. That is a
//! separate place with its own clipboard, so the user's clipboard stays as it is.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    use boomrust::{
        core::{files, picture::Picture},
        platform::clipboard,
    };
    use windows::{
        Win32::{
            Foundation::{GENERIC_ALL, HANDLE},
            System::{
                DataExchange::{
                    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
                    OpenClipboard,
                },
                Ole::{CF_BITMAP, CF_DIB, CF_DIBV5, CF_UNICODETEXT},
                StationsAndDesktops::{
                    CreateDesktopW, CreateWindowStationW, DESKTOP_CONTROL_FLAGS,
                    GetProcessWindowStation, GetUserObjectInformationW, SetProcessWindowStation,
                    SetThreadDesktop, UOI_NAME,
                },
            },
        },
        core::{PCWSTR, w},
    };

    // Windows keeps this clipboard after the program ends.
    fn empty() {
        // SAFETY: plain calls.
        unsafe {
            OpenClipboard(None).unwrap();
            EmptyClipboard().unwrap();
            CloseClipboard().unwrap();
        }
    }

    // SAFETY: this program has no windows yet, and both stay until it ends.
    unsafe {
        let station = CreateWindowStationW(PCWSTR::null(), 0, GENERIC_ALL.0, None).unwrap();
        SetProcessWindowStation(station).unwrap();
        let none = DESKTOP_CONTROL_FLAGS(0);
        let desktop = CreateDesktopW(w!("test"), None, None, none, GENERIC_ALL.0, None).unwrap();
        SetThreadDesktop(desktop).unwrap();
        // Else a mistake here would change the user's clipboard, which belongs to "WinSta0".
        let mut name = [0u16; 100];
        let station = HANDLE(GetProcessWindowStation().unwrap().0);
        let to = Some(name.as_mut_ptr().cast());
        GetUserObjectInformationW(station, UOI_NAME, to, 200, None).unwrap();
        let name = PCWSTR(name.as_ptr()).to_string().unwrap();
        assert!(name.starts_with("Service-"), "{name}");
        empty();
    }
    assert!(clipboard::picture().is_err(), "there is nothing yet");

    let rgba = (0..30 * 20u32).flat_map(|n| [n as u8, (n / 30) as u8, 90, 255]);
    let picture = Picture::new(30, 20, rgba.collect()).unwrap();
    clipboard::copy_picture(&picture).unwrap();
    assert_eq!(clipboard::picture(), Ok(picture.clone()));
    let png = clipboard::png().expect("browsers want this one");
    assert_eq!(files::decode(&png), Ok(picture.clone()));
    // Older programs want these. Windows makes the other two.
    for format in [CF_DIB, CF_DIBV5, CF_BITMAP] {
        // SAFETY: a plain value.
        assert!(unsafe { IsClipboardFormatAvailable(format.0.into()) }.is_ok());
    }
    println!("ok: a picture arrives in every format");

    // One can see through this. Programs that can't show that get it on white.
    let clear = Picture::new(2, 1, vec![255, 0, 0, 128, 0, 0, 0, 0]).unwrap();
    clipboard::copy_picture(&clear).unwrap();
    assert_eq!(clipboard::picture(), Ok(clear));
    // SAFETY: the memory begins with a header of 40 bytes, and the pixels follow.
    unsafe {
        OpenClipboard(None).unwrap();
        let memory = GetClipboardData(CF_DIB.0.into()).unwrap();
        let start = windows::Win32::System::Memory::GlobalLock(
            windows::Win32::Foundation::HGLOBAL(memory.0),
        )
        .cast::<u8>();
        let pixels = std::slice::from_raw_parts(start.add(40), 6);
        assert!(
            pixels[0].abs_diff(127) <= 1 && pixels[2] == 255 && pixels[3..] == [255; 3],
            "{pixels:?}"
        );
        CloseClipboard().unwrap();
    }
    println!("ok: a clear picture gets a white ground");

    clipboard::copy_text("one\ntwo é日").unwrap();
    // SAFETY: Windows adds a zero at the end.
    unsafe {
        OpenClipboard(None).unwrap();
        let memory = GetClipboardData(CF_UNICODETEXT.0.into()).unwrap();
        assert_eq!(
            PCWSTR(memory.0.cast()).to_string().unwrap(),
            "one\r\ntwo é日"
        );
        CloseClipboard().unwrap();
    }
    println!("ok: text has the line ends of Windows");
    empty();
}
