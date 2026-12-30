//! Draws a document. The editor window and the exported file both use this, so they show
//! exactly the same pixels.

use std::{collections::HashMap, sync::Arc};

use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Rect, Stroke, StrokeDash, Transform,
};

use super::{
    document::{Color, Cover, Document, Font, Item, ItemId, Shape, curve},
    geometry::{Area, Orientation, Point, point},
    picture::Picture,
    style::{Dash, Heads},
};

/// Draws text. The system does this, so tests and fuzzing can use a simple stand-in.
pub trait TextEngine {
    /// The size of the text in pixels, for letters `size` pixels high.
    fn measure(&self, text: &str, size: f32, font: &Font) -> (f32, f32);

    /// RGBA with alpha multiplied in, `width` x `height` pixels.
    fn draw(
        &self,
        text: &str,
        size: f32,
        font: &Font,
        color: Color,
        width: u32,
        height: u32,
    ) -> Vec<u8>;
}

/// A drawn item, in pixels of the document.
struct Sprite {
    area: Area,
    ink: Ink,
}

enum Ink {
    /// How much of `color` covers each pixel.
    Coverage {
        mask: Vec<u8>,
        color: Color,
        opacity: u8,
    },
    /// RGBA with alpha multiplied in.
    Pixels(Vec<u8>),
    Hide {
        cover: Cover,
        color: Color,
        size: f32,
        /// Stays visible, and everything around it is hidden.
        keep: Option<Area>,
    },
    Spotlight,
}

/// Remembers drawn items between frames.
#[derive(Default)]
pub struct Renderer {
    sprites: HashMap<ItemId, (Arc<Item>, Arc<Sprite>)>,
    canvas: Area,
}

impl Renderer {
    /// The area an item covers, including its line width.
    pub fn area_of(
        &mut self,
        item: &Arc<Item>,
        document: &Document,
        text: &dyn TextEngine,
    ) -> Area {
        self.sprite(item, document, text).area
    }

    /// Draws the visible part of the document.
    pub fn export(&mut self, document: &Document, text: &dyn TextEngine) -> Picture {
        let area = document.state().crop;
        let mut pixels = self.draw(document, area, text);
        // A clear pixel can still hold a color that the user can't see. It must not get out.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            if pixel[3] == 0 {
                *pixel = [0; 4];
            }
        }
        let Some(frame) = document.state().frame else {
            return Picture::new(area.width(), area.height(), pixels)
                .expect("a crop is a valid picture");
        };
        let (width, height, framed) = frame.wrap(area.size(), &pixels);
        Picture::new(width, height, framed).expect("a frame that is too large is refused")
    }

    /// Draws `area`, which must lie inside `Document::canvas`, as RGBA.
    pub fn draw(&mut self, document: &Document, area: Area, text: &dyn TextEngine) -> Vec<u8> {
        let items = &document.state().items;
        self.sprites
            .retain(|id, _| items.iter().any(|item| item.id == *id));
        let sprites: Vec<_> = items
            .iter()
            .map(|item| self.sprite(item, document, text))
            .collect();

        // A blurred pixel depends on the whole hidden area, so draw all of it.
        let mut whole = area;
        loop {
            let before = whole;
            for sprite in &sprites {
                if let Ink::Hide { cover, .. } = &sprite.ink
                    && *cover != Cover::Solid
                    && sprite.area.touches(whole)
                {
                    whole = whole.union(sprite.area);
                }
            }
            if whole == before {
                break;
            }
        }

        let mut canvas = Canvas {
            area: whole,
            pixels: document.base().part(whole),
        };
        let mut is_dimmed = false;
        for sprite in &sprites {
            if matches!(sprite.ink, Ink::Spotlight) {
                // All of them work together, where the lowest one is.
                if !is_dimmed {
                    canvas.dim(&sprites);
                }
                is_dimmed = true;
            } else {
                canvas.put(sprite);
            }
        }
        if whole == area {
            canvas.pixels
        } else {
            canvas.part(area)
        }
    }

    fn sprite(
        &mut self,
        item: &Arc<Item>,
        document: &Document,
        text: &dyn TextEngine,
    ) -> Arc<Sprite> {
        let canvas = document.canvas();
        if self.canvas != canvas {
            self.sprites.clear();
            self.canvas = canvas;
        }
        if let Some((known, sprite)) = self.sprites.get(&item.id)
            && known == item
        {
            return sprite.clone();
        }
        let sprite = Arc::new(sprite(item, canvas, text));
        self.sprites.insert(item.id, (item.clone(), sprite.clone()));
        sprite
    }
}

