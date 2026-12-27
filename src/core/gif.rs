//! Makes a GIF from the pictures of a video. Each new picture has only the pixels that changed, because
//! on a screen most stay as they are.

use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use gif::{DisposalMethod, Encoder, Frame, Repeat};

use super::{files, picture::Picture, trim::Time};

/// Ten pictures a second. GIF counts in hundredths, and many programs slow down what is much faster.
const STEP: Time = 100_000_000;
const HUNDREDTH: Time = 10_000_000;
/// A longer one would be larger than what most places take.
pub const LONGEST: Time = 60_000_000_000;
/// The colors of a picture. The last of the 256 means that nothing changed there.
const COLORS: usize = 255;
/// Videos change still pixels a little. Up to this difference, the old ones stay.
const ALIKE: u8 = 8;

/// The times to show between two places in a video.
pub fn times(from: Time, to: Time) -> impl ExactSizeIterator<Item = Time> {
    let count = ((to - from).clamp(1, LONGEST) as u64).div_ceil(STEP as u64) as usize;
    (0..count).map(move |at| from + at as Time * STEP)
}

pub struct Gif {
    encoder: Encoder<Vec<u8>>,
    size: (u16, u16),
    /// The pixels as they were when they were last written. Comparing with these, and not with the
    /// picture before, slow changes add up until they are seen.
    shown: Vec<u8>,
    /// It is written when it is known how long it stays.
    waiting: Option<(Frame<'static>, Time)>,
}

impl Gif {
    pub fn new(first: &Picture) -> Result<Self, String> {
        let (width, height) = first.size();
        let side = |side: u32| u16::try_from(side).map_err(|_| "The video is too large for a GIF.");
        let size = (side(width)?, side(height)?);
        let encoder = Encoder::new(Vec::new(), size.0, size.1, &[]);
        let mut encoder = encoder.map_err(|error| error.to_string())?;
        encoder
            .set_repeat(Repeat::Infinite)
            .map_err(|error| error.to_string())?;
        Ok(Self {
            encoder,
            size,
            shown: vec![0; first.rgba().len()],
            waiting: None,
        })
    }

    /// Adds what is shown from this time on, counted from the beginning of the GIF.
    pub fn add(&mut self, picture: &Picture, at: Time) -> Result<(), String> {
        let (width, height) = picture.size();
        if (width, height) != (self.size.0.into(), self.size.1.into()) {
            return Err("The size of the video changes, which a GIF can't do.".into());
        }
        let new = picture.rgba().as_chunks::<4>().0;
        let old = self.shown.as_chunks_mut::<4>().0;
        let is_first = self.waiting.is_none();
        let differs = |new: &[u8; 4], old: &[u8; 4]| {
            is_first || (0..3).any(|at| new[at].abs_diff(old[at]) > ALIKE)
        };
        let width = width as usize;
        // The smallest area with everything that changed.
        let (mut left, mut right, mut top, mut bottom) = (width, 0, usize::MAX, 0);
        for (y, (new, old)) in new.chunks(width).zip(old.chunks(width)).enumerate() {
            let is_other = |x: &usize| differs(&new[*x], &old[*x]);
            let Some(first) = (0..width).find(is_other) else {
                continue;
            };
            let last = (first..width).rev().find(is_other).unwrap_or(first);
            (left, right) = (left.min(first), right.max(last + 1));
            (top, bottom) = (top.min(y), y + 1);
        }
        if right == 0 {
            return Ok(());
        }
        let mut changed = Vec::with_capacity((right - left) * (bottom - top));
        for y in top..bottom {
            for x in y * width + left..y * width + right {
                let is_other = differs(&new[x], &old[x]);
                changed.push(is_other.then_some([new[x][0], new[x][1], new[x][2]]));
                if is_other {
                    old[x] = new[x];
                }
            }
        }
        let (palette, buffer) = reduce(&changed);
        let frame = Frame {
            left: left as u16,
            top: top as u16,
            width: (right - left) as u16,
            height: (bottom - top) as u16,
            dispose: DisposalMethod::Keep,
            transparent: Some(COLORS as u8),
            palette: Some(palette),
            buffer: buffer.into(),
            ..Frame::default()
        };
        self.write_waiting(at)?;
        self.waiting = Some((frame, at));
        Ok(())
    }

