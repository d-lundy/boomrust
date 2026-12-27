//! Property tests that cover the document, undo and rendering together.

use proptest::prelude::*;

use super::style::{Dash, OPACITIES, Part};
use super::{
    document::{Cover, Document, Font, Handle, Order, Shape},
    frame::{BACKGROUNDS, Background, Frame, Padding},
    geometry::{Area, Point, Turn, point},
    picture::Picture,
    render::{BlockText, Renderer, TextEngine},
    tiles::Tiles,
};

#[derive(Clone, Debug)]
enum Action {
    Style(usize, Part),
    Pen(Vec<Point>),
    Highlighter(Vec<Point>),
    Arrow(Point, Point),
    Rectangle(Point, Point),
    Text(Point, String),
    Hide(Point, Point, u8, bool),
    Ellipse(Point, Point),
    Marker(Point),
    Spotlight(Point, Point),
    Image(Point, Point),
    Frame(Option<u8>),
    Move(usize, f32, f32),
    Resize(usize, usize, Point),
    Delete(usize),
    Duplicate(usize),
    Order(usize, bool),
    Crop(Point, Point),
    Turn(u8),
    Reset,
    Undo,
    Redo,
}

fn points() -> impl Strategy<Value = Point> {
    (-20.0f32..80.0, -20.0f32..80.0).prop_map(|(x, y)| point(x, y))
}

fn actions() -> impl Strategy<Value = Vec<Action>> {
    let line = || prop::collection::vec(points(), 1..6);
    let pair = || (points(), points());
    prop::collection::vec(
        prop_oneof![
            line().prop_map(Action::Pen),
            line().prop_map(Action::Highlighter),
            pair().prop_map(|(a, b)| Action::Arrow(a, b)),
            pair().prop_map(|(a, b)| Action::Rectangle(a, b)),
            (points(), "[a-c]{0,3}").prop_map(|(at, text)| Action::Text(at, text)),
            (points(), points(), 0u8..3, any::<bool>())
                .prop_map(|(a, b, c, outside)| Action::Hide(a, b, c, outside)),
            pair().prop_map(|(a, b)| Action::Ellipse(a, b)),
            points().prop_map(Action::Marker),
            pair().prop_map(|(a, b)| Action::Spotlight(a, b)),
            pair().prop_map(|(a, b)| Action::Image(a, b)),
            prop::option::of(any::<u8>()).prop_map(Action::Frame),
            (0usize..9, -30.0f32..30.0, -30.0f32..30.0).prop_map(|(i, x, y)| Action::Move(i, x, y)),
            (0usize..9, 0usize..4, points()).prop_map(|(i, h, to)| Action::Resize(i, h, to)),
            (0usize..9).prop_map(Action::Delete),
            (0usize..9).prop_map(Action::Duplicate),
            (0usize..9, any::<bool>()).prop_map(|(i, up)| Action::Order(i, up)),
            pair().prop_map(|(a, b)| Action::Crop(a, b)),
            (0usize..9, parts()).prop_map(|(i, part)| Action::Style(i, part)),
            (0u8..4).prop_map(Action::Turn),
            Just(Action::Reset),
            Just(Action::Undo),
            Just(Action::Redo),
        ],
        0..25,
    )
}

fn parts() -> impl Strategy<Value = Part> {
    prop_oneof![
        OPACITIES.prop_map(Part::Opacity),
        prop::sample::select(Dash::ALL.to_vec()).prop_map(Part::Dash),
        any::<bool>().prop_map(Part::Filled),
        (0u16..30).prop_map(Part::Corners),
        any::<bool>().prop_map(Part::Both),
        any::<bool>().prop_map(Part::Open),
    ]
}