fn sprite(item: &Item, picture: Area, text: &dyn TextEngine) -> Sprite {
    let mut sprite = solid_sprite(item, picture, text);
    let alpha = item.style.alpha();
    match &mut sprite.ink {
        Ink::Coverage { opacity, .. } => *opacity = alpha,
        Ink::Pixels(pixels) if alpha < 255 => {
            for channel in pixels {
                *channel = mul(*channel, alpha);
            }
        }
        // What hides something is never half clear.
        _ => {}
    }
    sprite
}

fn solid_sprite(item: &Item, picture: Area, text: &dyn TextEngine) -> Sprite {
    let nothing = Sprite {
        area: Area::default(),
        ink: Ink::Pixels(Vec::new()),
    };
    let coverage = |mask: Option<(Area, Vec<u8>)>| match mask {
        Some((area, mask)) => Sprite {
            area,
            ink: Ink::Coverage {
                mask,
                color: item.color,
                opacity: 255,
            },
        },
        None => Sprite {
            area: Area::default(),
            ink: Ink::Pixels(Vec::new()),
        },
    };
    let style = item.style;
    let stroke = |path: Option<Path>| dashed(path?, style.dash, round(item.size));
    match &item.shape {
        Shape::Pen { points } | Shape::Highlighter { points } => {
            coverage(fill(picture, &[stroke(line(points))]))
        }
        Shape::Arrow { from, to, bend } => {
            coverage(fill(picture, &arrow(item, &curve(*from, *to, *bend))))
        }
        Shape::Rectangle { .. } | Shape::Ellipse { .. } => {
            let (low, high) = item.bounds();
            let bounds = Rect::from_ltrb(low.x, low.y, high.x, high.y);
            let is_box = matches!(item.shape, Shape::Rectangle { .. });
            let path = bounds.and_then(|bounds| match style.corners {
                _ if !is_box => PathBuilder::from_oval(bounds),
                0 => Some(PathBuilder::from_rect(bounds)),
                corners => rounded(bounds, corners.into()),
            });
            let mut width = round(item.size);
            if is_box && style.corners == 0 {
                width.line_join = LineJoin::Miter;
            }
            // The inside is as large as the outside of the line would be.
            let dash = if style.is_filled {
                Dash::Solid
            } else {
                style.dash
            };
            let inside = path.clone().filter(|_| style.is_filled);
            let line = path.and_then(|path| dashed(path, dash, width));
            coverage(fill(picture, &[inside, line]))
        }
        Shape::Marker { at, number } => marker(*at, *number, item, text),
        Shape::Spotlight { area } => Sprite {
            area: area.intersect(picture),
            ink: Ink::Spotlight,
        },
        Shape::Image {
            picture: image,
            turned,
            ..
        } => {
            let (low, high) = item.bounds();
            let place = Area::new(
                low.x.round() as i32,
                low.y.round() as i32,
                high.x.round() as i32,
                high.y.round() as i32,
            );
            let area = place.intersect(picture);
            if area.is_empty() {
                return nothing;
            }
            Sprite {
                area,
                ink: Ink::Pixels(scaled(image, *turned, place, area)),
            }
        }
        Shape::Text {
            at,
            text: words,
            size,
            turned,
            font,
        } => {
            let (width, height) = (size.0.ceil(), size.1.ceil());
            if !(width >= 1.0 && height >= 1.0) {
                return nothing;
            }
            // No more than 128 MB. Text far past the edge of any picture is cut.
            let width = width.min(32_768.0);
            let height = height.min((32.0 * 1024.0 * 1024.0 / width).floor());
            let upright = (width as u32, height as u32);
            let color = if style.is_filled {
                readable_on(item.color)
            } else {
                item.color
            };
            let pixels = text.draw(words, item.size, font, color, upright.0, upright.1);
            let (mut left, mut top) = (at.x.round() as i32, at.y.round() as i32);
            let (upright, pixels) = if style.is_filled {
                let edge = text_edge(item.size);
                (left, top) = (left.saturating_sub(edge), top.saturating_sub(edge));
                on_box(&pixels, upright, edge, item.color)
            } else {
                (upright, pixels)
            };
            let pixels = turned.apply(&pixels, upright);
            let (width, height) = turned.size(upright);
            Sprite {
                area: Area::new(
                    left,
                    top,
                    left.saturating_add(width as i32),
                    top.saturating_add(height as i32),
                ),
                ink: Ink::Pixels(pixels),
            }
        }
        Shape::Hide {
            area,
            cover,
            outside,
        } => Sprite {
            area: if *outside {
                picture
            } else {
                area.intersect(picture)
            },
            ink: Ink::Hide {
                cover: *cover,
                color: item.color,
                size: item.size,
                keep: outside.then_some(*area),
            },
        },
    }
}

