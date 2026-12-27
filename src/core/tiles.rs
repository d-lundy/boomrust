//! Cuts the drawn document into squares, so that a change redraws only what it touches.
//!
//! `T` is what the window makes of a square's pixels, for example a texture.

use std::collections::HashMap;

use super::{
    document::{Cover, Document, ItemId, Shape, State},
    geometry::Area,
    render::{Renderer, TextEngine},
};

/// Side of a square in pixels of the screen, unless the picture is shrunk.
const SIDE: i32 = 512;
/// Side of a shrunk square in pixels of the picture.
const SHRUNK_SIDE: i32 = 1024;

/// How often to halve the picture, or, below zero, to double it.
type Level = i32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Key {
    level: Level,
    column: i32,
    row: i32,
}

struct Tile<T> {
    area: Area,
    made: T,
}

pub struct Tiles<T> {
    renderer: Renderer,
    tiles: HashMap<Key, Tile<T>>,
    /// What the squares show.
    drawn: Option<State>,
    areas: HashMap<ItemId, Area>,
    /// Squares that are no longer needed. The window has to free them.
    old: Vec<T>,
}

impl<T> Default for Tiles<T> {
    fn default() -> Self {
        Self {
            renderer: Renderer::default(),
            tiles: HashMap::new(),
            drawn: None,
            areas: HashMap::new(),
            old: Vec::new(),
        }
    }
}

/// Shrunk pictures are averaged down to at least the size on screen, and enlarged ones are
/// doubled without smoothing, so single pixels stay visible.
fn level(scale: f32) -> Level {
    let level = (1.0 / scale).log2();
    // A hair below a whole number still counts as that number.
    (level + 0.001).floor().clamp(-5.0, 10.0) as Level
}

fn side(level: Level) -> i32 {
    if level > 0 {
        SHRUNK_SIDE
    } else {
        SIDE >> -level
    }
}

impl<T: Clone> Tiles<T> {
    pub fn renderer(&mut self) -> &mut Renderer {
        &mut self.renderer
    }

    /// Everything to show of `visible`, with the area of the picture that each square covers.
    /// `make` gets a width, a height and RGBA pixels.
    pub fn show(
        &mut self,
        document: &Document,
        visible: Area,
        scale: f32,
        text: &dyn TextEngine,
        mut make: impl FnMut(u32, u32, Vec<u8>) -> T,
    ) -> Vec<(Area, T)> {
        self.forget_changed(document, text);
        let level = level(scale);
        let side = side(level);
        let visible = visible.intersect(document.state().crop);
        let mut wanted = HashMap::new();
        if !visible.is_empty() {
            for row in visible.top.div_euclid(side)..=(visible.bottom - 1).div_euclid(side) {
                for column in visible.left.div_euclid(side)..=(visible.right - 1).div_euclid(side) {
                    let area = Area::new(
                        column * side,
                        row * side,
                        (column + 1) * side,
                        (row + 1) * side,
                    );
                    let key = Key { level, column, row };
                    wanted.insert(key, area.intersect(document.state().crop));
                }
            }
        }

        let (keep, old): (HashMap<_, _>, HashMap<_, _>) = std::mem::take(&mut self.tiles)
            .into_iter()
            .partition(|(key, _)| wanted.contains_key(key));
        self.tiles = keep;
        self.old.extend(old.into_values().map(|tile| tile.made));

        let missing: Vec<_> = wanted
            .iter()
            .filter(|(key, _)| !self.tiles.contains_key(key))
            .map(|(key, area)| (*key, *area))
            .collect();
        // Blurring depends on the whole hidden area. Do it once, not once for each square.
        let all = missing
            .iter()
            .map(|(_, area)| *area)
            .reduce(Area::union)
            .unwrap_or_default();
        let together = (missing.len() > 1 && has_blur(document, all))
            .then(|| self.renderer.draw(document, all, text));
        for (key, area) in missing {
            let pixels = match &together {
                Some(pixels) => cut(pixels, all, area),
                None => self.renderer.draw(document, area, text),
            };
            let (width, height, pixels) = resize(pixels, area, level);
            let made = make(width, height, pixels);
            self.tiles.insert(key, Tile { area, made });
        }
        self.tiles
            .values()
            .map(|tile| (tile.area, tile.made.clone()))
            .collect()
    }

    /// Squares that were replaced since the last call.
    pub fn take_old(&mut self) -> Vec<T> {
        std::mem::take(&mut self.old)
    }