    fn write_waiting(&mut self, until: Time) -> Result<(), String> {
        let Some((mut frame, since)) = self.waiting.take() else {
            return Ok(());
        };
        // Rounded from the beginning, so that small errors don't add up.
        let hundredths = until / HUNDREDTH - since / HUNDREDTH;
        // Many programs show less than two of them as ten.
        frame.delay = hundredths.clamp(2, u16::MAX.into()) as u16;
        let written = self.encoder.write_frame(&frame);
        written.map_err(|error| error.to_string())
    }

    /// The bytes of the file. `length` is how long the whole GIF is.
    pub fn finish(mut self, length: Time) -> Result<Vec<u8>, String> {
        self.write_waiting(length)?;
        self.encoder.into_inner().map_err(|error| error.to_string())
    }
}

/// Writes it next to the video, and never replaces a file.
pub fn save_beside(video: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let folder = video.parent().ok_or("This is not a file path.")?;
    let name = video.file_stem().unwrap_or_default().to_string_lossy();
    let (new, mut file) = files::create_new(folder, &name, "gif")?;
    file.write_all(bytes).map_err(|error| {
        // Do not leave half a GIF behind.
        let _ = fs::remove_file(&new);
        files::reason(&error)
    })?;
    Ok(new)
}

/// Colors that differ only in their last three bits count as one.
#[derive(Clone, Copy)]
struct Shade {
    place: u16,
    count: u64,
    sums: [u64; 3],
}

impl Shade {
    fn mean(&self, channel: usize) -> u64 {
        self.sums[channel] / self.count
    }

    /// Large areas count more, but not so much that a small red button gets no color of its own.
    fn weight(&self) -> u64 {
        self.count.isqrt()
    }
}

/// Finds the colors that fit best, and which one each pixel gets. Those without a color get the last.
fn reduce(pixels: &[Option<[u8; 3]>]) -> (Vec<u8>, Vec<u8>) {
    let place = |color: &[u8; 3]| {
        let [r, g, b] = color.map(|value| usize::from(value >> 3));
        r << 10 | g << 5 | b
    };
    let mut all: Vec<Shade> = (0..1 << 15)
        .map(|place| Shade {
            place,
            count: 0,
            sums: [0; 3],
        })
        .collect();
    for color in pixels.iter().flatten() {
        let shade = &mut all[place(color)];
        shade.count += 1;
        for (sum, value) in shade.sums.iter_mut().zip(color) {
            *sum += u64::from(*value);
        }
    }
    all.retain(|shade| shade.count > 0);

    // The group whose colors differ most is split in the middle, until there are enough.
    let mut groups = vec![Group::of(&all)];
    let mut rest = vec![all];
    while groups.len() < COLORS {
        let widest = (0..groups.len()).max_by_key(|at| groups[*at].spread);
        let Some(at) = widest.filter(|at| groups[*at].spread > 0) else {
            break;
        };
        let Group {
            channel, middle, ..
        } = groups[at];
        let (low, high): (Vec<_>, Vec<_>) = std::mem::take(&mut rest[at])
            .into_iter()
            .partition(|shade| shade.mean(channel) <= middle);
        groups[at] = Group::of(&low);
        rest[at] = low;
        groups.push(Group::of(&high));
        rest.push(high);
    }

    let mut palette = vec![0; (COLORS + 1) * 3];
    let mut index = vec![0; 1 << 15];
    for (at, shades) in rest.iter().enumerate() {
        let count = shades.iter().map(|shade| shade.count).sum::<u64>().max(1);
        for channel in 0..3 {
            let sum: u64 = shades.iter().map(|shade| shade.sums[channel]).sum();
            palette[at * 3 + channel] = ((sum + count / 2) / count) as u8;
        }
        for shade in shades {
            index[usize::from(shade.place)] = at as u8;
        }
    }
    let colors = pixels
        .iter()
        .map(|color| {
            color
                .as_ref()
                .map_or(COLORS as u8, |color| index[place(color)])
        })
        .collect();
    (palette, colors)
}

struct Group {
    /// How much the pixels differ from the middle, all together. Nothing if they can't be split.
    spread: u64,
    channel: usize,
    middle: u64,
}

impl Group {
    fn of(shades: &[Shade]) -> Self {
        let weight = shades.iter().map(Shade::weight).sum::<u64>().max(1);
        let one = |channel: usize| {
            let heavy = |shade: &Shade| shade.mean(channel) * shade.weight();
            let middle = shades.iter().map(heavy).sum::<u64>() / weight;
            let far = |shade: &Shade| shade.mean(channel).abs_diff(middle).pow(2) * shade.weight();
            // Without one on each side, a split would leave an empty group.
            let has_both = shades.iter().any(|shade| shade.mean(channel) <= middle)
                && shades.iter().any(|shade| shade.mean(channel) > middle);
            Self {
                spread: if has_both {
                    shades.iter().map(far).sum()
                } else {
                    0
                },
                channel,
                middle,
            }
        };
        let [red, green, blue] = [one(0), one(1), one(2)];
        [red, green, blue]
            .into_iter()
            .max_by_key(|group| group.spread)
            .expect("there are three")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each picture as a program shows it, and how long in hundredths of a second.
    fn play(bytes: &[u8]) -> Vec<(Vec<u8>, u16)> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(bytes).unwrap();
        let width = usize::from(decoder.width());
        let mut screen = vec![0; width * usize::from(decoder.height()) * 4];
        let mut all = Vec::new();
        while let Some(frame) = decoder.read_next_frame().unwrap() {
            assert_eq!(frame.dispose, DisposalMethod::Keep);
            for (at, pixel) in frame.buffer.as_chunks::<4>().0.iter().enumerate() {
                let x = at % usize::from(frame.width) + usize::from(frame.left);
                let y = at / usize::from(frame.width) + usize::from(frame.top);
                if pixel[3] != 0 {
                    screen[(y * width + x) * 4..][..4].copy_from_slice(pixel);
                }
            }
            all.push((screen.clone(), frame.delay));
        }
        all
    }