/// Black or white.
pub fn readable_on(color: Color) -> Color {
    let [r, g, b] = color.map(u32::from);
    let is_light = r * 299 + g * 587 + b * 114 > 160_000;
    if is_light { [0; 3] } else { [255; 3] }
}

/// How far the box behind a text reaches past it.
fn text_edge(size: f32) -> i32 {
    (size * 0.25).ceil().max(2.0) as i32
}

/// Puts a text on a box with round corners.
fn on_box(
    text: &[u8],
    (width, height): (u32, u32),
    edge: i32,
    color: Color,
) -> ((u32, u32), Vec<u8>) {
    let place = Area::new(edge, edge, edge + width as i32, edge + height as i32);
    let whole = Area::of_size(width + 2 * edge as u32, height + 2 * edge as u32);
    let mut canvas = Canvas {
        area: whole,
        pixels: vec![0; whole.width() as usize * whole.height() as usize * 4],
    };
    let bounds = Rect::from_xywh(0.0, 0.0, whole.width() as f32, whole.height() as f32);
    canvas.paint(bounds.and_then(|all| rounded(all, edge as f32)), color);
    canvas.blend(place, place, |at| {
        let pixel = &text[at * 4..at * 4 + 4];
        [pixel[0], pixel[1], pixel[2], pixel[3]]
    });
    (whole.size(), canvas.pixels)
}

/// A circle with a number, in black or white, whichever is easier to read.
fn marker(at: Point, number: u32, item: &Item, text: &dyn TextEngine) -> Sprite {
    let side = item.size.ceil() as u32 + 2;
    let corner = point(
        (at.x - side as f32 / 2.0).round(),
        (at.y - side as f32 / 2.0).round(),
    );
    let area = Area::new(
        corner.x as i32,
        corner.y as i32,
        (corner.x as i32).saturating_add(side as i32),
        (corner.y as i32).saturating_add(side as i32),
    );
    let whole = Area::of_size(side, side);
    let half = side as f32 / 2.0;
    let mut canvas = Canvas {
        area: whole,
        pixels: vec![0; side as usize * side as usize * 4],
    };
    let circle = PathBuilder::from_circle(half, half, item.size / 2.0);
    canvas.paint(circle, item.color);
    let color = readable_on(item.color);
    let words = number.to_string();
    let letters = item.size * [0.62, 0.52, 0.4, 0.32][(words.len() - 1).min(3)];
    let font = Font::default();
    let (width, height) = text.measure(&words, letters, &font);
    let (width, height) = (width.ceil().max(1.0), height.ceil().max(1.0));
    let (left, top) = (
        (half - width / 2.0).round() as i32,
        (half - height / 2.0).round() as i32,
    );
    let place = Area::new(left, top, left + width as i32, top + height as i32);
    let pixels = text.draw(&words, letters, &font, color, width as u32, height as u32);
    canvas.blend(place, place.intersect(whole), |at| {
        let pixel = &pixels[at * 4..at * 4 + 4];
        [pixel[0], pixel[1], pixel[2], pixel[3]]
    });
    // `blend` leaves colors without alpha multiplied in where it touched a clear pixel, so
    // the number has to stay inside the circle, and it does.
    Sprite {
        area,
        ink: Ink::Pixels(canvas.pixels),
    }
}