fn act(document: &mut Document, action: &Action) {
    const RED: [u8; 3] = [255, 0, 0];
    let id = |index: &usize| {
        let items = &document.state().items;
        (!items.is_empty()).then(|| items[index % items.len()].id)
    };
    match action {
        Action::Pen(points) => {
            let points = std::sync::Arc::new(points.clone());
            document.add(Shape::Pen { points }, RED, 3.0);
        }
        Action::Highlighter(points) => {
            let points = std::sync::Arc::new(points.clone());
            document.add(Shape::Highlighter { points }, RED, 9.0);
        }
        Action::Arrow(from, to) => {
            document.add(
                Shape::Arrow {
                    from: *from,
                    to: *to,
                    bend: None,
                },
                RED,
                2.0,
            );
        }
        Action::Rectangle(from, to) => {
            document.add(
                Shape::Rectangle {
                    from: *from,
                    to: *to,
                },
                RED,
                2.0,
            );
        }
        Action::Text(at, text) => {
            let shape = Shape::Text {
                at: *at,
                text: text.as_str().into(),
                size: BlockText.measure(text, 10.0, &Font::default()),
                turned: Default::default(),
                font: Font::default(),
            };
            document.add(shape, RED, 10.0);
        }
        Action::Hide(a, b, cover, outside) => {
            let cover = [Cover::Solid, Cover::Blur, Cover::Pixelate][usize::from(*cover)];
            document.add(
                Shape::Hide {
                    area: Area::around(*a, *b),
                    cover,
                    outside: *outside,
                },
                RED,
                4.0,
            );
        }
        Action::Ellipse(from, to) => {
            let (from, to) = (*from, *to);
            document.add(Shape::Ellipse { from, to }, RED, 2.0);
        }
        Action::Marker(at) => {
            let number = document.next_number();
            document.add(Shape::Marker { at: *at, number }, RED, 14.0);
        }
        Action::Spotlight(a, b) => {
            let area = Area::around(*a, *b);
            document.add(Shape::Spotlight { area }, RED, 2.0);
        }
        Action::Image(from, to) => {
            let shape = Shape::Image {
                from: *from,
                to: *to,
                picture: std::sync::Arc::new(noise(9, 5)),
                turned: Default::default(),
            };
            document.add(shape, RED, 1.0);
        }
        Action::Frame(frame) => {
            document.set_frame(frame.map(|n| Frame {
                background: [
                    BACKGROUNDS[usize::from(n) % 8].1,
                    Background::Clear,
                    Background::Gradient {
                        from: RED,
                        to: [0; 3],
                        angle: n.into(),
                    },
                ][usize::from(n) % 3],
                padding: Padding::ALL[usize::from(n) % 3],
                is_rounded: n % 2 == 0,
                has_shadow: n % 5 == 0,
            }));
        }
        Action::Move(index, x, y) => {
            if let Some(id) = id(index) {
                document.update(id, |item| item.move_by(*x, *y));
            }
        }
        Action::Resize(index, handle, to) => {
            if let Some(id) = id(index) {
                document.update(id, |item| {
                    let handles = item.handles();
                    item.resize(handles[handle % handles.len()].0, *to);
                });
            }
        }
        Action::Delete(index) => {
            if let Some(id) = id(index) {
                document.delete(id);
            }
        }
        Action::Duplicate(index) => {
            if let Some(id) = id(index) {
                document.duplicate(id);
            }
        }
        Action::Order(index, up) => {
            let order = if *up { Order::Forward } else { Order::Backward };
            if let Some(id) = id(index) {
                document.reorder(id, order);
            }
        }
        Action::Style(index, part) => {
            if let Some(id) = id(index) {
                document.update(id, |item| item.style.set(*part));
            }
        }
        Action::Crop(a, b) => document.crop(Area::around(*a, *b)),
        Action::Turn(turn) => document.turn(
            [
                Turn::Right,
                Turn::Left,
                Turn::FlipHorizontal,
                Turn::FlipVertical,
            ][usize::from(*turn)],
        ),
        Action::Reset => {
            document.reset();
            assert!(!document.is_cropped_or_turned());
        }
        Action::Undo => document.undo(),
        Action::Redo => document.redo(),
    }
}

