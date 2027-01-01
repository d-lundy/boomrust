//! Makes the video: Windows.Graphics.Capture takes the pictures, Media Foundation writes the
//! file. All of it runs in the recorder's own process, see `recorder.rs`.

use std::{
    io::Read,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use windows::{
    Foundation::TypedEventHandler,
    Graphics::{
        Capture::{
            Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind,
            GraphicsCaptureItem, GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct3D::{D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{
                D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE, D3D11_BOX,
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE,
                D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING,
                D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
                ID3D11Texture2D,
            },
            Dxgi::{
                Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC},
                IDXGIDevice,
            },
            Gdi::HMONITOR,
        },
        Media::MediaFoundation::{
            CODECAPI_AVEncMPVGOPSize, IMF2DBuffer, IMFMediaBuffer, IMFMediaType, IMFSinkWriter,
            MF_LOW_LATENCY, MF_MT_AAC_PAYLOAD_TYPE, MF_MT_ALL_SAMPLES_INDEPENDENT,
            MF_MT_AUDIO_AVG_BYTES_PER_SECOND, MF_MT_AUDIO_BITS_PER_SAMPLE,
            MF_MT_AUDIO_BLOCK_ALIGNMENT, MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND,
            MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
            MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO,
            MF_MT_SUBTYPE, MF_MT_TRANSFER_FUNCTION, MF_MT_VIDEO_NOMINAL_RANGE,
            MF_MT_VIDEO_PRIMARIES, MF_MT_YUV_MATRIX, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
            MF_SINK_WRITER_D3D_MANAGER, MF_SINK_WRITER_DISABLE_THROTTLING, MF_VERSION,
            MFAudioFormat_AAC, MFAudioFormat_PCM, MFCreateAttributes, MFCreateDXGIDeviceManager,
            MFCreateDXGISurfaceBuffer, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
            MFCreateSinkWriterFromURL, MFMediaType_Audio, MFMediaType_Video, MFNominalRange_0_255,
            MFNominalRange_16_235, MFSTARTUP_FULL, MFStartup, MFVideoFormat_ARGB32,
            MFVideoFormat_H264, MFVideoInterlace_Progressive, MFVideoPrimaries_BT709,
            MFVideoTransFunc_709, MFVideoTransferMatrix_BT709, eAVEncH264VProfile_High,
        },
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{
            Com::{COINIT_MULTITHREADED, CoInitializeEx},
            LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
    },
    core::{Error, GUID, HSTRING, IInspectable, Interface, Result, factory, w},
};

use super::{sound::Sounds, system::reason, timing};
use crate::core::recording::Recording;

const FRAMES_PER_SECOND: u32 = 30;
/// A computer that is only busy goes on much sooner.
const LONGEST_PAUSE: Duration = Duration::from_secs(20);
/// How many pictures there are until one that needs no other. A trimmed video can begin only there.
const KEY_EVERY: u32 = FRAMES_PER_SECOND;
/// Media Foundation counts in 100 nanoseconds.
const SECOND: i64 = 10_000_000;

fn device(kind: D3D_DRIVER_TYPE) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    let video = match kind {
        D3D_DRIVER_TYPE_HARDWARE => D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
        _ => Default::default(),
    };
    // SAFETY: Windows writes both objects. Media Foundation uses them on its own threads.
    unsafe {
        D3D11CreateDevice(
            None,
            kind,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | video,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )?;
        let device: ID3D11Device = device.expect("given on success");
        let _ = device
            .cast::<ID3D11Multithread>()?
            .SetMultithreadProtected(true);
        Ok((device, context.expect("given on success")))
    }
}

/// Shows one display, picture after picture.
struct Screen {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    pool: Direct3D11CaptureFramePool,
    session: GraphicsCaptureSession,
    size: SizeInt32,
    is_gone: Arc<AtomicBool>,
    is_hardware: bool,
}

impl Screen {
    fn new(monitor: HMONITOR) -> Result<Self> {
        let (made, is_hardware) = match device(D3D_DRIVER_TYPE_HARDWARE) {
            Ok(made) => (made, true),
            Err(_) => (device(D3D_DRIVER_TYPE_WARP)?, false),
        };
        let (device, context) = made;
        let interop = factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
        // SAFETY: Windows checks the display's number.
        let item: GraphicsCaptureItem = unsafe { interop.CreateForMonitor(monitor)? };
        let is_gone = Arc::new(AtomicBool::new(false));
        let gone = is_gone.clone();
        item.Closed(&TypedEventHandler::new(move |_, _| {
            gone.store(true, Ordering::Relaxed);
            Ok(())
        }))?;
        // SAFETY: a valid device.
        let shared: IInspectable =
            unsafe { CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)? };
        let size = item.Size()?;
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &shared.cast::<IDirect3DDevice>()?,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )?;
        let session = pool.CreateCaptureSession(&item)?;
        // Windows 11 can leave out the yellow frame around the display. Windows 10 can't.
        if let Ok(asking) =
            GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
        {
            let _ = asking.join();
        }
        let _ = session.SetIsBorderRequired(false);
        Ok(Self {
            device,
            context,
            pool,
            session,
            size,
            is_gone,
            is_hardware,
        })
    }

    fn texture(&self, what: &Recording, is_readable: bool) -> Result<ID3D11Texture2D> {
        let (usage, bind, access) = if is_readable {
            (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0)
        } else {
            let bind = D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0;
            (D3D11_USAGE_DEFAULT, bind, 0)
        };
        let how = D3D11_TEXTURE2D_DESC {
            Width: what.pixels.0,
            Height: what.pixels.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: usage,
            BindFlags: bind as u32,
            CPUAccessFlags: access as u32,
            MiscFlags: 0,
        };
        let mut texture = None;
        // SAFETY: the description is complete.
        unsafe {
            self.device
                .CreateTexture2D(&how, None, Some(&mut texture))?
        };
        Ok(texture.expect("given on success"))
    }

    /// The selected part of the newest picture, or `None` if nothing changed.
    fn next(&self, what: &Recording, is_readable: bool) -> Result<Option<ID3D11Texture2D>> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else {
            return Ok(None);
        };
        let texture = self.texture(what, is_readable)?;
        let (left, top) = (what.left as u32, what.top as u32);
        let part = D3D11_BOX {
            left,
            top,
            front: 0,
            right: left + what.pixels.0,
            bottom: top + what.pixels.1,
            back: 1,
        };
        // SAFETY: the part lies inside the picture, which `record` checks.
        unsafe {
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let whole: ID3D11Texture2D = access.GetInterface()?;
            self.context
                .CopySubresourceRegion(&texture, 0, 0, 0, 0, &whole, 0, Some(&part));
        }
        let _ = frame.Close();
        Ok(Some(texture))
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn pair(high: u32, low: u32) -> u64 {
    u64::from(high) << 32 | u64::from(low)
}

