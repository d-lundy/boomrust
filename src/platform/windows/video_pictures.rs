//! Pictures from a video, for the window that trims one. Media Foundation reads them.

use std::{fs::File, path::Path};

use windows::{
    Win32::{
        Media::MediaFoundation::{
            IMFSample, IMFSourceReader, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE,
            MF_MT_MINIMUM_DISPLAY_APERTURE, MF_MT_SUBTYPE,
            MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
            MF_VERSION, MFCreateAttributes, MFCreateMediaType, MFCreateSourceReaderFromURL,
            MFMediaType_Video, MFSTARTUP_FULL, MFStartup, MFVideoArea, MFVideoFormat_RGB32,
        },
        System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
    },
    core::{GUID, HSTRING, Result as Answer},
};

use super::{system::reason, video::has_media_foundation};
use crate::core::{
    files,
    picture::Picture,
    trim::{Movie, Time},
};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
/// No recording has this many pictures between two that need no other. Then the file is odd.
const MOST_PICTURES: usize = 2000;

pub struct Video {
    reader: IMFSourceReader,
    /// How much later than the file says this Windows counts the times, in its units of 100 ns.
    late: i64,
    longest: u32,
}

impl Video {
    /// The pictures are at most `longest` pixels wide and high. It stays on the thread that opened it.
    pub fn open(path: &Path, longest: u32) -> Result<Self, String> {
        if !has_media_foundation() {
            return Err("To see the pictures, install the Media Feature Pack for Windows.".into());
        }
        let open = || -> Answer<IMFSourceReader> {
            // SAFETY: valid objects, and the values are the ones that Microsoft documents.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
                let mut options = None;
                MFCreateAttributes(&mut options, 1)?;
                let options = options.expect("given on success");
                options.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
                let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), &options)?;
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
                reader.SetCurrentMediaType(VIDEO, None, &kind)?;
                Ok(reader)
            }
        };
        let reader = open().map_err(|error| reason(&error))?;
        let mut video = Self {
            reader,
            late: 0,
            longest,
        };
        // If a file has its pictures in another order than they are shown, it also says how much earlier
        // they all are. Not every version of Windows heeds that.
        let first = File::open(path)
            .map_err(|error| files::reason(&error))
            .and_then(|mut file| Movie::read(&mut file));
        if let (Ok(movie), Ok((Some(_), time))) = (first, video.next()) {
            video.late = time - movie.starts()[0] / 100;
        }
        Ok(video)
    }

    /// The next picture, if there is one, and its time.
    fn next(&self) -> Answer<(Option<IMFSample>, i64)> {
        let (mut time, mut flags, mut sample) = (0, 0, None);
        // SAFETY: valid objects, and Windows writes each value.
        unsafe {
            self.reader.ReadSample(
                VIDEO,
                0,
                None,
                Some(&mut flags),
                Some(&mut time),
                Some(&mut sample),
            )?;
        }
        Ok((sample, time))
    }

    /// What the video shows at this time.
    pub fn picture(&mut self, at: Time) -> Result<Picture, String> {
        let found = self.find(at / 100).map_err(|error| reason(&error))?;
        let sample = found.ok_or("Windows found no picture there.")?;
        Ok(self.read(&sample)?.smaller(self.longest))
    }

    /// Windows goes to the last picture before it that needs no other. From there, one after the other.
    fn find(&self, at: i64) -> Answer<Option<IMFSample>> {
        let mut last = None;
        // Where it is late, the time of the last pictures lies behind the end, where Windows does not go.
        let start = at.min(at + self.late).max(0);
        let at = at + self.late;
        // SAFETY: valid objects, and an empty number means the usual unit of time.
        unsafe {
            self.reader
                .SetCurrentPosition(&GUID::zeroed(), &start.into())?;
        }
        for _ in 0..MOST_PICTURES {
            let (sample, time) = self.next()?;
            if sample.is_none() || (time > at && last.is_some()) {
                break;
            }
            last = sample;
        }
        Ok(last)
    }

    fn read(&self, sample: &IMFSample) -> Result<Picture, String> {
        let read = || -> Answer<_> {
            // SAFETY: the buffer is locked while its bytes are copied, and Windows says how many.
            unsafe {
                // It can change with the first picture.
                let kind = self.reader.GetCurrentMediaType(VIDEO)?;
                let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
                let stride = kind.GetUINT32(&MF_MT_DEFAULT_STRIDE)? as i32;
                // Encoders work in blocks. This is the part that a player shows.
                let mut shown = MFVideoArea::default();
                let place = std::slice::from_raw_parts_mut(
                    (&raw mut shown).cast::<u8>(),
                    size_of::<MFVideoArea>(),
                );
                let shown = kind
                    .GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, place, None)
                    .ok()
                    .map(|()| (shown.Area.cx as usize, shown.Area.cy as usize));
                let buffer = sample.ConvertToContiguousBuffer()?;
                let (mut start, mut length) = (std::ptr::null_mut(), 0);
                buffer.Lock(&mut start, None, Some(&mut length))?;
                let bytes = std::slice::from_raw_parts(start, length as usize).to_vec();
                buffer.Unlock()?;
                Ok((size, stride, shown, bytes))
            }
        };
        let (size, stride, shown, bytes) = read().map_err(|error| reason(&error))?;
        let (across, down) = ((size >> 32) as usize, size as u32 as usize);
        let (width, height) = shown.unwrap_or((across, down));
        let row = stride.unsigned_abs() as usize;
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            let y = if stride < 0 {
                down.saturating_sub(y + 1)
            } else {
                y
            };
            let line = bytes.get(y * row..).and_then(|rest| rest.get(..width * 4));
            for &[b, g, r, _] in line.unwrap_or_default().as_chunks::<4>().0 {
                rgba.extend([r, g, b, 255]);
            }
        }
        Picture::new(width as u32, height as u32, rgba)
    }
}