fn noise(width: u32, height: u32) -> Picture {
    let rgba = (0..width * height)
        .flat_map(|n| {
            let n = n.wrapping_mul(2_654_435_761);
            [(n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8, 255]
        })
        .collect();
    Picture::new(width, height, rgba).unwrap()
}

fn export(document: &Document) -> Picture {
    Renderer::default().export(document, &BlockText)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn undoing_everything_brings_back_the_original(actions in actions()) {
        let original = noise(60, 40);
        let mut document = Document::new(original.clone());
        for action in &actions {
            act(&mut document, action);
        }
        let end = document.state().clone();
        let picture = export(&document);
        let mut steps = 0;
        while document.can_undo() {
            document.undo();
            steps += 1;
        }
        prop_assert_eq!(&export(&document), &original);
        prop_assert!(!document.has_unsaved_changes());
        for _ in 0..steps {
            document.redo();
        }
        prop_assert_eq!(document.state(), &end);
        prop_assert_eq!(&export(&document), &picture);
    }

    /// The window draws in tiles and keeps drawings between frames. The file does not.
    #[test]
    fn the_window_and_the_file_show_the_same_pixels(actions in actions(), tile in 7i32..40) {
        let mut document = Document::new(noise(60, 40));
        let mut window = Renderer::default();
        for action in &actions {
            act(&mut document, action);
            let _ = window.draw(&document, document.state().crop, &BlockText);
        }
        // A frame is a layer of its own.
        document.set_frame(None);
        let file = export(&document);
        let crop = document.state().crop;
        for top in (crop.top..crop.bottom).step_by(tile as usize) {
            for left in (crop.left..crop.right).step_by(tile as usize) {
                let area = Area::new(left, top, left + tile, top + tile).intersect(crop);
                let shown = window.draw(&document, area, &BlockText);
                let in_file = Area::new(
                    area.left - crop.left,
                    area.top - crop.top,
                    area.right - crop.left,
                    area.bottom - crop.top,
                );
                prop_assert_eq!(shown, file.part(in_file));
            }
        }
    }

    /// Redrawing only what changed must give the same picture as drawing everything again.
    #[test]
    fn kept_tiles_are_never_out_of_date(actions in actions(), scale in 0.1f32..9.0) {
        type Tile = std::sync::Arc<(u32, u32, Vec<u8>)>;
        let show = |tiles: &mut Tiles<Tile>, document: &Document, scale| {
            let everything = Area::new(-900, -900, 900, 900);
            let mut shown = tiles.show(document, everything, scale, &BlockText, |w, h, rgba| {
                std::sync::Arc::new((w, h, rgba))
            });
            shown.sort_by_key(|(area, _)| (area.top, area.left));
            shown
        };
        let mut document = Document::new(noise(60, 40));
        let mut kept = Tiles::default();
        for action in &actions {
            act(&mut document, action);
            prop_assert_eq!(
                show(&mut kept, &document, scale),
                show(&mut Tiles::default(), &document, scale)
            );
        }
        document.set_frame(None);
        let file = export(&document);
        let shown = show(&mut kept, &document, 1.0);
        let crop = document.state().crop;
        for (area, tile) in &shown {
            let in_file = Area::new(
                area.left - crop.left,
                area.top - crop.top,
                area.right - crop.left,
                area.bottom - crop.top,
            );
            prop_assert_eq!(&tile.2, &file.part(in_file));
        }
    }

    /// Two pictures that differ only under a solid box must export to the same file.
    #[test]
    fn nothing_under_a_solid_box_reaches_the_file(
        actions in actions(),
        a in points(),
        b in points(),
        secret in any::<u8>(),
        outside in any::<bool>(),
    ) {
        let area = Area::around(a, b);
        let plain = noise(60, 40);
        let mut changed = plain.rgba().to_vec();
        for y in 0..40 {
            for x in 0..60 {
                if area.contains(point(x as f32, y as f32)) != outside {
                    changed[(y * 60 + x) * 4 + 1] ^= secret;
                }
            }
        }
        let changed = Picture::new(60, 40, changed).unwrap();
        let files = [plain, changed].map(|picture| {
            let mut document = Document::new(picture);
            document.add(Shape::Hide { area, cover: Cover::Solid, outside }, [0; 3], 4.0);
            for action in &actions {
                // Keep the box where it is, and what is above it does not matter.
                if !matches!(
                    action,
                    Action::Move(..) | Action::Resize(..) | Action::Delete(_)
                        | Action::Order(..) | Action::Undo | Action::Redo
                ) {
                    act(&mut document, action);
                }
            }
            export(&document)
        });
        prop_assert_eq!(&files[0], &files[1]);
    }

    /// Blur and pixelation must not let a pixel through unchanged, and must not mix in
    /// anything from outside the area.
    #[test]
    fn covers_use_only_their_own_area(secret in 1u8..255, blur in any::<bool>()) {
        let cover = if blur { Cover::Blur } else { Cover::Pixelate };
        let inside = Area::new(10, 10, 40, 30);
        let plain = noise(60, 40);
        let mut changed = plain.rgba().to_vec();
        for (index, pixel) in changed.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            if !inside.contains(point((index % 60) as f32, (index / 60) as f32)) {
                pixel[0] ^= secret;
            }
        }
        let files = [plain, Picture::new(60, 40, changed).unwrap()].map(|picture| {
            let mut document = Document::new(picture);
            document.add(Shape::Hide { area: inside, cover, outside: false }, [0; 3], 8.0);
            export(&document).part(inside)
        });
        prop_assert_eq!(&files[0], &files[1]);
    }

    /// A block of a single pixel would show that pixel as it is.
    #[test]
    fn pixels_never_survive_a_cover(width in 2i32..60, height in 2i32..40, size in 1.0f32..20.0) {
        let picture = noise(60, 40);
        let area = Area::new(0, 0, width, height);
        let hide = |picture: Picture| {
            let mut document = Document::new(picture);
            document.add(Shape::Hide { area, cover: Cover::Pixelate, outside: false }, [0; 3], size);
            export(&document)
        };
        // Swapping two neighbors changes nothing only if they are in the same block.
        let mut swapped = picture.rgba().to_vec();
        let at = ((height - 1) * 60 + width - 1) as usize * 4;
        for channel in 0..4 {
            swapped.swap(at + channel, at - 4 + channel);
        }
        let swapped = Picture::new(60, 40, swapped).unwrap();
        prop_assert_eq!(hide(picture), hide(swapped));
    }
}