/// Bits for each second. Enough for sharp letters, and more for larger pictures.
fn bits((width, height): (u32, u32)) -> u32 {
    let pixels = u64::from(width) * u64::from(height) * u64::from(FRAMES_PER_SECOND);
    (pixels / 10).clamp(2_000_000, 40_000_000) as u32
}

struct File {
    writer: IMFSinkWriter,
    video: u32,
    sound: Option<u32>,
    /// Whether pictures stay in the graphics card.
    is_quick: bool,
}

impl File {
    fn new(path: &Path, what: &Recording, screen: &Screen, is_quick: bool) -> Result<Self> {
        // SAFETY: every object is valid, and the values are the ones Microsoft documents.
        unsafe {
            let mut options = None;
            MFCreateAttributes(&mut options, 4)?;
            let options = options.expect("given on success");
            // Without this, a screen that stands still would hold up the sound.
            options.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            options.SetUINT32(&MF_LOW_LATENCY, 0)?;
            if is_quick {
                let (mut token, mut manager) = (0, None);
                MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
                let manager = manager.expect("given on success");
                manager.ResetDevice(&screen.device, token)?;
                options.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &manager)?;
                options.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
            }
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &options)?;

            let to = video_type(what, &MFVideoFormat_H264)?;
            to.SetUINT32(&MF_MT_AVG_BITRATE, bits(what.pixels))?;
            to.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
            to.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
            to.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
            let video = writer.AddStream(&to)?;
            let from = video_type(what, &MFVideoFormat_ARGB32)?;
            from.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_0_255.0 as u32)?;
            from.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
            // From the top down.
            from.SetUINT32(&MF_MT_DEFAULT_STRIDE, what.pixels.0 * 4)?;
            let mut how = None;
            MFCreateAttributes(&mut how, 1)?;
            let how = how.expect("given on success");
            how.SetUINT32(&CODECAPI_AVEncMPVGOPSize, KEY_EVERY)?;
            // An encoder may not know this, and then it decides by itself.
            writer
                .SetInputMediaType(video, &from, &how)
                .or_else(|_| writer.SetInputMediaType(video, &from, None))?;

            let sound = if what.sound || what.microphone {
                let to = sound_type(&MFAudioFormat_AAC)?;
                to.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
                to.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
                let sound = writer.AddStream(&to)?;
                let from = sound_type(&MFAudioFormat_PCM)?;
                from.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                from.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 48_000 * 4)?;
                writer.SetInputMediaType(sound, &from, None)?;
                Some(sound)
            } else {
                None
            };
            writer.BeginWriting()?;
            Ok(Self {
                writer,
                video,
                sound,
                is_quick,
            })
        }
    }

    fn write(&self, stream: u32, buffer: &IMFMediaBuffer, start: i64, length: i64) -> Result<()> {
        // SAFETY: the buffer is complete.
        unsafe {
            let sample = MFCreateSample()?;
            sample.AddBuffer(buffer)?;
            sample.SetSampleTime(start)?;
            sample.SetSampleDuration(length)?;
            self.writer.WriteSample(stream, &sample)
        }
    }

    fn picture(
        &self,
        screen: &Screen,
        what: &Recording,
        picture: &ID3D11Texture2D,
        start: i64,
        length: i64,
    ) -> Result<()> {
        // SAFETY: the texture is valid. The memory is as long as all rows together.
        unsafe {
            if self.is_quick {
                let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, picture, 0, false)?;
                let length_of = buffer.cast::<IMF2DBuffer>()?.GetContiguousLength()?;
                buffer.SetCurrentLength(length_of)?;
                return self.write(self.video, &buffer, start, length);
            }
            let row = what.pixels.0 as usize * 4;
            let all = row * what.pixels.1 as usize;
            let buffer = MFCreateMemoryBuffer(all as u32)?;
            let mut from = D3D11_MAPPED_SUBRESOURCE::default();
            screen
                .context
                .Map(picture, 0, D3D11_MAP_READ, 0, Some(&mut from))?;
            let mut to = std::ptr::null_mut();
            let locked = buffer.Lock(&mut to, None, None);
            if locked.is_ok() {
                for line in 0..what.pixels.1 as usize {
                    let from = from.pData.cast::<u8>().add(line * from.RowPitch as usize);
                    std::ptr::copy_nonoverlapping(from, to.add(line * row), row);
                }
                let _ = buffer.Unlock();
            }
            screen.context.Unmap(picture, 0);
            locked?;
            buffer.SetCurrentLength(all as u32)?;
            self.write(self.video, &buffer, start, length)
        }
    }

    /// `samples` are left and right in turn, at 48 kHz.
    fn sound(&self, samples: &[i16], first: i64) -> Result<()> {
        let Some(stream) = self.sound.filter(|_| !samples.is_empty()) else {
            return Ok(());
        };
        let bytes = size_of_val(samples);
        // SAFETY: the memory is as long as the samples.
        unsafe {
            let buffer = MFCreateMemoryBuffer(bytes as u32)?;
            let mut to = std::ptr::null_mut();
            buffer.Lock(&mut to, None, None)?;
            std::ptr::copy_nonoverlapping(samples.as_ptr().cast(), to, bytes);
            buffer.Unlock()?;
            buffer.SetCurrentLength(bytes as u32)?;
            let time = |sample: i64| sample * SECOND / 48_000;
            let last = first + samples.len() as i64 / 2;
            self.write(stream, &buffer, time(first), time(last) - time(first))
        }
    }
}