    fn farthest(one: &[u8], other: &[u8]) -> u8 {
        let pairs = one.iter().zip(other);
        pairs
            .map(|(one, other)| one.abs_diff(*other))
            .max()
            .unwrap()
    }

    fn picture(width: u32, height: u32, color: impl Fn(u32, u32) -> [u8; 3]) -> Picture {
        let pixels = (0..width * height).flat_map(|at| {
            let [r, g, b] = color(at % width, at / width);
            [r, g, b, 255]
        });
        Picture::new(width, height, pixels.collect()).unwrap()
    }

    #[test]
    fn what_moves_is_shown_and_what_stays_costs_nothing() {
        let window = |left: u32| {
            picture(200, 100, move |x, y| {
                let is_inside = (left..left + 20).contains(&x) && (10..30).contains(&y);
                match (is_inside, y) {
                    (true, _) => [220, 30, 30],
                    (false, 0..10) => [240, 240, 240],
                    (false, _) => [20, 40, 80],
                }
            })
        };
        let lefts = [0, 0, 0, 50, 51, 51, 180];
        let mut gif = Gif::new(&window(0)).unwrap();
        for (at, left) in lefts.into_iter().enumerate() {
            gif.add(&window(left), at as Time * STEP).unwrap();
        }
        let bytes = gif.finish(lefts.len() as Time * STEP).unwrap();
        let played = play(&bytes);
        let delays: Vec<_> = played.iter().map(|(_, delay)| *delay).collect();
        assert_eq!(delays, [30, 10, 20, 10]);
        for ((shown, _), left) in played.iter().zip([0, 50, 51, 180]) {
            assert_eq!(farthest(shown, window(left).rgba()), 0, "{left}");
        }
        assert!(bytes.len() < 5000, "{}", bytes.len());
    }

