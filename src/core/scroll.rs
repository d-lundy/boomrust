//! Puts one long picture together from what an area shows while the user scrolls down in it.

use super::picture::{MAX_PIXELS, Picture};

/// Each row is compared in so many parts, because a scroll bar or a cursor changes only one or two.
const PARTS: usize = 16;
/// Of 100 parts with something in them, so many have to be the same.
const ENOUGH: usize = 60;
/// With so many, nothing else can fit better.
const SURE: usize = 95;
/// So many more make a clear difference.
const CLEARLY: usize = 10;
/// Fewer parts with something in them prove nothing.
const LEAST: usize = 24;
/// Longer pictures are hard to open for many programs.
pub const HIGHEST: u32 = 30_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing new, also after scrolling up.
    Same,
    /// There is more at the end.
    Longer,
    /// This picture has nothing in common with the last one that fitted. The user went too far at once.
    Lost,
    /// No more fits.
    Full,
}

/// One number for each part of a row, and nothing for parts of one color, which are everywhere.
type Row = [Option<u64>; PARTS];

pub struct Scroll {
    width: u32,
    height: usize,
    /// How high the picture may become.
    highest: usize,
    /// The picture so far, always complete.
    pixels: Vec<u8>,
    /// The last picture that fitted.
    rows: Vec<Row>,
    /// The one before it, and its place. If the last one was half painted, the next may only fit this one.
    before: Option<(Vec<Row>, i64)>,
    /// How far down that one is, and how far the picture so far reaches.
    place: i64,
    farthest: i64,
    /// What stayed the last time something changed.
    bars: Option<Bars>,
    /// The rows of the picture so far that were seen only once, or different each time. A program can still
    /// be painting when a picture is taken, so new rows are looked at again.
    fresh: Vec<usize>,
}

/// How many rows at the top and at the bottom do not scroll.
#[derive(Clone, Copy)]
struct Bars {
    top: usize,
    bottom: usize,
}

impl Scroll {
    pub fn new(first: Picture) -> Self {
        let (width, height) = first.size();
        Self {
            width,
            height: height as usize,
            highest: MAX_PIXELS.div_euclid(width.into()).min(HIGHEST.into()) as usize,
            rows: rows(first.rgba(), width),
            before: None,
            pixels: first.into_rgba(),
            place: 0,
            farthest: 0,
            bars: None,
            fresh: Vec::new(),
        }
    }

    pub fn add(&mut self, picture: &Picture) -> Step {
        if picture.size() != (self.width, self.height as u32) {
            return Step::Lost;
        }
        let new = rows(picture.rgba(), self.width);
        let Some((old, from, shift)) = self.find(&new) else {
            return Step::Lost;
        };
        let fits_last = std::ptr::eq(old, self.rows.as_slice());
        let place = from + shift;
        let still = Bars::between(old, &new);
        let bar = still.within(self.bars).bottom;
        if still.top < self.height {
            self.bars = Some(still);
        }
        self.look_again(picture, &new, place, bar);
        let more = (place - self.farthest).max(0) as usize;
        if more > 0 {
            // A bar at the bottom that does not scroll. It is moved to the new end.
            let bar = bar.min(self.height.saturating_sub(more));
            let row = self.width as usize * 4;
            if self.pixels.len() / row + more > self.highest {
                return Step::Full;
            }
            self.pixels.truncate(self.pixels.len() - bar * row);
            // Also what looks like a bar now. An empty row above one does as well.
            let end = self.pixels.len() / row;
            self.fresh.retain(|at| *at < end);
            self.fresh.extend(end..end + more + bar);
            let start = (self.height - bar - more) * row;
            self.pixels.extend_from_slice(&picture.rgba()[start..]);
            self.farthest = place;
        }
        let last = std::mem::replace(&mut self.rows, new);
        // If the one before fits better, the last one was half painted, and nothing more is compared with it.
        if fits_last {
            self.before = Some((last, self.place));
        }
        self.place = place;
        if more > 0 { Step::Longer } else { Step::Same }
    }