#[test]
fn colors_of_clear_pixels_never_get_out() {
    // Red next to a clear pixel that is secretly green.
    let picture = Picture::new(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 0]).unwrap();
    let document = Document::new(picture.clone());
    assert_eq!(export(&document).rgba()[4..], [0; 4]);
    for cover in [Cover::Blur, Cover::Pixelate] {
        let mut document = Document::new(picture.clone());
        let area = Area::new(0, 0, 2, 1);
        document.add(
            Shape::Hide {
                area,
                cover,
                outside: false,
            },
            [0; 3],
            8.0,
        );
        let file = export(&document);
        for pixel in file.rgba().as_chunks::<4>().0 {
            assert_eq!(pixel[..3], [255, 0, 0], "{cover:?}");
        }
    }
}

#[test]
fn text_much_longer_than_the_picture_is_drawn() {
    let picture = Picture::new(60, 30, [255; 60 * 30 * 4].to_vec()).unwrap();
    let mut document = Document::new(picture.clone());
    document.add(
        Shape::Text {
            at: point(0.0, 0.0),
            text: "long".repeat(20).into(),
            size: (2000.0, 24.0),
            turned: Default::default(),
            font: Font::default(),
        },
        [0; 3],
        24.0,
    );
    assert_ne!(export(&document), picture);
}

#[test]
fn untouched_pixels_are_exported_exactly() {
    let picture = noise(60, 40);
    let mut document = Document::new(picture.clone());
    assert_eq!(export(&document), picture);
    document.add(
        Shape::Rectangle {
            from: point(20.0, 20.0),
            to: point(30.0, 30.0),
        },
        [255, 0, 0],
        2.0,
    );
    let file = export(&document);
    assert_ne!(file, picture);
    let corner = Area::new(0, 0, 18, 40);
    assert_eq!(file.part(corner), picture.part(corner));
}

#[test]
fn a_drag_is_one_undo_step_and_can_be_cancelled() {
    let mut document = Document::new(noise(60, 40));
    let id = document.add(
        Shape::Arrow {
            from: point(0.0, 0.0),
            to: point(9.0, 9.0),
            bend: None,
        },
        [0; 3],
        2.0,
    );
    let start = document.state().clone();
    document.begin();
    for _ in 0..10 {
        document.update(id, |item| item.move_by(1.0, 0.0));
    }
    document.commit();
    document.undo();
    assert_eq!(document.state(), &start);
    document.begin();
    document.update(id, |item| item.resize(Handle::End, point(50.0, 1.0)));
    document.cancel();
    assert_eq!(document.state(), &start);
}

#[test]
fn a_click_that_changes_nothing_adds_no_undo_step() {
    let mut document = Document::new(noise(60, 40));
    document.begin();
    document.commit();
    document.crop(Area::of_size(60, 40));
    // Nowhere near the picture.
    document.crop(Area::new(500, 500, 600, 600));
    assert!(!document.can_undo() && !document.has_unsaved_changes());
}

#[test]
fn saving_clears_the_unsaved_mark_until_the_next_change() {
    let mut document = Document::new(noise(60, 40));
    document.turn(Turn::Right);
    assert!(document.has_unsaved_changes());
    document.mark_saved(document.state().clone());
    assert!(!document.has_unsaved_changes());
    document.undo();
    assert!(document.has_unsaved_changes());
}