/// The part of `place` that lies in `area`, filled with the image, with alpha multiplied in.
fn scaled(image: &Picture, turned: Orientation, place: Area, area: Area) -> Vec<u8> {
    let mut size = turned.size(image.size());
    let mut pixels = turned.apply(image.rgba(), image.size());
    for pixel in pixels.as_chunks_mut::<4>().0 {
        *pixel = with_alpha(*pixel);
    }
    // Halving first keeps small copies smooth.
    while size.0 >= place.width() * 2 && size.1 >= place.height() * 2 && size.0.min(size.1) > 1 {
        let (width, height) = (size.0 as usize / 2, size.1 as usize / 2);
        let from = pixels.as_chunks::<4>().0;
        let mut half = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let at = y * 2 * size.0 as usize + x * 2;
                let four = [at, at + 1, at + size.0 as usize, at + size.0 as usize + 1];
                let four = four.map(|at| from[at].map(u32::from));
                let channels = std::array::from_fn::<_, 4, _>(|channel| {
                    let sum: u32 = four.iter().map(|pixel| pixel[channel]).sum();
                    ((sum + 2) / 4) as u8
                });
                half.extend_from_slice(&channels);
            }
        }
        pixels = half;
        size = (width as u32, height as u32);
    }
    let from = pixels.as_chunks::<4>().0;
    // For each side: the two source pixels to mix, and how much of the second.
    let steps = |start: i32, end: i32, low: i32, length: u32, side: u32| -> Vec<_> {
        let last = side as usize - 1;
        (start..end)
            .map(|at| {
                let at = (at - low) as f32 + 0.5;
                let at = (at * side as f32 / length as f32 - 0.5).clamp(0.0, last as f32);
                (at as usize, (at as usize + 1).min(last), at.fract())
            })
            .collect()
    };
    let columns = steps(area.left, area.right, place.left, place.width(), size.0);
    let rows = steps(area.top, area.bottom, place.top, place.height(), size.1);
    let mut out = Vec::with_capacity(columns.len() * rows.len() * 4);
    for (above, below, down) in rows {
        let line = |y: usize| &from[y * size.0 as usize..(y + 1) * size.0 as usize];
        let (above, below) = (line(above), line(below));
        for (left, right, along) in &columns {
            for channel in 0..4 {
                let mix = |row: &[[u8; 4]]| {
                    let (a, b) = (row[*left][channel], row[*right][channel]);
                    f32::from(a) * (1.0 - along) + f32::from(b) * along
                };
                out.push((mix(above) * (1.0 - down) + mix(below) * down).round() as u8);
            }
        }
    }
    out
}

fn round(width: f32) -> Stroke {
    Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Stroke::default()
    }
}

/// The outline of a path, in pieces if wanted.
fn dashed(path: Path, dash: Dash, mut stroke: Stroke) -> Option<Path> {
    let width = stroke.width;
    let steps = match dash {
        Dash::Solid => return path.stroke(&stroke, 1.0),
        // The round ends make each piece one width longer.
        Dash::Dashed => vec![width * 2.0, width * 2.5],
        Dash::Dotted => vec![0.01, width * 2.0],
    };
    stroke.line_cap = LineCap::Round;
    // A line of too many pieces stays whole.
    let pieces = StrokeDash::new(steps, 0.0).and_then(|dash| path.dash(&dash, 1.0));
    pieces.unwrap_or(path).stroke(&stroke, 1.0)
}