    #[test]
    fn slow_changes_are_not_lost() {
        let gray = |value: u8| picture(4, 4, move |_, _| [value; 3]);
        let mut gif = Gif::new(&gray(0)).unwrap();
        for value in 0..=100 {
            gif.add(&gray(value), Time::from(value) * STEP).unwrap();
        }
        let played = play(&gif.finish(101 * STEP).unwrap());
        assert!(played.len() < 20);
        assert!(farthest(&played.last().unwrap().0, gray(100).rgba()) <= ALIKE);
        let sum: u32 = played.iter().map(|(_, delay)| u32::from(*delay)).sum();
        assert_eq!(sum, 1010);
    }

    #[test]
    fn many_colors_become_similar_ones() {
        let all = picture(256, 256, |x, y| [x as u8, y as u8, (x ^ y) as u8]);
        let mut gif = Gif::new(&all).unwrap();
        gif.add(&all, 0).unwrap();
        let played = play(&gif.finish(STEP).unwrap());
        let pairs = played[0].0.iter().zip(all.rgba());
        let sum: u64 = pairs
            .map(|(one, other)| u64::from(one.abs_diff(*other)))
            .sum();
        assert!(sum / (256 * 256 * 3) < 12, "{sum}");
    }

    #[test]
    fn a_small_spot_keeps_its_color() {
        let all = picture(900, 500, |x, y| match (x, y) {
            (10..14, 10..14) => [255, 90, 80],
            _ => [
                (x / 8) as u8 + 130,
                (y / 4) as u8 + 120,
                (x * y % 90) as u8 + 160,
            ],
        });
        let mut gif = Gif::new(&all).unwrap();
        gif.add(&all, 0).unwrap();
        let played = play(&gif.finish(STEP).unwrap());
        let spot = &played[0].0[(12 * 900 + 12) * 4..][..3];
        assert!(farthest(spot, &[255, 90, 80]) < 20, "{spot:?}");
    }

    /// Any pictures, also of one pixel, give a file that shows about the same.
    #[test]
    fn random_pictures_survive() {
        let mut seed = 7u32;
        let mut random = move |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % below
        };
        for _ in 0..200 {
            let (width, height) = (random(40) + 1, random(40) + 1);
            let colors: Vec<[u8; 3]> = (0..=random(200))
                .map(|_| [0; 3].map(|_: u8| random(256) as u8))
                .collect();
            let mut pixels = vec![[0, 0, 0, 255]; (width * height) as usize];
            let first = Picture::new(width, height, pixels.concat()).unwrap();
            let mut gif = Gif::new(&first).unwrap();
            let count = random(6) + 1;
            for at in 0..count {
                for _ in 0..random(300) {
                    let [r, g, b] = colors[random(colors.len() as u32) as usize];
                    pixels[random(width * height) as usize] = [r, g, b, 255];
                }
                let now = Picture::new(width, height, pixels.concat()).unwrap();
                gif.add(&now, Time::from(at) * STEP).unwrap();
            }
            let played = play(&gif.finish(Time::from(count) * STEP).unwrap());
            // At most 200 colors, so only what counts as alike differs, twice at most.
            assert!(farthest(&played.last().unwrap().0, &pixels.concat()) <= 2 * ALIKE);
        }
    }

    #[test]
    fn times_cover_the_part_that_stays() {
        let all: Vec<_> = times(STEP / 2, STEP * 2 + STEP).collect();
        assert_eq!(all, [STEP / 2, STEP * 3 / 2, STEP * 5 / 2]);
        assert_eq!(times(5, 5).len(), 1);
        assert_eq!(times(0, Time::MAX).len(), 600);
    }

    #[test]
    fn another_size_is_refused() {
        let small = picture(3, 3, |_, _| [0; 3]);
        let mut gif = Gif::new(&small).unwrap();
        assert!(gif.add(&picture(3, 4, |_, _| [0; 3]), 0).is_err());
    }

    #[test]
    fn no_file_is_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let video = folder.path().join("My day.mp4");
        for name in ["My day.gif", "My day 2.gif"] {
            let new = save_beside(&video, name.as_bytes()).unwrap();
            assert_eq!(new.file_name().unwrap(), name);
            assert_eq!(fs::read(new).unwrap(), name.as_bytes());
        }
    }
}