#[test]
fn transparent_pictures_stay_transparent() {
    let mut document = Document::new(Picture::new(20, 20, vec![0; 1600]).unwrap());
    document.add(
        Shape::Pen {
            points: vec![point(5.0, 5.0), point(15.0, 5.0)].into(),
        },
        [10, 200, 30],
        4.0,
    );
    let file = export(&document);
    assert_eq!(&file.rgba()[..4], [0; 4]);
    let middle = (5 * 20 + 10) * 4;
    assert_eq!(&file.rgba()[middle..middle + 4], [10, 200, 30, 255]);
}

#[test]
fn a_blurred_checkerboard_turns_even() {
    let rgba: Vec<u8> = (0..100 * 100)
        .flat_map(|n| {
            let c = if (n / 100 + n % 100) % 2 == 0 { 0 } else { 255 };
            [c, c, c, 255]
        })
        .collect();
    for cover in [Cover::Blur, Cover::Pixelate] {
        let mut document = Document::new(Picture::new(100, 100, rgba.clone()).unwrap());
        document.add(
            Shape::Hide {
                area: Area::new(0, 0, 100, 100),
                cover,
                outside: false,
            },
            [0; 3],
            8.0,
        );
        let file = export(&document);
        assert!(
            file.rgba()
                .iter()
                .step_by(4)
                .all(|c| (100..156).contains(c))
        );
    }
}

#[test]
fn everything_around_an_area_can_be_hidden() {
    let picture = noise(60, 40);
    let keep = Area::new(20, 10, 30, 25);
    for cover in [Cover::Solid, Cover::Blur, Cover::Pixelate] {
        let mut document = Document::new(picture.clone());
        let shape = Shape::Hide {
            area: keep,
            cover,
            outside: true,
        };
        let id = document.add(shape, [1, 2, 3], 6.0);
        let file = export(&document);
        assert_eq!(file.part(keep), picture.part(keep));
        let corner = Area::new(0, 0, 20, 10);
        assert_ne!(file.part(corner), picture.part(corner), "{cover:?}");
        // Other things inside can still be clicked.
        assert_eq!(document.item_at(point(25.0, 17.0), 2.0), None);
        assert_eq!(document.item_at(point(20.0, 17.0), 2.0), Some(id));
    }
}

#[test]
fn the_picture_grows_with_an_image_and_shrinks_again() {
    let mut document = Document::new(noise(60, 40));
    let shape = Shape::Image {
        from: point(10.0, 10.0),
        to: point(30.0, 20.0),
        picture: std::sync::Arc::new(noise(20, 10)),
        turned: Default::default(),
    };
    let id = document.add(shape, [0; 3], 1.0);
    assert_eq!(document.state().crop, Area::of_size(60, 40));
    document.update(id, |item| item.move_by(-15.0, 25.0));
    assert_eq!(document.state().crop, Area::new(-5, 0, 60, 45));
    let file = export(&document);
    assert_eq!(file.size(), (65, 45));
    assert_eq!(file.rgba()[..4], [0; 4], "the new part is clear");
    let below = noise(60, 40);
    let original = Area::new(5, 0, 65, 30);
    assert_eq!(file.part(original), below.part(Area::new(0, 0, 60, 30)));
    document.turn(Turn::Right);
    assert_eq!(export(&document).size(), (45, 65));
    assert!(document.is_cropped_or_turned());
    document.reset();
    assert_eq!(export(&document), file);
    // It is one step to undo, and moving back is enough too.
    document.update(id, |item| item.move_by(15.0, -25.0));
    assert_eq!(document.state().crop, Area::of_size(60, 40));
    // What the user cut off stays off while other things move.
    document.crop(Area::new(0, 0, 50, 40));
    document.update(id, |item| item.move_by(1.0, 0.0));
    assert_eq!(document.state().crop, Area::new(0, 0, 50, 40));
    document.delete(id);
    assert_eq!(document.state().crop, Area::new(0, 0, 50, 40));
}

#[test]
fn a_clear_frame_leaves_the_background_clear() {
    let picture = noise(200, 100);
    let mut document = Document::new(picture);
    document.set_frame(Some(Frame {
        background: Background::Clear,
        ..Frame::default()
    }));
    let file = export(&document);
    assert_eq!(file.rgba()[..4], [0; 4]);
    let pixel = |x: i32, y: i32| file.part(Area::new(x, y, x + 1, y + 1));
    let (width, height) = file.size();
    let shadow = pixel(width as i32 / 2, height as i32 - 12);
    assert_eq!(shadow[..3], [0; 3]);
    assert!((1..200).contains(&shadow[3]), "{shadow:?}");
    assert_eq!(pixel(width as i32 / 2, height as i32 / 2)[3], 255);
}