fn rounded(bounds: Rect, corner: f32) -> Option<Path> {
    // How far the control points of a quarter circle are from its ends.
    const ARC: f32 = 0.447_715_3;
    let corner = corner.min(bounds.width() / 2.0).min(bounds.height() / 2.0);
    let near = corner * ARC;
    let (left, top, right, bottom) = (bounds.left(), bounds.top(), bounds.right(), bounds.bottom());
    let mut path = PathBuilder::new();
    path.move_to(left + corner, top);
    path.line_to(right - corner, top);
    path.cubic_to(right - near, top, right, top + near, right, top + corner);
    path.line_to(right, bottom - corner);
    path.cubic_to(
        right,
        bottom - near,
        right - near,
        bottom,
        right - corner,
        bottom,
    );
    path.line_to(left + corner, bottom);
    path.cubic_to(
        left + near,
        bottom,
        left,
        bottom - near,
        left,
        bottom - corner,
    );
    path.line_to(left, top + corner);
    path.cubic_to(left, top + near, left + near, top, left + corner, top);
    path.close();
    path.finish()
}

/// A smooth line through the points.
fn line(points: &[Point]) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    let mut path = PathBuilder::new();
    path.move_to(first.x, first.y);
    match rest {
        // A dot. The round ends make it visible.
        [] => path.line_to(first.x + 0.01, first.y),
        [last] => path.line_to(last.x, last.y),
        _ => {
            for pair in rest.windows(2) {
                let middle = point(
                    f32::midpoint(pair[0].x, pair[1].x),
                    f32::midpoint(pair[0].y, pair[1].y),
                );
                path.quad_to(pair[0].x, pair[0].y, middle.x, middle.y);
            }
            let last = rest[rest.len() - 1];
            path.line_to(last.x, last.y);
        }
    }
    path.finish()
}

/// The shaft and the tips of an arrow, along these points.
fn arrow(item: &Item, points: &[Point]) -> Vec<Option<Path>> {
    let (width, style) = (item.size, item.style);
    let length: f32 = points.windows(2).map(|pair| apart(pair[0], pair[1])).sum();
    if length.is_nan() || length < 0.5 {
        return Vec::new();
    }
    let polyline = |points: &[Point]| {
        let mut path = PathBuilder::new();
        for (n, at) in points.iter().enumerate() {
            if n == 0 {
                path.move_to(at.x, at.y);
            } else {
                path.line_to(at.x, at.y);
            }
        }
        path.finish()
    };
    let shaft = |points: &[Point]| dashed(polyline(points)?, style.dash, round(width));
    let most = match style.heads {
        Heads::None => return vec![shaft(points)],
        Heads::End => length,
        Heads::Both => length / 2.0,
    };
    let head = (width * 4.0).max(10.0).min(most);
    let mut points = points.to_vec();
    let mut tips = Vec::new();
    for _ in 0..if style.heads == Heads::Both { 2 } else { 1 } {
        let Some(tip) = points.last().copied() else {
            break;
        };
        let base = shortened(&points, head).1;
        let long = apart(tip, base).max(0.01);
        let (dx, dy) = ((tip.x - base.x) / long, (tip.y - base.y) / long);
        let base = point(tip.x - dx * head, tip.y - dy * head);
        let side = |half: f32| point(base.x - dy * half, base.y + dx * half);
        if style.is_open {
            let half = head * 0.6;
            let line = polyline(&[side(half), tip, side(-half)]);
            tips.push(line.and_then(|line| line.stroke(&round(width), 1.0)));
        } else {
            let half = head * 0.45;
            let mut path = PathBuilder::new();
            path.move_to(tip.x, tip.y);
            for corner in [side(half), side(-half)] {
                path.line_to(corner.x, corner.y);
            }
            path.close();
            tips.push(path.finish());
            // Stop the shaft inside the tip, so its round end does not stick out.
            points = shortened(&points, head * 0.8).0;
        }
        points.reverse();
    }
    tips.push(shaft(&points));
    tips
}

