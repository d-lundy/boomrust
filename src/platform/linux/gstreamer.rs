//! The few functions of GStreamer that a recording needs. GStreamer is part of the desktop, and only
//! the recorder loads it, when a recording starts. boomrust starts without it, too.

use std::{
    ffi::{CStr, CString, c_char, c_int, c_uint, c_ulong, c_void},
    ptr::null_mut,
    sync::OnceLock,
    time::Duration,
};

use libloading::Library;

use crate::core::picture::{Picture, byte_size};

type Object = *mut c_void;
type Callback = unsafe extern "C" fn(Object, Object, *mut c_void) -> c_int;

/// Finds each of them by its name in the library, or in one that it needs.
macro_rules! functions {
    ($($name:ident($($argument:ty),*) $(-> $result:ty)?;)*) => {
        struct Functions {
            $($name: unsafe extern "C" fn($($argument),*) $(-> $result)?,)*
            /// `g_object_get`, which takes any number of arguments.
            get: unsafe extern "C" fn(Object, *const c_char, ...),
            _library: Library,
        }

        impl Functions {
            /// # Safety
            /// The types below must be those in GStreamer's documentation.
            unsafe fn load() -> Result<Self, libloading::Error> {
                // SAFETY: up to the caller. The library stays loaded as long as the functions.
                unsafe {
                    let library = Library::new("libgstreamer-1.0.so.0")?;
                    Ok(Self {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes())?,)*
                        get: *library.get(b"g_object_get\0")?,
                        _library: library,
                    })
                }
            }
        }
    };
}

functions! {
    g_error_free(*mut Error);
    g_free(*mut c_void);
    gst_buffer_extract(Object, usize, *mut c_void, usize) -> usize;
    gst_bin_get_by_name(Object, *const c_char) -> Object;
    gst_bus_timed_pop_filtered(Object, u64, c_uint) -> Object;
    gst_caps_get_structure(Object, c_uint) -> Object;
    gst_element_factory_find(*const c_char) -> Object;
    gst_element_get_bus(Object) -> Object;
    gst_element_get_current_running_time(Object) -> u64;
    gst_element_get_state(Object, *mut c_int, *mut c_int, u64) -> c_int;
    gst_element_seek_simple(Object, c_int, c_uint, i64) -> c_int;
    gst_element_get_static_pad(Object, *const c_char) -> Object;
    gst_element_send_event(Object, Object) -> c_int;
    gst_element_set_clock(Object, Object) -> c_int;
    gst_element_set_locked_state(Object, c_int) -> c_int;
    gst_element_set_state(Object, c_int) -> c_int;
    gst_event_new_eos() -> Object;
    gst_event_parse_caps(Object, *mut Object);
    gst_init_check(*mut c_int, *mut c_void, *mut *mut Error) -> c_int;
    gst_message_parse_error(Object, *mut *mut Error, *mut *mut c_char);
    gst_mini_object_make_writable(Object) -> Object;
    gst_mini_object_unref(Object);
    gst_object_unref(Object);
    gst_pad_add_probe(Object, c_uint, Callback, *mut c_void, *mut c_void) -> u64;
    gst_pad_probe_info_get_event(Object) -> Object;
    gst_sample_get_buffer(Object) -> Object;
    gst_sample_get_caps(Object) -> Object;
    gst_pipeline_use_clock(Object, Object);
    gst_parse_launch(*const c_char, *mut *mut Error) -> Object;
    gst_structure_get_int(Object, *const c_char, *mut c_int) -> c_int;
    gst_system_clock_obtain() -> Object;
    gst_util_set_object_arg(Object, *const c_char, *const c_char);
}

