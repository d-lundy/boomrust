//! Draws the app's icon into a folder, for scripts/icon.sh, or into one `.ico` file for Windows. With
//! "linux" after the folder, the icons are those for Linux.

use boomrust::core::{
    files::{Format, encode},
    mark,
    picture::Picture,
};
use tiny_skia::{
    Color, FillRule, GradientStop, LinearGradient, Paint, PathBuilder, Pixmap, Point, SpreadMode,
    Transform,
};

fn main() {
    let folder = std::env::args().nth(1).expect("the folder for the icons");
    if folder.ends_with(".ico") {
        return std::fs::write(folder, windows_icon()).unwrap();
    }
    if std::env::args().nth(2).as_deref() == Some("linux") {
        for size in [48, 128, 256] {
            let png = encode(&draw(size, 0.03), Format::Png, 0).unwrap();
            std::fs::write(format!("{folder}/boomrust-{size}.png"), png).unwrap();
        }
        return;
    }
    for (name, size) in [
        ("16x16", 16),
        ("16x16@2x", 32),
        ("32x32", 32),
        ("32x32@2x", 64),
        ("128x128", 128),
        ("128x128@2x", 256),
        ("256x256", 256),
        ("256x256@2x", 512),
        ("512x512", 512),
        ("512x512@2x", 1024),
    ] {
        let png = encode(&draw(size, 0.098), Format::Png, 0).unwrap();
        std::fs::write(format!("{folder}/icon_{name}.png"), png).unwrap();
    }
}

/// All sizes that Windows uses, as PNGs in one file.
fn windows_icon() -> Vec<u8> {
    let sizes = [16u32, 20, 24, 32, 40, 48, 64, 256];
    let pictures = sizes.map(|size| encode(&draw(size, 0.03), Format::Png, 0).unwrap());
    let mut file = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut start = 6 + 16 * sizes.len();
    for (size, picture) in sizes.iter().zip(&pictures) {
        // 0 stands for 256.
        let side = *size as u8;
        file.extend([side, side, 0, 0, 1, 0, 32, 0]);
        file.extend((picture.len() as u32).to_le_bytes());
        file.extend((start as u32).to_le_bytes());
        start += picture.len();
    }
    file.extend(pictures.concat());
    file
}

/// A white mark on a blue square with round corners, with a part of the size as margin.
fn draw(size: u32, margin: f32) -> Picture {
    let all = size as f32;
    let (low, high, round) = (all * margin, all * (1.0 - margin), all * 0.18);
    // How far a control point of a cubic curve is along a quarter circle.
    let bend = round * 0.448;
    let mut path = PathBuilder::new();
    path.move_to(low + round, low);
    path.line_to(high - round, low);
    path.cubic_to(high - bend, low, high, low + bend, high, low + round);
    path.line_to(high, high - round);
    path.cubic_to(high, high - bend, high - bend, high, high - round, high);
    path.line_to(low + round, high);
    path.cubic_to(low + bend, high, low, high - bend, low, high - round);
    path.line_to(low, low + round);
    path.cubic_to(low, low + bend, low + bend, low, low + round, low);
    path.close();

    let [from, to] = boomdesign::BRAND.map(|color| {
        let [_, r, g, b] = color.to_be_bytes();
        Color::from_rgba8(r, g, b, 255)
    });
    let colors = LinearGradient::new(
        Point::from_xy(0.0, low),
        Point::from_xy(0.0, high),
        vec![GradientStop::new(0.0, from), GradientStop::new(1.0, to)],
        SpreadMode::Pad,
        Transform::identity(),
    );
    let paint = Paint {
        shader: colors.unwrap(),
        ..Paint::default()
    };
    let mut icon = Pixmap::new(size, size).unwrap();
    let path = path.finish().unwrap();
    icon.fill_path(
        &path,
        &paint,
        FillRule::Winding,
        Transform::identity(),
        None,
    );

    let mut rgba: Vec<u8> = icon
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    let inner = (all * 0.82 * (1.0 - 2.0 * margin)).round() as u32;
    let start = (size - inner) / 2;
    for (n, cover) in mark::draw(inner).into_iter().enumerate() {
        let (x, y) = (start + n as u32 % inner, start + n as u32 / inner);
        let at = ((y * size + x) * 4) as usize;
        for (value, ink) in rgba[at..at + 3].iter_mut().zip([255u32; 3]) {
            let mixed = u32::from(*value) * u32::from(255 - cover) + ink * u32::from(cover);
            *value = (mixed / 255) as u8;
        }
    }
    Picture::new(size, size, rgba).unwrap()
}
