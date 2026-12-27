//! What the computer plays and what the microphone hears, mixed into one track.

use windows::{
    Win32::{
        Foundation::E_ACCESSDENIED,
        Media::Audio::{
            AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_LOOPBACK,
            AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioCaptureClient, IAudioClient,
            IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eCapture, eConsole, eRender,
        },
        Media::Multimedia::WAVE_FORMAT_IEEE_FLOAT,
        System::Com::{CLSCTX_ALL, CoCreateInstance},
    },
    core::Result,
};

use super::system::reason;

const RATE: i64 = 48_000;

/// Left and right in turn, from a place in the recording on.
#[derive(Default)]
struct Track {
    first: i64,
    samples: Vec<f32>,
}

impl Track {
    fn end(&self) -> i64 {
        self.first + self.samples.len() as i64 / 2
    }

    /// `at` is when the sound was heard. Small differences are only the clock's.
    fn add(&mut self, at: i64, mut samples: &[f32]) {
        const LOOSE: i64 = RATE / 50;
        let gap = at - self.end();
        if gap > LOOSE {
            let silence = self.samples.len() + gap as usize * 2;
            self.samples.resize(silence, 0.0);
        } else if gap < -LOOSE {
            // It was before the start, or the clock jumped.
            let double = (-gap as usize * 2).min(samples.len());
            samples = &samples[double..];
        }
        self.samples.extend_from_slice(samples);
    }

    /// Adds everything before `until` to `mixed`, which begins at the same place.
    fn take(&mut self, mixed: &mut [f32]) {
        let count = mixed.len().min(self.samples.len());
        for (to, from) in mixed.iter_mut().zip(self.samples.drain(..count)) {
            *to += from;
        }
        self.first += mixed.len() as i64 / 2;
    }
}

struct Source {
    is_microphone: bool,
    client: IAudioClient,
    capture: IAudioCaptureClient,
    track: Track,
}

impl Source {
    fn open(is_microphone: bool) -> Result<(IAudioClient, IAudioCaptureClient)> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT as u16,
            nChannels: 2,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 8,
            nBlockAlign: 8,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        let (flow, loopback) = match is_microphone {
            true => (eCapture, 0),
            false => (eRender, AUDCLNT_STREAMFLAGS_LOOPBACK),
        };
        let convert = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // SAFETY: the format is complete, and the other values are the documented ones.
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(flow, eConsole)?;
            let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
            client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                loopback | convert,
                // Half a second, so that a busy computer loses nothing.
                5_000_000,
                0,
                &format,
                None,
            )?;
            let capture = client.GetService()?;
            client.Start()?;
            Ok((client, capture))
        }
    }

    fn new(is_microphone: bool) -> Result<Self> {
        let (client, capture) = Self::open(is_microphone)?;
        Ok(Self {
            is_microphone,
            client,
            capture,
            track: Track::default(),
        })
    }

    /// Reads everything that has arrived. `start` is on the clock of `timing::now`.
    fn listen(&mut self, start: u64) -> Result<()> {
        // SAFETY: Windows says how long its memory is, and it is given back each time.
        unsafe {
            while self.capture.GetNextPacketSize()? > 0 {
                let (mut data, mut count, mut flags, mut time) = (std::ptr::null_mut(), 0, 0, 0);
                self.capture
                    .GetBuffer(&mut data, &mut count, &mut flags, None, Some(&mut time))?;
                let at = (time as i64 - (start / 100) as i64) * RATE / 10_000_000;
                let length = count as usize * 2;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null() {
                    self.track.add(at, &vec![0.0; length]);
                } else {
                    let samples = std::slice::from_raw_parts(data.cast::<f32>(), length);
                    self.track.add(at, samples);
                }
                self.capture.ReleaseBuffer(count)?;
            }
        }
        Ok(())
    }
}

impl Drop for Source {
    fn drop(&mut self) {
        // SAFETY: a valid object.
        let _ = unsafe { self.client.Stop() };
    }
}

pub struct Sounds {
    sources: Vec<Source>,
    start: u64,
    mixed: i64,
}

impl Sounds {
    pub fn new(computer: bool, microphone: bool) -> std::result::Result<Self, String> {
        let mut sources = Vec::new();
        if computer {
            let source = Source::new(false)
                .map_err(|error| format!("The PC's sound can't be recorded. {}", reason(&error)))?;
            sources.push(source);
        }
        if microphone {
            let source = Source::new(true).map_err(|error| {
                if error.code() == E_ACCESSDENIED {
                    "Windows does not let boomrust use the microphone. In Settings, open Privacy & \
                     security, then Microphone, and let desktop apps use it."
                        .to_string()
                } else {
                    format!("The microphone can't be used. {}", reason(&error))
                }
            })?;
            sources.push(source);
        }
        Ok(Self {
            sources,
            start: 0,
            mixed: 0,
        })
    }

    /// The first picture was taken at this time.
    pub fn begin(&mut self, start: u64) {
        self.start = start;
    }

    pub fn listen(&mut self) {
        let start = self.start;
        for source in &mut self.sources {
            if source.listen(start).is_err()
                // Perhaps the headphones were unplugged. Then another device is the usual one.
                && let Ok((client, capture)) = Source::open(source.is_microphone)
            {
                (source.client, source.capture) = (client, capture);
            }
        }
    }

    /// Everything up to a sample that was not mixed before.
    pub fn mix(&mut self, until: i64) -> Vec<i16> {
        let count = (until - self.mixed).max(0) as usize;
        if self.sources.is_empty() || count == 0 {
            return Vec::new();
        }
        self.mixed += count as i64;
        let mut mixed = vec![0.0; count * 2];
        for source in &mut self.sources {
            source.track.take(&mut mixed);
        }
        let to_whole = |sample: f32| (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        mixed.into_iter().map(to_whole).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sound_stays_where_it_was_heard() {
        let mut track = Track::default();
        // Two samples were before the start, and a little is only the clock's.
        track.add(-2000, &vec![0.5; 2010 * 2]);
        assert_eq!(track.samples.len(), 20);
        track.add(15, &[0.25; 2]);
        assert_eq!(track.end(), 11);
        // After a pause there is silence.
        track.add(5000, &[1.0; 4]);
        assert_eq!((track.end(), track.samples[9998]), (5002, 0.0));
        let mut mixed = vec![0.5; 20];
        track.take(&mut mixed);
        assert_eq!((mixed[0], track.first), (1.0, 10));
        // More than there is: the rest stays silent.
        let mut long = vec![0.0; 20_000];
        track.take(&mut long);
        assert_eq!((long[0], long[9980], long[19_999]), (0.25, 1.0, 0.0));
        assert_eq!((track.first, track.samples.len()), (10_010, 0));
    }
}