fn apart(a: Point, b: Point) -> f32 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// The line without its last part of this length, and where it ends now.
fn shortened(points: &[Point], mut by: f32) -> (Vec<Point>, Point) {
    let mut points = points.to_vec();
    while let [.., before, last] = points[..] {
        let length = apart(before, last);
        if by < length {
            let left = by / length;
            let end = point(
                last.x - (last.x - before.x) * left,
                last.y - (last.y - before.y) * left,
            );
            points.pop();
            points.push(end);
            break;
        }
        if points.len() == 2 {
            break;
        }
        by -= length;
        points.pop();
    }
    let end = points.last().copied().unwrap_or_default();
    // All of a short line is the tip.
    let first = points.first().copied().unwrap_or_default();
    if points.len() == 2 && by >= apart(first, end) && by > 0.0 {
        return (vec![first, first], first);
    }
    (points, end)
}

/// How much of each pixel the paths cover, for the part inside the picture.
fn fill(picture: Area, paths: &[Option<Path>]) -> Option<(Area, Vec<u8>)> {
    let area = paths
        .iter()
        .flatten()
        .map(|path| {
            let bounds = path.bounds();
            Area::around(
                point(bounds.left(), bounds.top()),
                point(bounds.right(), bounds.bottom()),
            )
        })
        .reduce(Area::union)?
        .grow(1)
        .intersect(picture);
    if area.is_empty() {
        return None;
    }
    let mut mask = Mask::new(area.width(), area.height())?;
    let shift = Transform::from_translate(-(area.left as f32), -(area.top as f32));
    for path in paths.iter().flatten() {
        mask.fill_path(path, FillRule::Winding, true, shift);
    }
    Some((area, mask.data().to_vec()))
}

struct Canvas {
    area: Area,
    pixels: Vec<u8>,
}

impl Canvas {
    /// Fills a shape on a canvas that is still clear.
    fn paint(&mut self, path: Option<Path>, color: Color) {
        let Some((area, mask)) = fill(self.area, &[path]) else {
            return;
        };
        for (y, row) in (area.top..area.bottom).zip(mask.chunks_exact(area.width() as usize)) {
            let pixels = self.row(area, y).as_chunks_mut::<4>().0;
            for (pixel, alpha) in pixels.iter_mut().zip(row) {
                let [r, g, b] = color.map(|channel| mul(channel, *alpha));
                *pixel = [r, g, b, *alpha];
            }
        }
    }

    fn put(&mut self, sprite: &Sprite) {
        let area = sprite.area.intersect(self.area);
        if area.is_empty() {
            return;
        }
        // Hide everything, then put back what stays.
        let kept = match sprite.ink {
            Ink::Hide {
                keep: Some(keep), ..
            } => {
                let keep = keep.intersect(area);
                (!keep.is_empty()).then(|| (keep, self.part(keep)))
            }
            _ => None,
        };
        match &sprite.ink {
            Ink::Coverage {
                mask,
                color,
                opacity,
            } => self.blend(sprite.area, area, |at| {
                let alpha = mul(mask[at], *opacity);
                let [r, g, b] = color.map(|channel| mul(channel, alpha));
                [r, g, b, alpha]
            }),
            Ink::Pixels(pixels) => self.blend(sprite.area, area, |at| {
                [
                    pixels[at * 4],
                    pixels[at * 4 + 1],
                    pixels[at * 4 + 2],
                    pixels[at * 4 + 3],
                ]
            }),
            Ink::Hide {
                cover: Cover::Solid,
                color: [r, g, b],
                ..
            } => {
                for y in area.top..area.bottom {
                    for pixel in self.row(area, y).as_chunks_mut::<4>().0 {
                        *pixel = [*r, *g, *b, 255];
                    }
                }
            }
            Ink::Hide {
                cover: Cover::Pixelate,
                size,
                ..
            } => self.pixelate(area, strength(*size)),
            Ink::Hide {
                cover: Cover::Blur,
                size,
                ..
            } => self.blur(area, strength(*size)),
            Ink::Spotlight => {}
        }
        if let Some((area, pixels)) = kept {
            let rows = pixels.chunks_exact(area.width() as usize * 4);
            for (y, row) in (area.top..area.bottom).zip(rows) {
                self.row(area, y).copy_from_slice(row);
            }
        }
    }

