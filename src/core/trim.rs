//! Cuts the beginning and the end off an MP4 video. The pictures are not encoded again, so it is fast
//! and nothing gets worse.
//!
//! What is cut off is gone from the file. A video can begin only at a picture that needs no earlier one,
//! so the cuts are at the places that `starts` and `ends` give. Many programs would cut anywhere and hide
//! the rest, but then others can still find it. If another program did that before, what it hid stays
//! hidden.

use std::{
    fs::{self, File},
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

use super::files;

/// More than ten hours of sound and pictures. The list of a file could say any number.
const MOST_SAMPLES: usize = 2_000_000;
/// The list of all pictures and where they are.
const LARGEST_LIST: u64 = 128 * 1024 * 1024;
const MOST_TRACKS: usize = 8;

/// In billionths of a second, from the start of the video.
pub type Time = i64;
const SECOND: i128 = 1_000_000_000;

const BROKEN: &str = "This video is damaged, or of a kind that boomrust can't trim.";

/// A picture, or a piece of sound.
#[derive(Clone, Copy, Debug)]
struct Sample {
    offset: u64,
    size: u32,
    /// When it is decoded, in the track's own time.
    decode: i64,
    /// How much later it is shown.
    delay: i32,
    length: u32,
    /// It needs no earlier one.
    is_key: bool,
}

impl Sample {
    fn shown(&self) -> i64 {
        self.decode + i64::from(self.delay)
    }
}

struct Track {
    is_video: bool,
    /// How many units its time has in a second.
    scale: u32,
    /// What to subtract from the track's time to get the time of the video, in billionths.
    shift: i128,
    /// From when to when it is shown, in its own time. The file can hide something before and after.
    seen: (i64, i64),
    samples: Vec<Sample>,
    // These boxes go to the new file with nothing but their lengths changed.
    header: Vec<u8>,
    media_header: Vec<u8>,
    handler: Vec<u8>,
    /// What `minf` has besides the list of samples.
    about: Vec<u8>,
    description: Vec<u8>,
}

impl Track {
    fn time(&self, own: i64) -> Time {
        let time = i128::from(own) * SECOND / i128::from(self.scale) - self.shift;
        time.clamp(i64::MIN.into(), i64::MAX.into()) as Time
    }
}

/// What a video file says about its pictures and its sound.
pub struct Movie {
    kind: Vec<u8>,
    header: Vec<u8>,
    scale: u32,
    tracks: Vec<Track>,
    starts: Vec<Time>,
    ends: Vec<Time>,
}

impl Movie {
    pub fn read(file: &mut (impl Read + Seek)) -> Result<Self, String> {
        let whole = file.seek(SeekFrom::End(0)).map_err(reason)?;
        let (mut kind, mut list) = (None, None);
        let mut at = 0;
        while whole - at >= 8 && list.is_none() {
            let (name, head, size) = head_at(file, at, whole)?;
            let load = |file: &mut _| read_part(file, at + head, size - head);
            match &name {
                b"ftyp" if size < 1024 => kind = Some(load(file)?),
                b"moov" if size <= LARGEST_LIST => list = Some(load(file)?),
                _ => {}
            }
            at += size;
        }
        let list = list.ok_or(BROKEN)?;
        Self::understand(kind.ok_or(BROKEN)?, &list, whole).ok_or_else(|| BROKEN.into())
    }

    fn understand(kind: Vec<u8>, list: &[u8], whole: u64) -> Option<Self> {
        let header = child(list, b"mvhd")?.to_vec();
        let scale = number(&header, if is_long(&header)? { 20 } else { 12 })?;
        if scale == 0 {
            return None;
        }
        let mut tracks = Vec::new();
        for (name, body) in boxes(list) {
            // Then the pictures are described in pieces all over the file.
            if name == *b"mvex" {
                return None;
            }
            if name == *b"trak"
                && let Some(track) = track(body, scale, whole)?
            {
                tracks.push(track);
            }
        }
        let videos = tracks.iter().filter(|track| track.is_video).count();
        if videos != 1 || tracks.len() > MOST_TRACKS {
            return None;
        }
        let video = tracks.iter().find(|track| track.is_video)?;
        let (starts, ends) = cuts(video);
        if starts.is_empty() {
            return None;
        }
        Some(Self {
            kind,
            header,
            scale,
            tracks,
            starts,
            ends,
        })
    }

    /// How wide and high it is shown.
    pub fn size(&self) -> Option<(u32, u32)> {
        let header = &self.tracks.iter().find(|track| track.is_video)?.header;
        // Two numbers at the end, in parts of 65536.
        let (rest, height) = header.split_last_chunk::<4>()?;
        let (_, width) = rest.split_last_chunk::<4>()?;
        let side = |bytes: &[u8; 4]| u32::from_be_bytes(*bytes) >> 16;
        Some((side(width), side(height))).filter(|(width, height)| *width > 0 && *height > 0)
    }

    pub fn length(&self) -> Time {
        self.ends.last().copied().unwrap_or_default()
    }

    /// Where the video can begin. There is at least one.
    pub fn starts(&self) -> &[Time] {
        &self.starts
    }

    /// Where it can end. The last one is the end of the video.
    pub fn ends(&self) -> &[Time] {
        &self.ends
    }

    /// Writes a new file next to the old one, and never replaces any.
    pub fn save_beside(&self, path: &Path, from: Time, to: Time) -> Result<PathBuf, String> {
        let mut old = File::open(path).map_err(reason)?;
        let folder = path.parent().ok_or("This is not a file path.")?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let (new, file) = files::create_new(folder, &format!("{name} trimmed"), files::VIDEO)?;
        let mut out = BufWriter::new(file);
        self.write(from, to, &mut old, &mut out)
            .and_then(|()| out.flush().map_err(reason))
            .inspect_err(|_| {
                // Do not leave half a video behind.
                let _ = fs::remove_file(&new);
            })?;
        Ok(new)
    }

    /// Writes what is between the two places, which are from `starts` and `ends`.
    pub fn write(
        &self,
        from: Time,
        to: Time,
        file: &mut (impl Read + Seek),
        out: &mut impl Write,
    ) -> Result<(), String> {
        if !self.starts.contains(&from) || !self.ends.contains(&to) || from >= to {
            return Err("The video can't be cut there.".into());
        }
        let parts: Vec<&[Sample]> = (self.tracks.iter())
            .map(|track| part(track, from, to))
            .collect();
        // All pieces in the order of the old file, so that sound and pictures stay close together.
        let mut order: Vec<(u64, u32, usize, usize)> = Vec::new();
        for (track, part) in parts.iter().enumerate() {
            let pieces = part.iter().enumerate();
            order.extend(pieces.map(|(at, one)| (one.offset, one.size, track, at)));
        }
        order.sort_unstable();
        let content: u64 = order.iter().map(|one| u64::from(one.1)).sum();

        let kind = boxed(b"ftyp", &[&self.kind]);
        // How long the list is does not depend on the places in it.
        let mut places: Vec<Vec<u64>> = parts.iter().map(|part| vec![0; part.len()]).collect();
        let length = self.list(from, to, &parts, &places).len() as u64;
        let mut at = kind.len() as u64 + length + 16;
        for &(_, size, track, piece) in &order {
            places[track][piece] = at;
            at += u64::from(size);
        }
        let list = self.list(from, to, &parts, &places);
        debug_assert_eq!(list.len() as u64, length);
        out.write_all(&kind).map_err(reason)?;
        out.write_all(&list).map_err(reason)?;
        // One means that the real size follows as eight bytes.
        out.write_all(&[0, 0, 0, 1]).map_err(reason)?;
        out.write_all(b"mdat").map_err(reason)?;
        out.write_all(&(content + 16).to_be_bytes())
            .map_err(reason)?;

        let mut pieces = order.iter().peekable();
        while let Some(&(start, size, ..)) = pieces.next() {
            let mut end = start + u64::from(size);
            while let Some(next) = pieces.next_if(|next| next.0 == end) {
                end += u64::from(next.1);
            }
            file.seek(SeekFrom::Start(start)).map_err(reason)?;
            let copied = io::copy(&mut file.by_ref().take(end - start), out).map_err(reason)?;
            if copied != end - start {
                return Err(BROKEN.into());
            }
        }
        out.flush().map_err(reason)
    }

    fn list(&self, from: Time, to: Time, parts: &[&[Sample]], places: &[Vec<u64>]) -> Vec<u8> {
        let length = in_scale(to - from, self.scale);
        let mut header = self.header.clone();
        set_length(&mut header, 16, 24, length);
        let mut all = vec![boxed(b"mvhd", &[&header])];
        for ((track, part), places) in self.tracks.iter().zip(parts).zip(places) {
            // A track without anything would confuse some programs.
            if !part.is_empty() {
                all.push(self.track(track, part, places, from, length));
            }
        }
        boxed(b"moov", &all.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }

    fn track(
        &self,
        track: &Track,
        part: &[Sample],
        places: &[u64],
        from: Time,
        length: u64,
    ) -> Vec<u8> {
        let mut header = track.header.clone();
        set_length(&mut header, 20, 28, length);
        let own: u64 = part.iter().map(|one| u64::from(one.length)).sum();
        let mut media_header = track.media_header.clone();
        set_length(&mut media_header, 16, 24, own);

        // When it is shown: maybe nothing at first, and then everything.
        let first = part.iter().map(Sample::shown).min().unwrap_or(0);
        let begin = first.max(track.seen.0);
        let wait = in_scale((track.time(begin) - from).max(0), self.scale).min(length);
        let mut edits = Vec::new();
        let mut count = 0u32;
        let mut edit = |length: u64, start: i64| {
            count += 1;
            edits.extend(length.to_be_bytes());
            edits.extend(start.to_be_bytes());
            edits.extend([0, 1, 0, 0]);
        };
        if wait > 0 {
            edit(wait, -1);
        }
        // Sound can end a little before the pictures.
        let end = (part.iter().map(|one| one.shown() + i64::from(one.length))).max();
        let end = end.unwrap_or(0).min(track.seen.1);
        let rest = in_scale((track.time(end) - from).max(0), self.scale);
        let rest = rest.min(length).saturating_sub(wait).max(1);
        // An edit can't start before the first one is decoded. Then all are shown later instead.
        let early = (part[0].decode - first).max(0);
        edit(rest, begin + early - part[0].decode);
        let edits = boxed(b"elst", &[&[1, 0, 0, 0], &count.to_be_bytes(), &edits]);

        let lengths = runs(part.iter().map(|one| one.length));
        let mut samples = vec![
            boxed(b"stsd", &[&track.description]),
            table(b"stts", 0, &lengths),
        ];
        let delays = part.iter().map(|one| i64::from(one.delay) + early);
        let delays: Vec<i32> = delays
            .map(|delay| delay.clamp(i32::MIN.into(), i32::MAX.into()) as i32)
            .collect();
        if delays.iter().any(|delay| *delay != 0) {
            let delays = runs(delays.iter().map(|delay| *delay as u32));
            // Version 1 allows numbers below zero.
            samples.push(table(b"ctts", 1, &delays));
        }
        if part.iter().any(|one| !one.is_key) {
            let keys = part.iter().zip(1u32..).filter(|(one, _)| one.is_key);
            let keys: Vec<[u32; 1]> = keys.map(|(_, number)| [number]).collect();
            samples.push(table(b"stss", 0, &keys));
        }
        // Each sample is a chunk of its own.
        samples.push(table(b"stsc", 0, &[[1, 1, 1]]));
        let sizes: Vec<u8> = part.iter().flat_map(|one| one.size.to_be_bytes()).collect();
        let count = (part.len() as u32).to_be_bytes();
        samples.push(boxed(b"stsz", &[&[0; 8], &count, &sizes]));
        let offsets: Vec<u8> = places.iter().flat_map(|at| at.to_be_bytes()).collect();
        samples.push(boxed(b"co64", &[&[0; 4], &count, &offsets]));
        let samples = samples.iter().map(Vec::as_slice).collect::<Vec<_>>();

        let about = boxed(b"minf", &[&track.about, &boxed(b"stbl", &samples)]);
        let media = boxed(
            b"mdia",
            &[
                &boxed(b"mdhd", &[&media_header]),
                &boxed(b"hdlr", &[&track.handler]),
                &about,
            ],
        );
        let header = boxed(b"tkhd", &[&header]);
        boxed(b"trak", &[&header, &boxed(b"edts", &[&edits]), &media])
    }
}

/// The nearest of some places, which are sorted.
pub fn nearest(places: &[Time], to: Time) -> Option<Time> {
    let at = places.partition_point(|place| *place < to);
    let around = [at.checked_sub(1), Some(at)];
    let around = around.into_iter().flatten().filter_map(|at| places.get(at));
    around.copied().min_by_key(|place| place.abs_diff(to))
}

/// The places between two samples, and at the end, where nothing earlier is shown after something later:
/// how many samples are before it, and the times that are shown around it.
fn gaps(samples: &[Sample]) -> impl Iterator<Item = (usize, i64, i64)> {
    // The first time that is shown from here on, for each sample.
    let mut later = vec![i64::MAX; samples.len() + 1];
    for (at, one) in samples.iter().enumerate().rev() {
        later[at] = later[at + 1].min(one.shown());
    }
    let mut before = i64::MIN;
    samples.iter().enumerate().filter_map(move |(at, one)| {
        let gap = (later[at] > before).then_some((at, before, later[at]));
        before = before.max(one.shown());
        gap
    })
}

/// The samples that need no earlier one, and before which nothing later is shown.
fn beginnings(samples: &[Sample]) -> impl Iterator<Item = (usize, i64)> {
    gaps(samples).filter_map(|(at, _, next)| {
        let one = &samples[at];
        (one.is_key && one.shown() == next).then_some((at, next))
    })
}

/// Where a video can begin and end without anything that nobody sees, except what is hidden already.
fn cuts(video: &Track) -> (Vec<Time>, Vec<Time>) {
    let samples = &video.samples;
    let (first, last) = video.seen;
    let (mut starts, mut ends) = (Vec::new(), Vec::new());
    for (_, shown) in beginnings(samples) {
        // What is shown first may need pictures that are hidden.
        let shown = shown.max(first);
        if shown < last {
            starts.push(video.time(shown));
        }
    }
    let places = gaps(samples).filter(|(at, ..)| *at > 0);
    ends.extend((places.map(|(.., next)| next)).filter(|next| (first + 1..last).contains(next)));
    let end = (samples
        .iter()
        .map(|one| one.shown() + i64::from(one.length)))
    .max();
    // In a damaged file, it can end before the part that is shown.
    ends.extend(end.map(|end| end.min(last).max(first)));
    let mut ends: Vec<Time> = ends.into_iter().map(|end| video.time(end)).collect();
    // Times that are too close to tell apart.
    starts.dedup();
    ends.dedup();
    (starts, ends)
}

/// Pictures between the cuts, or the pieces of sound that are completely between them.
fn part(track: &Track, from: Time, to: Time) -> &[Sample] {
    let samples = &track.samples;
    let (seen, hidden) = track.seen;
    let (first, last) = if track.is_video {
        // If the file hides the beginning, it is before `from`. Maybe not even one picture begins between
        // the cuts, because the one before is still shown.
        let mut first = None;
        for (at, shown) in beginnings(samples) {
            let start = track.time(shown);
            if start <= from {
                first = Some(at);
            }
            if start >= from {
                break;
            }
        }
        let is_in = |one: &Sample| one.shown() < hidden && track.time(one.shown()) < to;
        (first, samples.iter().rposition(is_in))
    } else {
        let is_in = |one: &Sample| {
            let end = one.shown() + i64::from(one.length);
            (seen..hidden).contains(&one.shown())
                && track.time(one.shown()) >= from
                && track.time(end) <= to
        };
        let mut all = samples.iter();
        (all.position(is_in), samples.iter().rposition(is_in))
    };
    match (first, last) {
        (Some(first), Some(last)) if first <= last => &samples[first..=last],
        _ => &[],
    }
}

fn track(body: &[u8], movie_scale: u32, whole: u64) -> Option<Option<Track>> {
    let media = child(body, b"mdia")?;
    let handler = child(media, b"hdlr")?;
    let is_video = match handler.get(8..12)? {
        b"vide" => true,
        b"soun" => false,
        // Such as the time of day. No player shows it.
        _ => return Some(None),
    };
    let media_header = child(media, b"mdhd")?;
    let scale = number(media_header, if is_long(media_header)? { 20 } else { 12 })?;
    if scale == 0 {
        return None;
    }
    let header = child(body, b"tkhd")?;
    is_long(header)?;
    let about = child(media, b"minf")?;
    let table = child(about, b"stbl")?;
    let samples = samples(table, whole)?;
    // Some programs write a track for sound even if there was none.
    if samples.is_empty() {
        return Some(None);
    }
    let edits = child(body, b"edts").and_then(|edits| child(edits, b"elst"));
    let (shift, mut seen) = match edits {
        Some(edits) => shift(edits, scale, movie_scale)?,
        None => (0, (i64::MIN, i64::MAX)),
    };
    // Both are rounded, so a little less than everything is everything.
    let end = (samples
        .iter()
        .map(|one| one.shown() + i64::from(one.length)))
    .max()?;
    let little = i64::from(scale / movie_scale) + 1;
    if seen.1.saturating_add(little) >= end {
        seen.1 = i64::MAX;
    }
    let rest = boxes(about).filter(|(name, _)| name != b"stbl");
    Some(Some(Track {
        is_video,
        scale,
        shift,
        seen,
        samples,
        header: header.to_vec(),
        media_header: media_header.to_vec(),
        handler: handler.to_vec(),
        about: rest
            .flat_map(|(name, body)| boxed(&name, &[body]))
            .collect(),
        description: child(table, b"stsd")?.to_vec(),
    }))
}

/// The usual list of edits: maybe a wait, and then one part. This gives what to subtract from the track's
/// time, and where that part is.
fn shift(edits: &[u8], scale: u32, movie_scale: u32) -> Option<(i128, (i64, i64))> {
    let is_long = is_long(edits)?;
    let count = number(edits, 4)? as usize;
    let size = if is_long { 20 } else { 12 };
    let rows = edits.get(8..)?.get(..count.checked_mul(size)?)?;
    let mut wait = 0i128;
    let mut part = None;
    for row in rows.chunks_exact(size) {
        let (length, from, rate) = if is_long {
            let from = i64::from_be_bytes(row[8..16].try_into().ok()?);
            (long(row, 0)?, from, number(row, 16)?)
        } else {
            let from = i64::from(number(row, 4)? as i32);
            (number(row, 0)?.into(), from, number(row, 8)?)
        };
        // Pauses, repeats and other speeds.
        if part.is_some() || rate != 0x1_0000 || from < -1 {
            return None;
        }
        if from == -1 {
            wait += i128::from(length) * SECOND / i128::from(movie_scale);
        } else {
            let length = i128::from(length) * i128::from(scale) / i128::from(movie_scale);
            // Some programs write zero for everything.
            let length = match i64::try_from(length) {
                Ok(length) if length > 0 => length,
                _ => i64::MAX,
            };
            part = Some((from, from.saturating_add(length)));
        }
    }
    let (from, to) = part.unwrap_or((0, i64::MAX));
    let start = i128::from(from) * SECOND / i128::from(scale);
    Some((start - wait, (from, to)))
}

fn samples(table: &[u8], whole: u64) -> Option<Vec<Sample>> {
    let sizes = child(table, b"stsz")?;
    let (all, count) = (number(sizes, 4)?, number(sizes, 8)? as usize);
    if count > MOST_SAMPLES || (all == 0 && sizes.len() < 12 + count * 4) {
        return None;
    }
    let mut samples = Vec::with_capacity(count);
    for at in 0..count {
        samples.push(Sample {
            offset: 0,
            size: if all > 0 {
                all
            } else {
                number(sizes, 12 + at * 4)?
            },
            decode: 0,
            delay: 0,
            length: 0,
            is_key: true,
        });
    }
    if count == 0 {
        return Some(samples);
    }

    let mut decode = 0i64;
    let mut left = samples.iter_mut();
    for [count, length] in rows(child(table, b"stts")?)? {
        for one in left.by_ref().take(count as usize) {
            (one.decode, one.length) = (decode, length);
            decode += i64::from(length);
        }
    }
    if left.next().is_some() {
        return None;
    }
    if let Some(delays) = child(table, b"ctts") {
        let mut left = samples.iter_mut();
        for [count, delay] in rows(delays)? {
            for one in left.by_ref().take(count as usize) {
                one.delay = delay as i32;
            }
        }
    }
    if let Some(keys) = child(table, b"stss") {
        samples.iter_mut().for_each(|one| one.is_key = false);
        for [key] in rows(keys)? {
            samples.get_mut((key as usize).checked_sub(1)?)?.is_key = true;
        }
    }

    let chunks: Vec<u64> = match child(table, b"co64") {
        Some(chunks) => rows(chunks)?
            .map(|[high, low]| u64::from(high) << 32 | u64::from(low))
            .collect(),
        None => rows(child(table, b"stco")?)?
            .map(|[at]| at.into())
            .collect(),
    };
    let kinds: Vec<[u32; 3]> = rows(child(table, b"stsc")?)?.collect();
    let mut left = samples.iter_mut();
    let mut kind = 0;
    for (at, number) in chunks.into_iter().zip(1u32..) {
        while kinds.get(kind + 1).is_some_and(|next| next[0] <= number) {
            kind += 1;
        }
        let [_, count, description] = *kinds.get(kind)?;
        // Another one means that the video changes its format on the way.
        if description != 1 {
            return None;
        }
        let mut at = at;
        for one in left.by_ref().take(count as usize) {
            one.offset = at;
            at = at
                .checked_add(one.size.into())
                .filter(|end| *end <= whole)?;
        }
    }
    left.next().is_none().then_some(samples)
}

// The boxes of which an MP4 file is made

/// The name of a box in the file, the length of its head and of all of it.
fn head_at(
    file: &mut (impl Read + Seek),
    at: u64,
    whole: u64,
) -> Result<([u8; 4], u64, u64), String> {
    let head = read_part(file, at, 8)?;
    let name = [head[4], head[5], head[6], head[7]];
    let (length, size) = match number(&head, 0).unwrap_or(0) {
        0 => (8, whole - at),
        1 if whole - at >= 16 => {
            let long = read_part(file, at + 8, 8)?;
            (16, long.try_into().map_or(0, u64::from_be_bytes))
        }
        size => (8, size.into()),
    };
    if size < length || size > whole - at {
        return Err(BROKEN.into());
    }
    Ok((name, length, size))
}

fn read_part(file: &mut (impl Read + Seek), at: u64, length: u64) -> Result<Vec<u8>, String> {
    file.seek(SeekFrom::Start(at)).map_err(reason)?;
    let mut part = Vec::new();
    file.take(length).read_to_end(&mut part).map_err(reason)?;
    if part.len() as u64 != length {
        return Err(BROKEN.into());
    }
    Ok(part)
}

fn reason(error: io::Error) -> String {
    super::files::reason(&error)
}

/// The boxes inside another one, up to the first broken one.
fn boxes(mut body: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    std::iter::from_fn(move || {
        let size = number(body, 0)? as usize;
        let name = body.get(4..8)?.try_into().ok()?;
        let inside = body.get(8..size)?;
        body = &body[size..];
        Some((name, inside))
    })
}

fn child<'a>(body: &'a [u8], name: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(body)
        .find(|(other, _)| other == name)
        .map(|(_, body)| body)
}

fn number(body: &[u8], at: usize) -> Option<u32> {
    let bytes = body.get(at..)?.first_chunk()?;
    Some(u32::from_be_bytes(*bytes))
}

fn long(body: &[u8], at: usize) -> Option<u64> {
    let bytes = body.get(at..)?.first_chunk()?;
    Some(u64::from_be_bytes(*bytes))
}

/// Whether the times in this box have eight bytes. They begin after its version.
fn is_long(body: &[u8]) -> Option<bool> {
    let is_long = match body.first()? {
        0 => false,
        1 => true,
        _ => return None,
    };
    // The shortest of those that are asked, with its length.
    (body.len() >= if is_long { 8 } else { 4 }).then_some(is_long)
}

/// The rows of a table, which come after its version and their number.
fn rows<const N: usize>(table: &[u8]) -> Option<impl Iterator<Item = [u32; N]>> {
    let count = number(table, 4)? as usize;
    let rows = table.get(8..)?.get(..count.checked_mul(N * 4)?)?;
    Some(rows.chunks_exact(N * 4).map(|row| {
        std::array::from_fn(|at| number(row, at * 4).expect("a row has this many numbers"))
    }))
}

fn boxed(name: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let size: usize = 8 + parts.iter().map(|part| part.len()).sum::<usize>();
    let mut all = Vec::with_capacity(size);
    all.extend((size as u32).to_be_bytes());
    all.extend(name);
    parts.iter().for_each(|part| all.extend(*part));
    all
}

fn table<const N: usize>(name: &[u8; 4], version: u8, rows: &[[u32; N]]) -> Vec<u8> {
    let count = (rows.len() as u32).to_be_bytes();
    let rows: Vec<u8> = rows
        .iter()
        .flatten()
        .flat_map(|n| n.to_be_bytes())
        .collect();
    boxed(name, &[&[version, 0, 0, 0], &count, &rows])
}

/// Equal numbers that follow each other, as how many and which.
fn runs(all: impl Iterator<Item = u32>) -> Vec<[u32; 2]> {
    let mut runs: Vec<[u32; 2]> = Vec::new();
    for one in all {
        match runs.last_mut() {
            Some([count, last]) if *last == one => *count += 1,
            _ => runs.push([1, one]),
        }
    }
    runs
}

fn in_scale(time: Time, scale: u32) -> u64 {
    let units = (i128::from(time) * i128::from(scale) + SECOND / 2) / SECOND;
    units.clamp(0, u64::MAX.into()) as u64
}

/// Writes a length into a header, where it is in the short or the long version.
fn set_length(header: &mut [u8], short: usize, long: usize, length: u64) {
    let is_long = header.first() == Some(&1);
    if is_long && let Some(place) = header.get_mut(long..long + 8) {
        place.copy_from_slice(&length.to_be_bytes());
    } else if !is_long && let Some(place) = header.get_mut(short..short + 4) {
        let length = u32::try_from(length).unwrap_or(u32::MAX);
        place.copy_from_slice(&length.to_be_bytes());
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use proptest::prelude::*;

    use super::*;

    const LAST: &[u8; 4] = b"mdat";

    /// A video of ten pictures a second, with a key picture every `group`, and sound of 20 pieces a
    /// second. Each picture and piece says its number. With `is_mixed`, pictures are shown in another
    /// order than they are decoded in, as most encoders do it.
    fn video(count: u32, group: u32, is_mixed: bool) -> Vec<u8> {
        let mut content = Vec::new();
        let (mut pictures, mut pieces) = (Vec::new(), Vec::new());
        let kind = boxed(b"ftyp", &[b"isom\0\0\0\0isom"]);
        let start = kind.len() + 8;
        for at in 0..count {
            pictures.push((start + content.len()) as u32);
            content.extend(format!("picture {at:04}").bytes());
            for half in 0..2 {
                pieces.push((start + content.len()) as u32);
                content.extend(format!("sound {:04}", at * 2 + half).bytes());
            }
        }
        // I P B: shown as I B P, with everything 100 later, which the edit takes away again.
        let delays = (0..count).map(|at| match at % group % 3 {
            _ if !is_mixed => 0,
            1 if at + 1 < count && (at + 1) % group != 0 => 200,
            2 => 0,
            _ => 100,
        });
        let delays: Vec<u32> = delays.collect();
        let keys: Vec<[u32; 1]> = (0..count)
            .step_by(group as usize)
            .map(|at| [at + 1])
            .collect();
        let track = |name: &[u8; 4], length: u32, size: u32, places: &[u32], more: Vec<u8>| {
            let mut handler = vec![0; 24];
            handler[8..12].copy_from_slice(name);
            let mut header = vec![0; 24];
            header[12..16].copy_from_slice(&1000u32.to_be_bytes());
            let start = if more.is_empty() || !is_mixed { 0 } else { 100 };
            let edit = [1, count * 100, start, 0x1_0000].map(u32::to_be_bytes);
            let places: Vec<[u32; 1]> = places.iter().map(|at| [*at]).collect();
            let sizes = [size, places.len() as u32].map(u32::to_be_bytes);
            let samples = [
                boxed(b"stsd", &[b"how to decode it"]),
                table(b"stts", 0, &[[places.len() as u32, length]]),
                table(b"stsc", 0, &[[1, 1, 1]]),
                boxed(b"stsz", &[&[0; 4], &sizes.concat()]),
                table(b"stco", 0, &places),
                more,
            ];
            let about = [
                boxed(b"vmhd", &[&[0; 12]]),
                boxed(b"stbl", &[&samples.concat()]),
            ];
            let media = [
                boxed(b"mdhd", &[&header]),
                boxed(b"hdlr", &[&handler]),
                boxed(b"minf", &[&about.concat()]),
            ];
            let edits = boxed(b"elst", &[&[0; 4], &edit.concat()]);
            let all = [
                boxed(b"tkhd", &[&[0; 84]]),
                boxed(b"edts", &[&edits]),
                boxed(b"mdia", &[&media.concat()]),
            ];
            boxed(b"trak", &[&all.concat()])
        };
        let more = [
            table(b"stss", 0, &keys),
            table(b"ctts", 0, &runs(delays.into_iter())),
        ];
        let mut header = vec![0; 100];
        header[12..16].copy_from_slice(&600u32.to_be_bytes());
        let list = [
            boxed(b"mvhd", &[&header]),
            track(b"vide", 100, 12, &pictures, more.concat()),
            track(b"soun", 50, 10, &pieces, Vec::new()),
        ];
        [
            kind,
            boxed(LAST, &[&content]),
            boxed(b"moov", &[&list.concat()]),
        ]
        .concat()
    }

    fn read(file: &[u8]) -> Result<Movie, String> {
        Movie::read(&mut Cursor::new(file))
    }

    fn cut(file: &[u8], from: Time, to: Time) -> Vec<u8> {
        let mut out = Vec::new();
        let movie = read(file).unwrap();
        movie
            .write(from, to, &mut Cursor::new(file), &mut out)
            .unwrap();
        out
    }

    /// What is shown or heard, and when, in thousandths.
    fn plays(file: &[u8], is_video: bool) -> Vec<(i64, String)> {
        let movie = read(file).unwrap();
        let track = movie.tracks.iter().find(|track| track.is_video == is_video);
        let mut all: Vec<_> = track
            .map_or(&[][..], |track| &track.samples)
            .iter()
            .map(|one| {
                let at = one.offset as usize;
                let said = &file[at..at + one.size as usize];
                let time = track.unwrap().time(one.shown()) / 1_000_000;
                (time, String::from_utf8(said.to_vec()).unwrap())
            })
            .collect();
        all.sort();
        all
    }

    const MS: Time = 1_000_000;

    #[test]
    fn the_middle_stays_and_the_rest_is_gone() {
        for is_mixed in [false, true] {
            let file = video(40, 10, is_mixed);
            let movie = read(&file).unwrap();
            assert_eq!(movie.starts(), [0, 1000 * MS, 2000 * MS, 3000 * MS]);
            assert_eq!(movie.ends().last(), Some(&(4000 * MS)));
            let to = nearest(movie.ends(), 2500 * MS).unwrap();
            let new = cut(&file, 1000 * MS, to);
            for is_video in [true, false] {
                let wanted: Vec<_> = plays(&file, is_video)
                    .into_iter()
                    .filter(|(time, _)| (1000..to / MS).contains(time))
                    .map(|(time, said)| (time - 1000, said))
                    .collect();
                assert!(wanted.len() > 10);
                assert_eq!(plays(&new, is_video), wanted);
            }
            // Nobody can find what was cut off.
            let text = String::from_utf8_lossy(&new);
            for gone in ["picture 0009", "sound 0019", "picture 0030", "sound 0060"] {
                assert!(String::from_utf8_lossy(&file).contains(gone));
                assert!(!text.contains(gone), "{gone}");
            }
        }
    }

    #[test]
    fn a_whole_video_stays_as_it_is_and_can_be_cut_again() {
        let file = video(35, 10, true);
        let movie = read(&file).unwrap();
        let end = *movie.ends().last().unwrap();
        let same = cut(&file, 0, end);
        assert!(super::super::files::is_complete_video(&mut Cursor::new(
            &same
        )));
        for is_video in [true, false] {
            assert_eq!(plays(&same, is_video), plays(&file, is_video));
        }
        let twice = cut(&cut(&file, 1000 * MS, end), 1000 * MS, end - 1000 * MS);
        assert_eq!(
            plays(&twice, true),
            plays(&cut(&file, 2000 * MS, end), true)
        );
    }

    #[test]
    fn pieces_can_be_anywhere_in_the_file() {
        let mut file = video(20, 5, true);
        // The pictures 6 and 7 change places.
        let find = |file: &[u8], what: &[u8]| {
            let at = file.windows(what.len()).position(|part| part == what);
            at.unwrap()
        };
        let (one, other) = (find(&file, b"picture 0006"), find(&file, b"picture 0007"));
        let place = |at: usize| (at as u32).to_be_bytes();
        let (first, second) = (find(&file, &place(one)), find(&file, &place(other)));
        file[first..first + 4].copy_from_slice(&place(other));
        file[second..second + 4].copy_from_slice(&place(one));
        file[one..one + 12].copy_from_slice(b"picture 0007");
        file[other..other + 12].copy_from_slice(b"picture 0006");
        let new = cut(&file, 500 * MS, 2000 * MS);
        assert_eq!(plays(&file, true), plays(&video(20, 5, true), true));
        let wanted: Vec<_> = plays(&file, true).split_off(5);
        let wanted: Vec<_> = wanted
            .into_iter()
            .map(|(time, said)| (time - 500, said))
            .collect();
        assert_eq!(plays(&new, true), wanted);
    }

    /// Changes the edit of the pictures or the sound: how long it is in 600ths, and where it starts.
    fn hide(file: &mut [u8], track: usize, length: u32, start: u32) {
        let places = file.windows(4).enumerate();
        let mut places = places.filter(|(_, name)| name == b"elst");
        let at = places.nth(track).unwrap().0 + 12;
        file[at..at + 4].copy_from_slice(&length.to_be_bytes());
        file[at + 4..at + 8].copy_from_slice(&start.to_be_bytes());
    }

    /// What a player shows of it.
    fn visible(file: &[u8], is_video: bool) -> Vec<(i64, String)> {
        let movie = read(file).unwrap();
        let track = movie.tracks.iter().find(|track| track.is_video == is_video);
        let track = track.unwrap();
        // The last of them is cut short, so it is shown until then.
        let seen = [track.seen.0, track.seen.1].map(|own| track.time(own) / MS);
        let mut all = plays(file, is_video);
        all.retain(|(time, _)| (seen[0]..seen[1]).contains(time));
        all
    }

    #[test]
    fn what_a_file_hides_stays_hidden() {
        for is_mixed in [false, true] {
            // Shows only from 1.3 to 3.2 seconds, and nothing begins at 1.3.
            let mut file = video(40, 10, is_mixed);
            let late = if is_mixed { 100 } else { 0 };
            hide(&mut file, 0, 1900 * 600 / 1000, 1300 + late);
            hide(&mut file, 1, 1900 * 600 / 1000, 1300);
            let movie = read(&file).unwrap();
            assert_eq!(movie.starts(), [0, 700 * MS, 1700 * MS]);
            assert!(movie.ends()[0] > 0);
            assert_eq!(movie.ends().last(), Some(&(1900 * MS)));
            assert_eq!(visible(&file, true).len(), 19);

            let same = cut(&file, 0, 1900 * MS);
            for is_video in [true, false] {
                assert_eq!(visible(&same, is_video), visible(&file, is_video));
            }
            assert_eq!(read(&same).unwrap().ends().last(), Some(&(1900 * MS)));
            let text = String::from_utf8_lossy(&same);
            // The first is far from what is shown. The second is needed for it.
            assert!(!text.contains("picture 0009") && text.contains("picture 0010"));
            assert!(!text.contains("sound 0025") && !text.contains("sound 0064"));

            let new = cut(&file, 700 * MS, 1700 * MS);
            let wanted: Vec<_> = (plays(&file, true).into_iter())
                .filter(|(time, _)| (700..1700).contains(time))
                .map(|(time, said)| (time - 700, said))
                .collect();
            assert_eq!(plays(&new, true), wanted);
        }
    }

    #[test]
    fn one_picture_can_be_all_that_is_shown() {
        // From the middle of a picture to before the next one, as with a picture that stands still.
        let mut file = video(20, 10, false);
        hide(&mut file, 0, 30, 1240);
        hide(&mut file, 1, 30, 1240);
        let all = read(&file).unwrap();
        assert_eq!((all.starts(), all.ends()), (&[0][..], &[50 * MS][..]));
        let new = cut(&file, 0, 50 * MS);
        let again = read(&new).unwrap();
        assert_eq!((again.starts(), again.ends()), (all.starts(), all.ends()));
        let text = String::from_utf8_lossy(&new);
        assert!(text.contains("picture 0012") && !text.contains("picture 0013"));
    }

    #[test]
    fn what_can_not_be_cut_says_so() {
        let file = video(20, 5, false);
        let movie = read(&file).unwrap();
        for (from, to) in [(1, 1000 * MS), (0, 1), (1000 * MS, 500 * MS), (0, 0)] {
            let mut out = Vec::new();
            let done = movie.write(from, to, &mut Cursor::new(&file), &mut out);
            assert!(done.is_err() && out.is_empty());
        }
        assert!(read(b"").is_err() && read(&file[..file.len() - 1]).is_err());
        assert!(read(&file[..200]).is_err());
    }

    #[test]
    fn the_nearest_place_is_found() {
        assert_eq!(nearest(&[], 5), None);
        for (to, wanted) in [(-9, 0), (0, 0), (4, 0), (6, 10), (10, 10), (99, 20)] {
            assert_eq!(nearest(&[0, 10, 20], to), Some(wanted));
        }
    }

    proptest! {
        #[test]
        fn any_cut_plays_what_was_there(
            count in 1u32..60, group in 1u32..20, is_mixed: bool, from: prop::sample::Index,
            to: prop::sample::Index
        ) {
            let file = video(count, group, is_mixed);
            let movie = read(&file).unwrap();
            let (from, to) = (*from.get(movie.starts()), *to.get(movie.ends()));
            prop_assume!(from < to);
            let new = cut(&file, from, to);
            for is_video in [true, false] {
                let wanted: Vec<_> = plays(&file, is_video)
                    .into_iter()
                    .filter(|(time, _)| (from / MS..to / MS).contains(time))
                    .map(|(time, said)| (time - from / MS, said))
                    .collect();
                prop_assert_eq!(plays(&new, is_video), wanted);
            }
        }

        #[test]
        fn a_damaged_file_does_no_harm(
            changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
            is_mixed: bool
        ) {
            let mut file = video(12, 4, is_mixed);
            for (at, byte) in changes {
                let at = at.index(file.len());
                file[at] = byte;
            }
            if let Ok(movie) = read(&file) {
                let (from, to) = (movie.starts()[0], *movie.ends().last().unwrap());
                let _ = movie.write(from, to, &mut Cursor::new(&file), &mut Vec::new());
            }
        }
    }
}
