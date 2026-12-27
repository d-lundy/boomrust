//! Gives memory back that the graphics driver no longer needs.
//!
//! GPUI sends every letter and icon to the graphics card by itself. Qualcomm's driver sets aside
//! 4 MB for each one and keeps them, which was 230 MB for one window. Windows has a call for this,
//! `Trim`, but GPUI neither makes it nor shows its device. So this program brings the function
//! that creates the device, passes the call on to Windows, and remembers the result.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use windows::{
    Win32::{
        Foundation::{E_FAIL, HWND},
        Graphics::{Direct3D11::ID3D11Device, Dxgi::IDXGIDevice3},
        System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        UI::WindowsAndMessaging::{KillTimer, SetTimer},
    },
    core::{HRESULT, Interface, s, w},
};

/// Parameters as in Microsoft's documentation of `D3D11CreateDevice`.
type Create = unsafe extern "system" fn(
    *mut c_void,
    i32,
    *mut c_void,
    u32,
    *const i32,
    u32,
    u32,
    *mut *mut c_void,
    *mut i32,
    *mut *mut c_void,
) -> HRESULT;

/// The linker looks here for the address of the function before it looks in Windows' library.
// SAFETY: the name belongs to an import with exactly this type.
#[used]
#[unsafe(export_name = "__imp_D3D11CreateDevice")]
static CREATE: Create = create;

thread_local! {
    static DEVICE: RefCell<Option<IDXGIDevice3>> = const { RefCell::new(None) };
    static IS_WAITING: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn create(
    adapter: *mut c_void,
    kind: i32,
    software: *mut c_void,
    flags: u32,
    levels: *const i32,
    level_count: u32,
    version: u32,
    device: *mut *mut c_void,
    level: *mut i32,
    context: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the real function has this type, and gets exactly what the caller gave. On success it
    // wrote a device if the caller wanted one.
    unsafe {
        let library = LoadLibraryExW(w!("d3d11.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32);
        let real = library.map(|library| GetProcAddress(library, s!("D3D11CreateDevice")));
        let Ok(Some(real)) = real else { return E_FAIL };
        let real: Create = std::mem::transmute(real);
        let result = real(
            adapter,
            kind,
            software,
            flags,
            levels,
            level_count,
            version,
            device,
            level,
            context,
        );
        if result.is_ok()
            && !device.is_null()
            && let Some(device) = ID3D11Device::from_raw_borrowed(&*device)
        {
            DEVICE.set(device.cast().ok());
        }
        result
    }
}

/// Lets go of the graphics device. Call this before the program ends. Otherwise Windows does it while
/// it already takes the program apart, and the program then ends with an error.
pub fn forget() {
    DEVICE.take();
}

/// Call this for every frame. A moment later the driver gives back what it has left over.
pub fn tidy_soon() {
    const WAIT: u32 = 250;
    if DEVICE.with_borrow(Option::is_some) && !IS_WAITING.replace(true) {
        // SAFETY: the timer belongs to this thread and runs once.
        unsafe { SetTimer(None, 0, WAIT, Some(tidy)) };
    }
}

unsafe extern "system" fn tidy(_: HWND, _: u32, timer: usize, _: u32) {
    // SAFETY: the timer that calls this. The device works on any thread.
    unsafe {
        let _ = KillTimer(None, timer);
        IS_WAITING.set(false);
        DEVICE.with_borrow(|device| {
            if let Some(device) = device {
                device.Trim();
            }
        });
    }
}