    fn forget_changed(&mut self, document: &Document, text: &dyn TextEngine) {
        let state = document.state();
        let Some(drawn) = self.drawn.take() else {
            self.remember(document, text);
            return;
        };
        if drawn == *state {
            self.drawn = Some(drawn);
            return;
        }
        if drawn.crop != state.crop || drawn.turned != state.turned {
            self.old
                .extend(self.tiles.drain().map(|(_, tile)| tile.made));
            self.remember(document, text);
            return;
        }

        // The lowest spotlight dims everything below it.
        let lowest = |state: &State| {
            let mut items = state.items.iter();
            items.position(|item| matches!(item.shape, Shape::Spotlight { .. }))
        };
        if lowest(&drawn) != lowest(state) {
            self.old
                .extend(self.tiles.drain().map(|(_, tile)| tile.made));
            self.remember(document, text);
            return;
        }

        let before = std::mem::take(&mut self.areas);
        self.remember(document, text);
        let mut dirty: Vec<Area> = Vec::new();
        // Compare place by place. An item that moved up or down the stack differs twice.
        for index in 0..drawn.items.len().max(state.items.len()) {
            let (old, new) = (drawn.items.get(index), state.items.get(index));
            if old == new {
                continue;
            }
            dirty.extend(old.and_then(|item| before.get(&item.id)));
            dirty.extend(new.and_then(|item| self.areas.get(&item.id)));
        }
        // Blur spreads a change over its whole area.
        for item in &state.items {
            if is_blur(&item.shape)
                && let Some(area) = self.areas.get(&item.id)
                && dirty.iter().any(|change| change.touches(*area))
            {
                dirty.push(*area);
            }
        }
        let (keep, old): (HashMap<_, _>, HashMap<_, _>) = std::mem::take(&mut self.tiles)
            .into_iter()
            .partition(|(_, tile)| !dirty.iter().any(|change| change.touches(tile.area)));
        self.tiles = keep;
        self.old.extend(old.into_values().map(|tile| tile.made));
    }

    fn remember(&mut self, document: &Document, text: &dyn TextEngine) {
        self.areas = document
            .state()
            .items
            .iter()
            .map(|item| (item.id, self.renderer.area_of(item, document, text)))
            .collect();
        self.drawn = Some(document.state().clone());
    }
}

fn has_blur(document: &Document, within: Area) -> bool {
    document.state().items.iter().any(|item| {
        matches!(item.shape, Shape::Hide { area, outside, .. }
            if is_blur(&item.shape) && (outside || area.touches(within)))
    })
}

fn is_blur(shape: &Shape) -> bool {
    matches!(shape, Shape::Hide { cover, .. } if *cover != Cover::Solid)
}

fn cut(pixels: &[u8], from: Area, area: Area) -> Vec<u8> {
    let row = from.width() as usize * 4;
    let start = (area.left - from.left) as usize * 4;
    let length = area.width() as usize * 4;
    (area.top..area.bottom)
        .flat_map(|y| {
            let at = (y - from.top) as usize * row + start;
            &pixels[at..at + length]
        })
        .copied()
        .collect()
}

fn resize(pixels: Vec<u8>, area: Area, level: Level) -> (u32, u32, Vec<u8>) {
    let (width, height) = (area.width() as usize, area.height() as usize);
    if level == 0 {
        return (width as u32, height as u32, pixels);
    }
    if level < 0 {
        let factor = 1 << -level;
        let mut out = Vec::with_capacity(pixels.len() * factor * factor);
        for row in pixels.chunks_exact(width * 4) {
            let start = out.len();
            for pixel in row.as_chunks::<4>().0 {
                for _ in 0..factor {
                    out.extend_from_slice(pixel);
                }
            }
            let end = out.len();
            for _ in 1..factor {
                out.extend_from_within(start..end);
            }
        }
        return ((width * factor) as u32, (height * factor) as u32, out);
    }

    let block = 1usize << level;
    let (to_width, to_height) = (width.div_ceil(block), height.div_ceil(block));
    let mut out = Vec::with_capacity(to_width * to_height * 4);
    let mut sums = vec![[0u32; 5]; to_width];
    for rows in pixels.chunks(width * 4 * block) {
        sums.fill([0; 5]);
        for row in rows.chunks_exact(width * 4) {
            for (block, sum) in row.chunks(block * 4).zip(&mut sums) {
                for [r, g, b, a] in block.as_chunks::<4>().0 {
                    // Clear pixels have no say in the color.
                    let alpha = u32::from(*a);
                    sum[0] += u32::from(*r) * alpha;
                    sum[1] += u32::from(*g) * alpha;
                    sum[2] += u32::from(*b) * alpha;
                    sum[3] += alpha;
                    sum[4] += 1;
                }
            }
        }
        for [r, g, b, alpha, count] in &sums {
            let color = |sum: &u32| ((sum + alpha / 2) / (*alpha).max(1)) as u8;
            let alpha = ((alpha + count / 2) / (*count).max(1)) as u8;
            out.extend_from_slice(&[color(r), color(g), color(b), alpha]);
        }
    }
    (to_width as u32, to_height as u32, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_the_scale() {
        for (scale, expected) in [
            (1.0, 0),
            (0.6, 0),
            (0.5, 1),
            (0.3, 1),
            (0.25, 2),
            (1.5, -1),
            (2.0, -1),
            (4.0, -2),
            (32.0, -5),
        ] {
            assert_eq!(level(scale), expected, "at {scale}");
        }
    }

    #[test]
    fn shrinking_averages_and_enlarging_repeats() {
        let pixels = vec![
            0, 0, 0, 255, 100, 200, 40, 255, 9, 9, 9, 255, //
            100, 0, 40, 255, 200, 200, 80, 255, 9, 9, 9, 255,
        ];
        let area = Area::of_size(3, 2);
        let (width, height, small) = resize(pixels.clone(), area, 1);
        assert_eq!((width, height), (2, 1));
        assert_eq!(small, [100, 100, 40, 255, 9, 9, 9, 255]);
        let (width, height, large) = resize(pixels.clone(), area, -1);
        assert_eq!((width, height), (6, 4));
        assert_eq!(large[4..8], pixels[..4]);
        assert_eq!(large[24..28], pixels[..4]);
        assert_eq!(large[72..76], pixels[12..16]);
    }
}