fn video_type(what: &Recording, format: &GUID) -> Result<IMFMediaType> {
    // SAFETY: plain values.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, format)?;
        kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(what.pixels.0, what.pixels.1))?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, pair(FRAMES_PER_SECOND, 1))?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
        Ok(kind)
    }
}

fn sound_type(format: &GUID) -> Result<IMFMediaType> {
    // SAFETY: plain values.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        kind.SetGUID(&MF_MT_SUBTYPE, format)?;
        kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 48_000)?;
        kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        Ok(kind)
    }
}

/// Some editions of Windows come without it.
pub(super) fn has_media_foundation() -> bool {
    [w!("mfplat.dll"), w!("mfreadwrite.dll")]
        .into_iter()
        // SAFETY: constant names, and only from the system's folder.
        .all(|name| unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_ok())
}

/// Records until the input of this process ends.
pub fn record(
    what: &Recording,
    path: &Path,
    started: impl FnOnce(),
) -> std::result::Result<(), String> {
    if !has_media_foundation() {
        return Err(
            "This Windows comes without media features. Turn on the Media Feature Pack \
                    under Optional features in Settings."
                .into(),
        );
    }
    // SAFETY: plain values. It lasts until the process ends.
    let set_up = unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED)
            .ok()
            .and_then(|()| MFStartup(MF_VERSION, MFSTARTUP_FULL))
    };
    set_up.map_err(|error| reason(&error))?;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    thread::spawn(move || {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        stopped.store(true, Ordering::Relaxed);
    });
    let mut sounds = Sounds::new(what.sound, what.microphone)?;
    has_room(path)?;
    make(what, path, &mut sounds, &stop, started).map_err(|error| why(&error))?
}