    /// The older picture that this one fits, its place, and how far down from there the new one is.
    fn find(&self, new: &[Row]) -> Option<(&[Row], i64, i64)> {
        let fit = |rows, place| {
            let (shift, same) = shift(rows, new, self.bars)?;
            Some((same, (rows, place, shift)))
        };
        let last = fit(self.rows.as_slice(), self.place);
        if last.is_some_and(|(same, _)| same >= SURE) {
            return last.map(|(_, found)| found);
        }
        let before = self.before.as_ref();
        let before = before.and_then(|(rows, place)| fit(rows.as_slice(), *place));
        // A few rows can fit the one before by chance, so it has to be clearly better.
        let is_better =
            |(same, _): &(usize, _)| last.is_none_or(|(last, _)| *same >= last + CLEARLY);
        before.filter(is_better).or(last).map(|(_, found)| found)
    }

    /// Corrects the rows that were new in the last pictures, if this one shows something else there.
    fn look_again(&mut self, picture: &Picture, new: &[Row], place: i64, bar: usize) {
        let row = self.width as usize * 4;
        // Rows further up could be under something that only looks as if it moved.
        let shown = self.height as i64 / 4..(self.height - bar) as i64;
        let (width, pixels) = (self.width, &mut self.pixels);
        self.fresh.retain(|at| {
            let y = *at as i64 - place;
            if !shown.contains(&y) {
                // Scrolled up, it can still come back.
                return y >= shown.end;
            }
            let known = &mut pixels[at * row..][..row];
            let (known_parts, parts) = (&rows(known, width)[0], &new[y as usize]);
            // In an empty row, a scroll bar at the right edge is all there is to compare.
            let is_same = known_parts[..PARTS - 1] == parts[..PARTS - 1];
            let is_new = !is_same && !is_alike(known_parts, parts);
            if is_new {
                known.copy_from_slice(&picture.rgba()[y as usize * row..][..row]);
            }
            is_new
        });
    }

    /// Whether this picture could be added.
    pub fn fits(&self, picture: &Picture) -> bool {
        picture.size() == (self.width, self.height as u32)
            && self.find(&rows(picture.rgba(), self.width)).is_some()
    }

    pub fn height(&self) -> u32 {
        (self.pixels.len() / (self.width as usize * 4)) as u32
    }

    pub fn finish(self) -> Result<Picture, String> {
        let height = self.height();
        Picture::new(self.width, height, self.pixels)
    }
}

impl Bars {
    fn between(old: &[Row], new: &[Row]) -> Self {
        let still = |(old, new): &(&Row, &Row)| is_alike(old, new);
        Self {
            top: old.iter().zip(new).take_while(still).count(),
            bottom: old.iter().zip(new).rev().take_while(still).count(),
        }
    }

    /// If a program is still painting, a part that it will paint looks like a bar. But it was none before.
    fn within(self, before: Option<Self>) -> Self {
        before.map_or(self, |before| Self {
            top: self.top.min(before.top),
            bottom: self.bottom.min(before.bottom),
        })
    }
}

fn rows(rgba: &[u8], width: u32) -> Vec<Row> {
    let width = width as usize;
    let pixels = rgba.as_chunks::<4>().0;
    let part = |pixels: &[[u8; 4]]| {
        let first = pixels.first()?;
        if pixels.iter().all(|pixel| pixel == first) {
            return None;
        }
        Some(
            pixels
                .iter()
                .fold(0xcbf2_9ce4_8422_2325, |sum: u64, pixel| {
                    (sum ^ u64::from(u32::from_le_bytes(*pixel))).wrapping_mul(0x0100_0000_01b3)
                }),
        )
    };
    let row = |pixels: &[[u8; 4]]| {
        std::array::from_fn(|at| part(&pixels[at * width / PARTS..(at + 1) * width / PARTS]))
    };
    pixels.chunks_exact(width).map(row).collect()
}

fn is_alike(one: &Row, other: &Row) -> bool {
    let (same, all) = compare(one, other);
    same * 100 >= all * ENOUGH
}