    fn row(&mut self, area: Area, y: i32) -> &mut [u8] {
        let start = ((y - self.area.top) as usize * self.area.width() as usize
            + (area.left - self.area.left) as usize)
            * 4;
        &mut self.pixels[start..start + area.width() as usize * 4]
    }

    fn part(&mut self, area: Area) -> Vec<u8> {
        (area.top..area.bottom)
            .flat_map(|y| self.row(area, y).to_vec())
            .collect()
    }

    /// Puts ink over the canvas. `ink` gives a color with alpha multiplied in.
    fn blend(&mut self, sprite: Area, area: Area, ink: impl Fn(usize) -> [u8; 4]) {
        for y in area.top..area.bottom {
            let start = (y - sprite.top) as usize * sprite.width() as usize
                + (area.left - sprite.left) as usize;
            for (x, pixel) in self
                .row(area, y)
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .enumerate()
            {
                *pixel = over(ink(start + x), *pixel);
            }
        }
    }

    /// Darkens everything that no spotlight covers.
    fn dim(&mut self, sprites: &[Arc<Sprite>]) {
        const LEFT: u8 = 105; // 41%
        let lit: Vec<Area> = sprites
            .iter()
            .filter(|sprite| matches!(sprite.ink, Ink::Spotlight))
            .map(|sprite| sprite.area)
            .collect();
        let area = self.area;
        for y in area.top..area.bottom {
            let lit: Vec<_> = lit
                .iter()
                .filter(|lit| (lit.top..lit.bottom).contains(&y))
                .map(|lit| lit.left..lit.right)
                .collect();
            let row = self.row(area, y).as_chunks_mut::<4>().0;
            for (x, pixel) in (area.left..area.right).zip(row) {
                if !lit.iter().any(|lit| lit.contains(&x)) {
                    for channel in &mut pixel[..3] {
                        *channel = mul(*channel, LEFT);
                    }
                }
            }
        }
    }

    fn pixelate(&mut self, area: Area, block: i32) {
        // The last block takes what is left over. A block of its own could be a single pixel,
        // which would show that pixel as it is.
        let end = |start: i32, end: i32| {
            if end - start < block * 2 {
                end
            } else {
                start + block
            }
        };
        let mut top = area.top;
        while top < area.bottom {
            let bottom = end(top, area.bottom);
            let mut left = area.left;
            while left < area.right {
                let right = end(left, area.right);
                let tile = Area::new(left, top, right, bottom);
                let mut sum = [0u64; 4];
                for y in tile.top..tile.bottom {
                    for pixel in self.row(tile, y).as_chunks::<4>().0 {
                        for (sum, channel) in sum.iter_mut().zip(with_alpha(*pixel)) {
                            *sum += u64::from(channel);
                        }
                    }
                }
                let count = u64::from(tile.width()) * u64::from(tile.height());
                let average = without_alpha(sum.map(|sum| ((sum + count / 2) / count) as u8));
                for y in tile.top..tile.bottom {
                    self.row(tile, y).as_chunks_mut::<4>().0.fill(average);
                }
                left = right;
            }
            top = bottom;
        }
    }

    /// Three box blurs, which together look like a Gaussian blur. Only pixels inside the
    /// area count, so nothing leaks in or out.
    fn blur(&mut self, area: Area, radius: i32) {
        let (width, height) = (area.width() as usize, area.height() as usize);
        let mut pixels = self.part(area);
        for pixel in pixels.as_chunks_mut::<4>().0 {
            *pixel = with_alpha(*pixel);
        }
        let mut line = Vec::new();
        for _ in 0..3 {
            for y in 0..height {
                box_blur(&mut pixels, y * width, 1, width, radius as usize, &mut line);
            }
            for x in 0..width {
                box_blur(&mut pixels, x, width, height, radius as usize, &mut line);
            }
        }
        for pixel in pixels.as_chunks_mut::<4>().0 {
            *pixel = without_alpha(*pixel);
        }
        for (y, row) in (area.top..area.bottom).zip(pixels.chunks_exact(width * 4)) {
            self.row(area, y).copy_from_slice(row);
        }
    }
}