/// A `GError`.
#[repr(C)]
struct Error {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

const STATE_NULL: c_int = 1;
const STATE_PAUSED: c_int = 3;
const STATE_PLAYING: c_int = 4;
/// How long a picture may take, in billionths of a second.
const PATIENCE: u64 = 10_000_000_000;
const MESSAGE_END: c_uint = 1 << 0;
const MESSAGE_ERROR: c_uint = 1 << 1;
const PROBE_BUFFER: c_uint = 1 << 4;
const PROBE_EVENT_DOWNSTREAM: c_uint = 1 << 6;
/// The number of the event that tells the size of the pictures.
const EVENT_CAPS: u32 = 50;

fn gst() -> Option<&'static Functions> {
    static LOADED: OnceLock<Option<Functions>> = OnceLock::new();
    LOADED
        .get_or_init(|| {
            // SAFETY: the types are those in the documentation, and nothing is passed to it.
            unsafe {
                let functions = Functions::load().ok()?;
                let started = (functions.gst_init_check)(null_mut(), null_mut(), null_mut());
                (started != 0).then_some(functions)
            }
        })
        .as_ref()
}

fn text(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// Whether this part of GStreamer is installed.
pub fn has(element: &str) -> bool {
    let Some(gst) = gst() else {
        return false;
    };
    // SAFETY: the name outlives the call, and what it returns is given back.
    unsafe {
        let factory = (gst.gst_element_factory_find)(text(element).as_ptr());
        if !factory.is_null() {
            (gst.gst_object_unref)(factory);
        }
        !factory.is_null()
    }
}

/// What happened to a pipeline.
#[derive(Debug, PartialEq)]
pub enum News {
    /// Everything has arrived at its end.
    Ended,
    Failed(String),
}

/// What to cut away from the left, the top, the right and the bottom of a picture.
pub type Edges = [u32; 4];

struct Watch {
    gst: &'static Functions,
    element: Object,
    /// From the size of the pictures.
    edges: Box<dyn Fn(u32, u32) -> Edges>,
    started: Box<dyn Fn()>,
}

/// Pictures and sound on their way from the screen to the file.
pub struct Pipeline {
    gst: &'static Functions,
    pipeline: Object,
    bus: Object,
    /// The element that `stamp` got. It starts and stops apart from the others.
    screen: Option<Object>,
    /// GStreamer has its address, so it goes only after the pipeline.
    watch: Option<Box<Watch>>,
}

impl Pipeline {
    /// `description` is what the program gst-launch takes.
    pub fn new(description: &str) -> Result<Self, String> {
        let gst = gst().ok_or("GStreamer is not installed.")?;
        // SAFETY: all pointers are valid during the calls, and each error is given back once.
        unsafe {
            let mut error = null_mut();
            let pipeline = (gst.gst_parse_launch)(text(description).as_ptr(), &mut error);
            let reason = reason(gst, error);
            if pipeline.is_null() || reason.is_some() {
                if !pipeline.is_null() {
                    (gst.gst_object_unref)(pipeline);
                }
                return Err(reason.unwrap_or_else(|| "GStreamer gave no reason.".into()));
            }
            let bus = (gst.gst_element_get_bus)(pipeline);
            Ok(Self {
                gst,
                pipeline,
                bus,
                screen: None,
                watch: None,
            })
        }
    }

    /// Changes a property of the element with this name.
    pub fn set(&self, element: &str, property: &str, value: &str) {
        // SAFETY: the pipeline is alive, and the element is given back.
        unsafe {
            let element = (self.gst.gst_bin_get_by_name)(self.pipeline, text(element).as_ptr());
            if !element.is_null() {
                set(self.gst, element, property, value);
                (self.gst.gst_object_unref)(element);
            }
        }
    }

    /// The element with this name is a `videocrop`. `edges` says what it cuts away, and `started` is
    /// called for the first picture that gets there. Both run on another thread. Call it once, before
    /// `play`.
    pub fn watch(
        &mut self,
        element: &str,
        edges: impl Fn(u32, u32) -> Edges + Send + 'static,
        started: impl Fn() + Send + 'static,
    ) {
        let gst = self.gst;
        // SAFETY: the watch lives as long as the pipeline that uses its address, see `drop`. Its
        // element is part of that pipeline, so it needs no count of its own.
        unsafe {
            let element = (gst.gst_bin_get_by_name)(self.pipeline, text(element).as_ptr());
            if element.is_null() {
                return;
            }
            let watch = self.watch.insert(Box::new(Watch {
                gst,
                element,
                edges: Box::new(edges),
                started: Box::new(started),
            }));
            let pad = (gst.gst_element_get_static_pad)(element, c"sink".as_ptr());
            let watch: *mut Watch = &mut **watch;
            for (kind, call) in [
                (PROBE_EVENT_DOWNSTREAM, size_arrived as Callback),
                (PROBE_BUFFER, picture_arrived),
            ] {
                (gst.gst_pad_add_probe)(pad, kind, call, watch.cast(), null_mut());
            }
            (gst.gst_object_unref)(pad);
            (gst.gst_object_unref)(element);
        }
    }

    /// Every picture from this element gets the time when it arrives. PipeWire counts some of them
    /// from the start of the computer, and which ones depends on its version and on the desktop.
    /// GStreamer would wait for as long as the computer already runs before it passes these on.
    /// Call it once, before `play`. The last element must not wait for the first picture.
    pub fn stamp(&mut self, element: &str) {
        let gst = self.gst;
        // SAFETY: the pipeline is alive, and the probe runs only as long as it plays. Everything is
        // given back.
        unsafe {
            let element = (gst.gst_bin_get_by_name)(self.pipeline, text(element).as_ptr());
            if element.is_null() {
                return;
            }
            // Other elements offer clocks of their own, which can stand still with the pictures.
            let clock = (gst.gst_system_clock_obtain)();
            (gst.gst_pipeline_use_clock)(self.pipeline, clock);
            (gst.gst_object_unref)(clock);
            let pad = (gst.gst_element_get_static_pad)(element, c"src".as_ptr());
            (gst.gst_pad_add_probe)(pad, PROBE_BUFFER, stamp, self.pipeline, null_mut());
            (gst.gst_object_unref)(pad);
            // The pipeline would give it a clock. See `play`.
            (gst.gst_element_set_locked_state)(element, 1);
            self.screen = Some(element);
        }
    }

    pub fn play(&self) {
        let gst = self.gst;
        // SAFETY: the pipeline and its element are alive. A failure arrives as news.
        unsafe {
            (gst.gst_element_set_state)(self.pipeline, STATE_PLAYING);
            if let Some(screen) = self.screen {
                // Without a clock, it can't wait for the times that PipeWire tells.
                (gst.gst_element_set_clock)(screen, null_mut());
                (gst.gst_element_set_state)(screen, STATE_PLAYING);
            }
        }
    }

    /// Reads up to the first picture, which stays there.
    pub fn pause(&self) -> Result<(), String> {
        // SAFETY: the pipeline is alive. A failure arrives as news.
        unsafe { (self.gst.gst_element_set_state)(self.pipeline, STATE_PAUSED) };
        self.arrive()
    }

    /// Goes to the picture that is shown at this time, in billionths of a second.
    pub fn go_to(&self, time: u64) -> Result<(), String> {
        const TIME: c_int = 3;
        const FLUSH: c_uint = 1;
        const ACCURATE: c_uint = 1 << 1;
        let time = time.try_into().unwrap_or(i64::MAX);
        // SAFETY: the pipeline is alive.
        let goes = unsafe {
            (self.gst.gst_element_seek_simple)(self.pipeline, TIME, FLUSH | ACCURATE, time)
        };
        if goes == 0 {
            return Err("GStreamer can't go to another place in this video.".into());
        }
        self.arrive()
    }

    fn arrive(&self) -> Result<(), String> {
        const DONE: c_int = 1;
        // SAFETY: the pipeline is alive, and nobody wants to know the states.
        let state = unsafe {
            (self.gst.gst_element_get_state)(self.pipeline, null_mut(), null_mut(), PATIENCE)
        };
        if state == DONE {
            return Ok(());
        }
        Err(match self.news(Duration::ZERO) {
            Some(News::Failed(reason)) => reason,
            _ => "GStreamer did not answer.".into(),
        })
    }

    /// The picture that arrived last at this element, which has to get RGBA.
    pub fn picture(&self, element: &str) -> Result<Picture, String> {
        const NONE: &str = "GStreamer found no picture there.";
        let gst = self.gst;
        // SAFETY: the pipeline is alive, the property gives a sample or null, and everything is given
        // back. GStreamer writes no more bytes than there is room for.
        unsafe {
            let element = (gst.gst_bin_get_by_name)(self.pipeline, text(element).as_ptr());
            if element.is_null() {
                return Err(NONE.into());
            }
            let mut sample: Object = null_mut();
            let end = null_mut::<c_void>();
            (gst.get)(element, c"last-sample".as_ptr(), &raw mut sample, end);
            (gst.gst_object_unref)(element);
            if sample.is_null() {
                return Err(NONE.into());
            }
            let (mut width, mut height) = (0, 0);
            let structure = (gst.gst_caps_get_structure)((gst.gst_sample_get_caps)(sample), 0);
            (gst.gst_structure_get_int)(structure, c"width".as_ptr(), &mut width);
            (gst.gst_structure_get_int)(structure, c"height".as_ptr(), &mut height);
            let (width, height) = (width.max(0) as u32, height.max(0) as u32);
            let picture = byte_size(width, height).and_then(|size| {
                let mut rgba = vec![0u8; size];
                let buffer = (gst.gst_sample_get_buffer)(sample);
                let copied = (gst.gst_buffer_extract)(buffer, 0, rgba.as_mut_ptr().cast(), size);
                if copied != size {
                    return Err(NONE.into());
                }
                Picture::new(width, height, rgba)
            });
            (gst.gst_mini_object_unref)(sample);
            picture
        }
    }

    /// Nothing new goes in, and what is inside arrives. Then the news is `Ended`.
    pub fn end(&self) {
        // SAFETY: the pipeline is alive, and takes the event.
        unsafe {
            let end = (self.gst.gst_event_new_eos)();
            (self.gst.gst_element_send_event)(self.pipeline, end);
        }
    }

    /// Waits for news, but not longer than this.
    pub fn news(&self, longest: Duration) -> Option<News> {
        let gst = self.gst;
        let time = longest.as_nanos() as u64;
        // SAFETY: the bus is alive, and only errors are read as errors. Everything is given back.
        unsafe {
            // Errors come first, because an end can follow them.
            let failure = (gst.gst_bus_timed_pop_filtered)(self.bus, 0, MESSAGE_ERROR);
            if !failure.is_null() {
                return Some(News::Failed(self.failure(failure)));
            }
            let end = (gst.gst_bus_timed_pop_filtered)(self.bus, time, MESSAGE_END);
            if end.is_null() {
                return None;
            }
            (gst.gst_mini_object_unref)(end);
            Some(News::Ended)
        }
    }

    /// # Safety
    /// The message must be an error. It is gone after this.
    unsafe fn failure(&self, message: Object) -> String {
        let gst = self.gst;
        // SAFETY: up to the caller. The details may be missing, but `g_free` takes that.
        unsafe {
            let (mut error, mut details) = (null_mut(), null_mut());
            (gst.gst_message_parse_error)(message, &mut error, &mut details);
            (gst.g_free)(details.cast());
            (gst.gst_mini_object_unref)(message);
            reason(gst, error).unwrap_or_else(|| "GStreamer gave no reason.".into())
        }
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        // SAFETY: once it has stopped, no thread of it runs, so nothing uses the watch any more.
        unsafe {
            if let Some(screen) = self.screen {
                (self.gst.gst_element_set_state)(screen, STATE_NULL);
                (self.gst.gst_object_unref)(screen);
            }
            (self.gst.gst_element_set_state)(self.pipeline, STATE_NULL);
            (self.gst.gst_object_unref)(self.bus);
            (self.gst.gst_object_unref)(self.pipeline);
        }
    }
}

/// # Safety
/// The element must be alive.
unsafe fn set(gst: &Functions, element: Object, property: &str, value: &str) {
    // SAFETY: both texts outlive the call.
    unsafe {
        let (property, value) = (text(property), text(value));
        (gst.gst_util_set_object_arg)(element, property.as_ptr(), value.as_ptr());
    }
}

/// # Safety
/// The error must be null or valid. It is gone after this.
unsafe fn reason(gst: &Functions, error: *mut Error) -> Option<String> {
    // SAFETY: up to the caller. The message is copied before it goes.
    unsafe {
        let message = CStr::from_ptr(error.as_ref()?.message);
        let message = message.to_string_lossy().into_owned();
        (gst.g_error_free)(error);
        Some(message)
    }
}

/// The kind of an event or a message, which GStreamer has in the same place for both: after the 64
/// bytes that all its small objects begin with.
///
/// # Safety
/// The object must be an event.
unsafe fn kind(event: Object) -> u32 {
    // SAFETY: up to the caller.
    unsafe { *event.cast::<u32>().add(16) >> 8 }
}

/// The beginning of a `GstPadProbeInfo`.
#[repr(C)]
struct ProbeInfo {
    kind: c_uint,
    id: c_ulong,
    data: Object,
}

/// Where a `GstBuffer` has its two times, counted in numbers of 64 bits: when to show it, and when
/// to decode it.
const TIMES: usize = 9;
const NO_TIME: u64 = u64::MAX;

unsafe extern "C" fn stamp(_: Object, info: Object, pipeline: *mut c_void) -> c_int {
    const DROP: c_int = 0;
    const GO_ON: c_int = 1;
    let Some(gst) = gst() else {
        return GO_ON;
    };
    // SAFETY: `Pipeline::stamp` adds this only for buffers, and passes its pipeline. A buffer that
    // something else uses too is copied, and the copy takes its place.
    unsafe {
        let now = (gst.gst_element_get_current_running_time)(pipeline);
        if now == NO_TIME {
            // It does not play yet. The picture comes again.
            return DROP;
        }
        let info = &mut *info.cast::<ProbeInfo>();
        info.data = (gst.gst_mini_object_make_writable)(info.data);
        let times = info.data.cast::<u64>().add(TIMES);
        times.write(now);
        times.add(1).write(NO_TIME);
        GO_ON
    }
}

/// Tells `videocrop` what to cut away, before it learns the size of the pictures itself.
unsafe extern "C" fn size_arrived(_: Object, info: Object, watch: *mut c_void) -> c_int {
    const GO_ON: c_int = 1;
    // SAFETY: `watch` adds this only for events, and the watch lives longer than the pipeline runs.
    unsafe {
        let watch = &*watch.cast::<Watch>();
        let gst = watch.gst;
        let event = (gst.gst_pad_probe_info_get_event)(info);
        if event.is_null() || kind(event) != EVENT_CAPS {
            return GO_ON;
        }
        let mut caps = null_mut();
        (gst.gst_event_parse_caps)(event, &mut caps);
        let structure = (gst.gst_caps_get_structure)(caps, 0);
        let (mut width, mut height) = (0, 0);
        (gst.gst_structure_get_int)(structure, c"width".as_ptr(), &mut width);
        (gst.gst_structure_get_int)(structure, c"height".as_ptr(), &mut height);
        let edges = (watch.edges)(width.max(0) as u32, height.max(0) as u32);
        for (property, value) in ["left", "top", "right", "bottom"].into_iter().zip(edges) {
            set(gst, watch.element, property, &value.to_string());
        }
        GO_ON
    }
}

unsafe extern "C" fn picture_arrived(_: Object, _: Object, watch: *mut c_void) -> c_int {
    const NEVER_AGAIN: c_int = 2;
    // SAFETY: as above.
    unsafe { ((*watch.cast::<Watch>()).started)() };
    NEVER_AGAIN
}