/// Why it ended early is inside. A failure of Windows is outside.
fn make(
    what: &Recording,
    path: &Path,
    sounds: &mut Sounds,
    stop: &AtomicBool,
    started: impl FnOnce(),
) -> Result<std::result::Result<(), String>> {
    let screen = Screen::new(HMONITOR(what.display as usize as *mut _))?;
    screen.session.SetIsCursorCaptureEnabled(what.pointer)?;
    let right = what.left as u32 + what.pixels.0;
    let bottom = what.top as u32 + what.pixels.1;
    if right > screen.size.Width as u32 || bottom > screen.size.Height as u32 {
        return Ok(Err("The area is not on the display any more.".into()));
    }
    // The graphics card does it with far less work. Where it can't, the processor does.
    let quick = match screen.is_hardware {
        true => File::new(path, what, &screen, true).ok(),
        false => None,
    };
    let file = match quick {
        Some(file) => file,
        None => File::new(path, what, &screen, false)?,
    };
    screen.session.StartCapture()?;

    let pause = Duration::from_secs(1) / FRAMES_PER_SECOND;
    let mut waiting: Option<(ID3D11Texture2D, i64)> = None;
    let mut started = Some(started);
    let mut start = Instant::now();
    let mut next = start;
    let mut room_at = start;
    let mut written = 0;
    let first_by = start + Duration::from_secs(5);
    // Until when there are pictures and sound.
    let mut until = 0;
    let mut round = || loop {
        thread::sleep(next.saturating_duration_since(Instant::now()));
        let woke = Instant::now();
        if woke - next > LONGEST_PAUSE {
            // Nobody wants hours of a still picture, and they would not fit into the memory.
            return Ok(Err("The computer was asleep.".into()));
        }
        next = (next + pause).max(woke);
        if woke >= room_at {
            room_at = woke + Duration::from_secs(1);
            if let Err(reason) = has_room(path) {
                return Ok(Err(reason));
            }
        }
        let picture = screen.next(what, !file.is_quick)?;
        if let Some(started) = started.take_if(|_| picture.is_some()) {
            start = Instant::now();
            sounds.begin(timing::now());
            started();
        }
        let now = (start.elapsed().as_nanos() / 100) as i64;
        until = now;
        // Players stop at the last picture, so one that stands still is written again.
        let picture = picture.or_else(|| {
            let (old, since) = waiting.as_ref()?;
            (now - since >= SECOND).then(|| old.clone())
        });
        if let Some(picture) = picture
            && let Some((old, since)) = waiting.replace((picture, now))
        {
            file.picture(&screen, what, &old, since, now - since)?;
        }
        if waiting.is_some() {
            sounds.listen();
            // Sound arrives a little late.
            let samples = sounds.mix((now - SECOND / 10) * 48_000 / SECOND);
            file.sound(&samples, written)?;
            written += samples.len() as i64 / 2;
        } else if Instant::now() > first_by {
            return Ok(Err("Windows sent no picture of the display.".into()));
        }
        if screen.is_gone.load(Ordering::Relaxed) {
            return Ok(Err("The display was turned off or unplugged.".into()));
        }
        if stop.load(Ordering::Relaxed) {
            return Ok(Ok(()));
        }
    };
    let end = match round() {
        Ok(end) => end,
        // What is there can still be played, if the writer gets to its last step.
        Err(error) if waiting.is_some() => Err(why(&error)),
        Err(error) => return Err(error),
    };
    if let Some((last, since)) = waiting {
        let now = until;
        let length = (now - since).max(SECOND / i64::from(FRAMES_PER_SECOND));
        let picture = file.picture(&screen, what, &last, since, length);
        sounds.listen();
        let sound = file.sound(&sounds.mix(now * 48_000 / SECOND), written);
        // SAFETY: a valid object, used for the last time.
        unsafe { file.writer.Finalize()? };
        let last = picture.and(sound).map_err(|error| why(&error));
        return Ok(end.and(last));
    }
    Ok(end)
}

fn why(error: &Error) -> String {
    if error.message().is_empty() {
        format!("Windows reports error {:08x}.", error.code().0)
    } else {
        reason(error)
    }
}

/// Stops before the disk is full, because the list of the pictures is written last.
fn has_room(path: &Path) -> std::result::Result<(), String> {
    const LEAST: u64 = 32 << 20;
    let folder = HSTRING::from(path.parent().unwrap_or(path));
    let mut free = 0;
    // SAFETY: the text ends with a zero, and the number lives as long as the call.
    let answer = unsafe { GetDiskFreeSpaceExW(&folder, Some(&mut free), None, None) };
    if answer.is_ok() && free < LEAST {
        return Err("The disk is full.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larger_videos_get_more_bits() {
        assert_eq!(bits((100, 100)), 2_000_000);
        assert_eq!(bits((1920, 1080)), 6_220_800);
        assert_eq!(bits((9000, 9000)), 40_000_000);
        assert_eq!(pair(1, 2), 0x1_0000_0002);
    }
}