/// How many parts are the same, and how many have something in them.
fn compare(one: &Row, other: &Row) -> (usize, usize) {
    let mut counts = (0, 0);
    for (one, other) in one.iter().zip(other) {
        if one.is_some() || other.is_some() {
            counts.0 += usize::from(one == other);
            counts.1 += 1;
        }
    }
    counts
}

/// How many rows further down the new picture is, and how many of 100 parts are the same then. Up is less
/// than nothing.
fn shift(old: &[Row], new: &[Row], bars: Option<Bars>) -> Option<(i64, usize)> {
    let count = |old: &[Row], new: &[Row]| {
        let pairs = old.iter().zip(new).map(|(old, new)| compare(old, new));
        pairs.fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1))
    };
    let (same, all) = count(old, new);
    // Something small may move by itself.
    if same * 100 >= all * SURE {
        return Some((0, 100));
    }
    // Bars at the top and at the bottom stay, and say nothing about the rest.
    let still = Bars::between(old, new);
    if still.top == old.len() {
        // A little moves everywhere, as a video next to a page, but the page does not.
        return Some((0, 100));
    }
    let Bars { top, bottom } = still.within(bars);
    let (old, new) = (&old[top..old.len() - bottom], &new[top..new.len() - bottom]);
    let mut best = None;
    let mut most = 0;
    // The smaller step wins if two fit equally well, as in a table.
    for step in 1..old.len() {
        for (step, (same, all)) in [
            (step as i64, count(&old[step..], new)),
            (-(step as i64), count(old, &new[step..])),
        ] {
            if same > most && same >= LEAST && same * 100 >= all * ENOUGH {
                (best, most) = (Some((step, same * 100 / all)), same);
            }
        }
    }
    // Something in the middle changed, but nothing moved.
    best.or((same * 100 >= all * ENOUGH && same >= LEAST).then(|| (0, same * 100 / all)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: u32 = 160;

    /// A page with lines of made-up text, each one different, and empty rows between them.
    fn page(height: u32) -> Vec<[u8; 4]> {
        let mut seed = 5u32;
        let mut pixels = Vec::new();
        for y in 0..height {
            for _ in 0..WIDTH {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                let is_ink = y % 12 < 8 && seed >> 30 == 0;
                pixels.push(if is_ink { [20, 20, 20, 255] } else { [255; 4] });
            }
        }
        pixels
    }

    struct Window {
        page: Vec<[u8; 4]>,
        height: u32,
        top: u32,
        bottom: u32,
    }

    impl Window {
        /// What the user sees at this place, with bars that stay and a scroll bar.
        fn at(&self, place: u32) -> Picture {
            let bar = |y: u32| [(y * 7) as u8, 90, 200, 255];
            let mut pixels = Vec::new();
            for y in 0..self.height {
                for x in 0..WIDTH {
                    let is_bar = y < self.top || y >= self.height - self.bottom;
                    let mut pixel = if is_bar {
                        if x % 9 == y % 5 {
                            [0, 0, 0, 255]
                        } else {
                            bar(y)
                        }
                    } else {
                        self.page[((place + y - self.top) * WIDTH + x) as usize]
                    };
                    if !is_bar && x >= WIDTH - 4 && (y + place / 10) % 60 < 20 {
                        pixel = [120, 120, 120, 255];
                    }
                    pixels.push(pixel);
                }
            }
            Picture::new(WIDTH, self.height, pixels.concat()).unwrap()
        }

        /// The whole page without the scroll bar's column.
        fn check(&self, long: &Picture, shown: u32) {
            let inside = self.height - self.top - self.bottom;
            assert_eq!(
                long.size(),
                (WIDTH, self.top + shown + inside + self.bottom)
            );
            let rows = long.rgba().as_chunks::<4>().0.chunks(WIDTH as usize);
            for (y, row) in rows.enumerate().skip(self.top as usize) {
                let y = y - self.top as usize;
                if y < (shown + inside) as usize {
                    let page = &self.page[y * WIDTH as usize..];
                    assert!(row[..150] == page[..150], "row {y} of {}", self.top);
                }
            }
            let last = self.at(0);
            let bar = (self.bottom * WIDTH * 4) as usize;
            assert!(
                long.rgba()
                    .ends_with(&last.rgba()[last.rgba().len() - bar..])
            );
        }
    }

    #[test]
    fn a_page_is_put_together() {
        for (top, bottom) in [(0, 0), (30, 0), (0, 25), (30, 25)] {
            let window = Window {
                page: page(1500),
                height: 300,
                top,
                bottom,
            };
            let mut scroll = Scroll::new(window.at(0));
            // Also up again, and twice at the same place.
            for (place, step) in [
                (0, Step::Same),
                (3, Step::Longer),
                (100, Step::Longer),
                (100, Step::Same),
                (40, Step::Same),
                (90, Step::Same),
                (170, Step::Longer),
                (300, Step::Longer),
            ] {
                assert_eq!(
                    scroll.add(&window.at(place)),
                    step,
                    "{top} {bottom} {place}"
                );
            }
            // Too far, and then back to where it fits.
            assert_eq!(scroll.add(&window.at(900)), Step::Lost);
            assert_eq!(scroll.add(&window.at(420)), Step::Longer);
            window.check(&scroll.finish().unwrap(), 420);
        }
    }

    #[test]
    fn random_scrolling_gives_the_page() {
        let mut seed = 11u32;
        let mut random = move |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % below
        };
        let mut window = Window {
            page: page(3000),
            height: 200,
            top: 0,
            bottom: 0,
        };
        for _ in 0..30 {
            (window.top, window.bottom) = (random(40), random(40));
            let mut scroll = Scroll::new(window.at(0));
            let (mut place, mut farthest) = (0u32, 0);
            for _ in 0..25 {
                let step = random(130) as i32 - 40;
                place = place.saturating_add_signed(step).min(2700);
                assert_ne!(scroll.add(&window.at(place)), Step::Lost);
                farthest = farthest.max(place);
            }
            window.check(&scroll.finish().unwrap(), farthest);
        }
    }

    /// A program can still be painting when the picture is taken. Then the lower part is from before.
    #[test]
    fn half_painted_pictures_do_no_harm() {
        let mut seed = 7u32;
        let mut random = move |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % below
        };
        let mut window = Window {
            page: page(3000),
            height: 200,
            top: 0,
            bottom: 0,
        };
        for round in 0..40 {
            (window.top, window.bottom) = match round % 3 {
                0 => (0, 0),
                _ => (random(30), random(30)),
            };
            let mut scroll = Scroll::new(window.at(0));
            // The first step shows which bars stay.
            let mut place = 20;
            assert_eq!(scroll.add(&window.at(place)), Step::Longer);
            for _ in 0..25 {
                let next = place + 1 + random(40);
                if random(3) == 0 {
                    let painted = (random(200) * WIDTH * 4) as usize;
                    let (old, new) = (window.at(place), window.at(next));
                    let half = [&new.rgba()[..painted], &old.rgba()[painted..]].concat();
                    let half = Picture::new(WIDTH, 200, half).unwrap();
                    // It may fit nowhere, but the next one has to.
                    scroll.add(&half);
                }
                place = next;
                assert_ne!(scroll.add(&window.at(place)), Step::Lost);
            }
            // The page stands still at the end.
            assert_eq!(scroll.add(&window.at(place)), Step::Same);
            window.check(&scroll.finish().unwrap(), place);
        }
    }

    #[test]
    fn nothing_is_made_up() {
        let empty = Picture::new(50, 50, vec![255; 50 * 50 * 4]).unwrap();
        let mut scroll = Scroll::new(empty.clone());
        assert_eq!(scroll.add(&empty), Step::Same);
        assert_eq!(scroll.height(), 50);
        // Another page, and another size.
        let window = Window {
            page: page(2000),
            height: 200,
            top: 0,
            bottom: 0,
        };
        let mut scroll = Scroll::new(window.at(0));
        assert_eq!(scroll.add(&window.at(1300)), Step::Lost);
        assert_eq!(scroll.add(&empty), Step::Lost);
        assert_eq!(scroll.height(), 200);
    }

    /// As with a video next to text that stands still.
    #[test]
    fn something_can_move_beside_the_page() {
        let window = Window {
            page: page(400),
            height: 100,
            top: 0,
            bottom: 0,
        };
        let with_video = |at: u32| {
            let still = window.at(0);
            let mut pixels = still.rgba().to_vec();
            for (n, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                let (x, y) = (n as u32 % WIDTH, n as u32 / WIDTH);
                *pixel = if x < 110 {
                    [(x * 3 + y) as u8, y as u8, 0, 255]
                } else if at > 0 {
                    [(x * at + y) as u8, (y * at) as u8, 9, 255]
                } else {
                    *pixel
                };
            }
            Picture::new(WIDTH, 100, pixels).unwrap()
        };
        let mut scroll = Scroll::new(with_video(1));
        for at in 2..6 {
            assert_eq!(scroll.add(&with_video(at)), Step::Same);
            assert!(scroll.fits(&with_video(at + 1)));
        }
        assert_eq!(scroll.height(), 100);
    }

    /// Any mix of rows and columns that stay, move and change.
    #[test]
    fn random_pictures_are_fine() {
        let mut seed = 3u32;
        let mut random = move |below: u32| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) % below
        };
        for _ in 0..400 {
            let (width, height) = (1 + random(60), 1 + random(50));
            let mut next = |last: Option<&Picture>| {
                let shift = random(height);
                let (left, top) = (random(width + 1), random(height + 1));
                let colors = 1 + random(4);
                let mut pixels = Vec::new();
                for y in 0..height {
                    for x in 0..width {
                        let from = if y < top { y } else { (y + shift) % height };
                        let at = ((from * width + x) * 4) as usize;
                        match last {
                            Some(last) if x < left => {
                                pixels.extend_from_slice(&last.rgba()[at..at + 4]);
                            }
                            _ => pixels.extend([random(colors) as u8 * 60, 0, 0, 255]),
                        }
                    }
                }
                Picture::new(width, height, pixels).unwrap()
            };
            let mut last = next(None);
            let mut scroll = Scroll::new(last.clone());
            for _ in 0..6 {
                let before = scroll.height();
                last = next(Some(&last));
                let fits = scroll.fits(&last);
                let step = scroll.add(&last);
                assert_eq!(fits, step != Step::Lost);
                assert_eq!(scroll.height() > before, step == Step::Longer);
            }
            let height = scroll.height();
            assert_eq!(scroll.finish().unwrap().size(), (width, height));
        }
    }

    #[test]
    fn it_ends_before_it_is_too_high() {
        let window = Window {
            page: page(HIGHEST + 900),
            height: 600,
            top: 0,
            bottom: 0,
        };
        let mut scroll = Scroll::new(window.at(0));
        let mut place = 0;
        while scroll.add(&window.at(place + 400)) != Step::Full {
            place += 400;
        }
        assert!(scroll.height() <= HIGHEST && scroll.height() > HIGHEST - 400);
    }

    #[test]
    fn wide_pictures_end_earlier() {
        let all = |width, height| vec![0; (width * height * 4) as usize];
        let wide = Picture::new(8000, 10, all(8000, 10)).unwrap();
        assert_eq!(Scroll::new(wide).highest, 12_500);
        let narrow = Picture::new(10, 10, all(10, 10)).unwrap();
        assert_eq!(Scroll::new(narrow).highest, HIGHEST as usize);
    }

    #[test]
    fn tiny_pictures_are_fine() {
        for (width, height) in [(1, 1), (3, 2), (20, 1), (1, 40)] {
            let all =
                |value| Picture::new(width, height, vec![value; (width * height * 4) as usize]);
            let mut scroll = Scroll::new(all(1).unwrap());
            scroll.add(&all(200).unwrap());
            assert_eq!(scroll.finish().unwrap().size().0, width);
        }
    }
}