/// Block size or blur radius for a line size.
fn strength(size: f32) -> i32 {
    (size * 2.0).round().clamp(8.0, 200.0) as i32
}

/// Averages one row or column. Pixels past the ends repeat the last one.
fn box_blur(
    pixels: &mut [u8],
    start: usize,
    step: usize,
    count: usize,
    radius: usize,
    line: &mut Vec<[u8; 4]>,
) {
    let at = |index: usize| (start + index * step) * 4;
    line.clear();
    line.extend((0..count).map(|index| {
        let at = at(index);
        [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
    }));
    let pick = |index: isize| line[index.clamp(0, count as isize - 1) as usize];
    let radius = radius as isize;
    let total = (radius * 2 + 1) as u32;
    let mut sum = [0u32; 4];
    for index in -radius..=radius {
        for (sum, channel) in sum.iter_mut().zip(pick(index)) {
            *sum += u32::from(channel);
        }
    }
    for index in 0..count {
        let at = at(index);
        for channel in 0..4 {
            pixels[at + channel] = ((sum[channel] + total / 2) / total) as u8;
        }
        let (leaves, enters) = (
            pick(index as isize - radius),
            pick(index as isize + radius + 1),
        );
        for channel in 0..4 {
            sum[channel] = sum[channel] + u32::from(enters[channel]) - u32::from(leaves[channel]);
        }
    }
}

/// Multiplies the colors by alpha. Averages need this, or the invisible color of a clear pixel
/// would count as much as any other.
pub(super) fn with_alpha([r, g, b, a]: [u8; 4]) -> [u8; 4] {
    [mul(r, a), mul(g, a), mul(b, a), a]
}

pub(super) fn without_alpha(pixel: [u8; 4]) -> [u8; 4] {
    let alpha = u32::from(pixel[3]);
    if alpha == 0 {
        return [0; 4];
    }
    let full = |i: usize| ((u32::from(pixel[i]) * 255 + alpha / 2) / alpha).min(255) as u8;
    [full(0), full(1), full(2), pixel[3]]
}

fn mul(a: u8, b: u8) -> u8 {
    ((u32::from(a) * u32::from(b) + 127) / 255) as u8
}

/// `ink` has alpha multiplied in, `below` and the result do not.
pub(super) fn over(ink: [u8; 4], below: [u8; 4]) -> [u8; 4] {
    match (ink[3], below[3]) {
        (0, _) => below,
        (alpha, 255) => {
            let mix = |i: usize| ink[i].saturating_add(mul(below[i], 255 - alpha));
            [mix(0), mix(1), mix(2), 255]
        }
        (alpha, below_alpha) => {
            let left = mul(below_alpha, 255 - alpha);
            let total = u32::from(alpha) + u32::from(left);
            let mix = |i: usize| {
                let sum = u32::from(ink[i]) * 255 + u32::from(below[i]) * u32::from(left);
                ((sum + total / 2) / total).min(255) as u8
            };
            [mix(0), mix(1), mix(2), total.min(255) as u8]
        }
    }
}

/// Draws every character as a solid block. For tests and fuzzing.
pub struct BlockText;

impl TextEngine for BlockText {
    fn measure(&self, text: &str, size: f32, _: &Font) -> (f32, f32) {
        let columns = text.lines().map(|line| line.chars().count()).max();
        let lines = text.split('\n').count();
        (
            columns.unwrap_or(0) as f32 * size * 0.5,
            lines as f32 * size,
        )
    }

    fn draw(
        &self,
        _: &str,
        _: f32,
        _: &Font,
        [r, g, b]: Color,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        [r, g, b, 255].repeat(width as usize * height as usize)
    }
}