/// The colors at some points of a white picture with one item on it.
fn drawn(shape: Shape, size: f32, parts: &[Part], points: &[(u32, u32)]) -> Vec<[u8; 3]> {
    let picture = Picture::new(100, 60, vec![255; 100 * 60 * 4]).unwrap();
    let mut document = Document::new(picture);
    let id = document.add(shape, [0, 0, 0], size);
    document.update(id, |item| {
        for part in parts {
            item.style.set(*part);
        }
    });
    let file = Renderer::default().export(&document, &BlockText);
    let pixel = |(x, y): &(u32, u32)| {
        let at = (y * 100 + x) as usize * 4;
        [file.rgba()[at], file.rgba()[at + 1], file.rgba()[at + 2]]
    };
    points.iter().map(pixel).collect()
}

const WHITE: [u8; 3] = [255; 3];
const BLACK: [u8; 3] = [0; 3];

#[test]
fn shapes_can_be_filled_round_and_see_through() {
    let shape = || Shape::Rectangle {
        from: point(20.0, 10.0),
        to: point(80.0, 50.0),
    };
    let points = [(50, 30), (20, 10), (20, 30)];
    assert_eq!(drawn(shape(), 2.0, &[], &points), [WHITE, BLACK, BLACK]);
    let filled = Part::Filled(true);
    assert_eq!(drawn(shape(), 2.0, &[filled], &points), [BLACK; 3]);
    let round = drawn(shape(), 2.0, &[filled, Part::Corners(15)], &points);
    assert_eq!(round, [BLACK, WHITE, BLACK]);
    // The line and the inside overlap, but neither shows through the other.
    let half = drawn(shape(), 2.0, &[filled, Part::Opacity(50)], &points);
    assert_eq!(half, [[127; 3]; 3]);
}

#[test]
fn lines_have_gaps_tips_and_bends() {
    let line = |bend| Shape::Arrow {
        from: point(10.0, 30.0),
        to: point(90.0, 30.0),
        bend,
    };
    let along: Vec<_> = (15..60).map(|x| (x, 30)).collect();
    let gaps = |dash| {
        let row = drawn(line(None), 4.0, &[Part::Dash(dash)], &along);
        row.iter().filter(|pixel| **pixel == WHITE).count()
    };
    assert_eq!(gaps(Dash::Solid), 0);
    assert!(gaps(Dash::Dashed) > 5 && gaps(Dash::Dotted) > gaps(Dash::Dashed));

    // Beside the shaft, near both ends.
    let tips = [(78, 34), (22, 34)];
    assert_eq!(drawn(line(None), 4.0, &[], &tips), [BLACK, WHITE]);
    let both = Part::Both(true);
    assert_eq!(drawn(line(None), 4.0, &[both], &tips), [BLACK, BLACK]);
    // Between the two lines of an open tip.
    let inside = [(76, 34)];
    assert_eq!(
        drawn(line(None), 2.0, &[Part::Open(true)], &inside),
        [WHITE]
    );

    let middle = [(50, 30), (50, 12)];
    assert_eq!(drawn(line(None), 4.0, &[], &middle), [BLACK, WHITE]);
    let bent = line(Some(point(50.0, 12.0)));
    assert_eq!(drawn(bent, 4.0, &[], &middle), [WHITE, BLACK]);
}

#[test]
fn a_crop_can_add_space_and_bring_back_what_was_cut() {
    let picture = noise(60, 40);
    let mut document = Document::new(picture.clone());
    document.crop(Area::new(10, 10, 50, 30));
    document.crop(Area::new(-10, -10, 60, 40));
    let file = Renderer::default().export(&document, &BlockText);
    assert_eq!(file.size(), (70, 50));
    assert_eq!(file.rgba()[..4], [0; 4]);
    let first = (10 * 70 + 10) * 4;
    assert_eq!(file.rgba()[first..first + 4], picture.rgba()[..4]);
    // Not without end.
    document.crop(Area::new(-9000, -9000, 9000, 9000));
    assert_eq!(document.state().crop.size(), (210, 190));
    document.reset();
    assert_eq!(document.state().crop, Area::of_size(60, 40));
}
