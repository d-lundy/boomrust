//! Does random things in the editor: draw, change, turn, crop, type, zoom, undo, export.
#![no_main]

use std::sync::Arc;

use arbitrary::Arbitrary;
use boomrust_fuzz::core::{
    document::{Cover, Document, Font, Order, Shape},
    frame::{BACKGROUNDS, Background, Frame, Padding},
    geometry::{Area, Point, Turn, point},
    picture::Picture,
    render::{BlockText, Renderer, TextEngine},
    style::{Dash, Heads, Part, Style},
    text_edit::{Move, TextEdit},
    tiles::Tiles,
    view::View,
};
use libfuzzer_sys::fuzz_target;

#[derive(Arbitrary, Debug)]
enum Action {
    Line(bool, Vec<(i16, i16)>, u8),
    Arrow((i16, i16), (i16, i16), u8, bool),
    Rectangle((i16, i16), (i16, i16), u8),
    Text((i16, i16), String, u8),
    Hide((i16, i16), (i16, i16), u8, u8, bool),
    Ellipse((i16, i16), (i16, i16), u8),
    Marker((i16, i16), u8),
    Spotlight((i16, i16), (i16, i16)),
    Image((i16, i16), (i16, i16), u8, u8),
    Frame(Option<(u8, [u8; 3], u16, u8, bool, bool)>),
    Move(u8, i16, i16),
    Resize(u8, u8, (i16, i16)),
    Style(u8, u8, u16),
    ResizeAndCancel(u8, u8, (i16, i16)),
    Delete(u8),
    Duplicate(u8),
    Order(u8, bool),
    Crop((i16, i16), (i16, i16)),
    Turn(u8),
    Reset,
    Undo,
    Redo,
    Zoom(u16, (i16, i16)),
    Pan(i16, i16),
    Canvas(u16, u16),
    Saved,
}

#[derive(Arbitrary, Debug)]
enum Typing {
    Insert(String),
    Marked(String, u8, u8),
    Finish,
    Backspace,
    Delete,
    Go(u8, bool),
    Select(u16, u16),
}

/// Quarter pixels, so that positions between pixels happen too.
fn at((x, y): (i16, i16)) -> Point {
    point(f32::from(x) / 4.0, f32::from(y) / 4.0)
}

fn near((x, y): (i16, i16)) -> Point {
    at((x % 800, y % 800))
}

fn size(size: u8) -> f32 {
    f32::from(size).max(1.0)
}

fn act(document: &mut Document, view: &mut View, action: Action) {
    const RED: [u8; 3] = [255, 0, 0];
    let items = &document.state().items;
    let id = |n: u8| (!items.is_empty()).then(|| items[usize::from(n) % items.len()].id);
    match action {
        Action::Line(pen, points, width) => {
            let points: Vec<_> = points.into_iter().take(40).map(at).collect();
            if !points.is_empty() {
                let points = Arc::new(points);
                let shape = if pen {
                    Shape::Pen { points }
                } else {
                    Shape::Highlighter { points }
                };
                document.add(shape, RED, size(width));
            }
        }
        Action::Arrow(from, to, width, plain) => {
            let style = Style {
                heads: if plain { Heads::None } else { Heads::End },
                ..Style::default()
            };
            document.add_styled(
                Shape::Arrow {
                    from: at(from),
                    to: at(to),
                    bend: None,
                },
                RED,
                size(width),
                style,
            );
        }
        Action::Rectangle(from, to, width) => {
            document.add(
                Shape::Rectangle {
                    from: at(from),
                    to: at(to),
                },
                RED,
                size(width),
            );
        }
        Action::Text(place, text, letters) => {
            let text: String = text.chars().take(30).collect();
            let size = BlockText.measure(&text, f32::from(letters) + 6.0, &Font::default());
            let shape = Shape::Text {
                at: at(place),
                text: text.into(),
                size,
                turned: Default::default(),
                font: Font::default(),
            };
            document.add(shape, RED, f32::from(letters) + 6.0);
        }
        Action::Hide(a, b, cover, strength, outside) => {
            let cover = [Cover::Solid, Cover::Blur, Cover::Pixelate][usize::from(cover) % 3];
            document.add(
                Shape::Hide {
                    area: Area::around(at(a), at(b)),
                    cover,
                    outside,
                },
                RED,
                size(strength),
            );
        }
        Action::Ellipse(from, to, width) => {
            let (from, to) = (at(from), at(to));
            document.add(Shape::Ellipse { from, to }, RED, size(width));
        }
        Action::Marker(place, width) => {
            let number = document.next_number();
            let place = at(place);
            document.add(Shape::Marker { at: place, number }, RED, size(width));
        }
        Action::Spotlight(a, b) => {
            let area = Area::around(at(a), at(b));
            document.add(Shape::Spotlight { area }, RED, 1.0);
        }
        Action::Image(from, to, width, height) => {
            let (width, height) = (u32::from(width % 40) + 1, u32::from(height % 40) + 1);
            let rgba = (0..width * height)
                .flat_map(|n| (n * 77).to_le_bytes())
                .collect();
            let shape = Shape::Image {
                // Close to the picture, which grows with it.
                from: near(from),
                to: near(to),
                picture: Arc::new(Picture::new(width, height, rgba).unwrap()),
                turned: Default::default(),
            };
            document.add(shape, RED, 1.0);
        }
        Action::Frame(frame) => {
            document.set_frame(frame.map(|(kind, from, angle, padding, rounded, shadow)| Frame {
                background: match kind % 4 {
                    0 => Background::Clear,
                    1 => Background::Plain(from),
                    2 => BACKGROUNDS[usize::from(kind) % 8].1,
                    _ => Background::Gradient { from, to: RED, angle },
                },
                padding: Padding::ALL[usize::from(padding) % 3],
                is_rounded: rounded,
                has_shadow: shadow,
            }));
        }
        Action::Move(n, x, y) => {
            if let Some(id) = id(n) {
                document.update(id, |item| item.move_by(f32::from(x % 200), f32::from(y % 200)));
            }
        }
        Action::Resize(n, handle, to) => {
            if let Some(id) = id(n) {
                document.update(id, |item| {
                    let handles = item.handles();
                    item.resize(handles[usize::from(handle) % handles.len()].0, near(to));
                });
            }
        }
        Action::Style(n, which, value) => {
            let on = value % 2 == 0;
            let part = match which % 6 {
                0 => Part::Opacity(value as u8),
                1 => Part::Dash(Dash::ALL[usize::from(value) % 3]),
                2 => Part::Filled(on),
                3 => Part::Corners(value),
                4 => Part::Both(on),
                _ => Part::Open(on),
            };
            if let Some(id) = id(n) {
                document.update(id, |item| item.style.set(part));
            }
        }
        Action::ResizeAndCancel(n, handle, to) => {
            let Some(id) = id(n) else { return };
            let before = document.state().clone();
            document.begin();
            document.update(id, |item| {
                let handles = item.handles();
                item.resize(handles[usize::from(handle) % handles.len()].0, near(to));
            });
            document.cancel();
            assert_eq!(*document.state(), before);
        }
        Action::Delete(n) => {
            if let Some(id) = id(n) {
                document.delete(id);
            }
        }
        Action::Duplicate(n) => {
            if let Some(id) = id(n) {
                document.duplicate(id);
            }
        }
        Action::Order(n, up) => {
            if let Some(id) = id(n) {
                document.reorder(id, if up { Order::Forward } else { Order::Backward });
            }
        }
        // Close to the picture, which grows with it.
        Action::Crop(a, b) => document.crop(Area::around(near(a), near(b))),
        Action::Turn(turn) => document.turn(
            [
                Turn::Right,
                Turn::Left,
                Turn::FlipHorizontal,
                Turn::FlipVertical,
            ][usize::from(turn) % 4],
        ),
        Action::Reset => {
            document.reset();
            assert!(!document.is_cropped_or_turned());
        }
        Action::Undo => document.undo(),
        Action::Redo => document.redo(),
        Action::Zoom(zoom, place) => view.zoom_to(f32::from(zoom) / 256.0, at(place)),
        Action::Pan(x, y) => view.pan_by(f32::from(x), f32::from(y)),
        Action::Canvas(width, height) => {
            view.set_canvas(f32::from(width % 400), f32::from(height % 400));
        }
        Action::Saved => {
            let state = document.state().clone();
            document.mark_saved(state);
            assert!(!document.has_unsaved_changes());
        }
    }
    view.set_picture(document.state().crop);
}

fn type_text(edit: &mut TextEdit, typing: Typing) {
    match typing {
        Typing::Insert(text) => edit.replace(None, &text),
        Typing::Marked(text, from, to) => {
            let mut ends = [usize::from(from), usize::from(to)];
            ends.sort_unstable();
            edit.replace_marked(None, &text, Some(ends[0]..ends[1]));
        }
        Typing::Finish => edit.finish_marked(),
        Typing::Backspace => edit.backspace(),
        Typing::Delete => edit.delete(),
        Typing::Go(to, extend) => {
            let moves = [
                Move::Left,
                Move::Right,
                Move::Up,
                Move::Down,
                Move::LineStart,
                Move::LineEnd,
                Move::Start,
                Move::End,
            ];
            edit.go(moves[usize::from(to) % moves.len()], extend);
        }
        Typing::Select(from, to) => edit.select(usize::from(from)..usize::from(to)),
    }
    let text = edit.text();
    let selection = edit.selection();
    assert!(selection.start <= selection.end);
    assert!(text.is_char_boundary(selection.start) && text.is_char_boundary(selection.end));
    if let Some(marked) = edit.marked() {
        assert!(text.get(marked).is_some());
    }
    assert_eq!(edit.from_utf16(edit.to_utf16(edit.cursor())), edit.cursor());
}

fuzz_target!(|input: (Vec<Action>, Vec<Typing>)| {
    let (actions, typing) = input;
    let mut edit = TextEdit::new("");
    for typing in typing.into_iter().take(40) {
        type_text(&mut edit, typing);
    }

    let original: Vec<u8> = (0..60u32 * 40)
        .flat_map(|n| {
            let n = n.wrapping_mul(2_654_435_761).to_le_bytes();
            [n[3], n[2], n[1], 255]
        })
        .collect();
    let original = Picture::new(60, 40, original).unwrap();
    let mut document = Document::new(original.clone());
    let mut view = View::new(document.state().crop);
    let mut shown = Tiles::default();
    let show = |tiles: &mut Tiles<_>, document: &Document, visible, scale| {
        let mut squares = tiles.show(document, visible, scale, &BlockText, |w, h, pixels| {
            Arc::new((w, h, pixels))
        });
        squares.sort_by_key(|(area, _)| (area.top, area.left));
        squares
    };
    for action in actions.into_iter().take(25) {
        act(&mut document, &mut view, action);
        assert!(
            !document.state().crop.is_empty(),
            "there is always something to show"
        );
        let scale = view.scale();
        assert!(scale.is_finite() && scale > 0.0);
        let everything = document.state().crop;
        // What the window keeps is the same as drawing it again.
        assert_eq!(
            show(&mut shown, &document, everything, scale.clamp(0.1, 2.0)),
            show(
                &mut Tiles::default(),
                &document,
                everything,
                scale.clamp(0.1, 2.0)
            ),
        );
        shown.take_old();
    }

    let end = document.state().clone();
    let file = Renderer::default().export(&document, &BlockText);
    let shown = end.frame.map_or(end.crop, |frame| frame.around(end.crop));
    assert_eq!(file.size(), shown.size());
    let mut steps = 0;
    while document.can_undo() {
        document.undo();
        steps += 1;
    }
    assert_eq!(Renderer::default().export(&document, &BlockText), original);
    for _ in 0..steps {
        document.redo();
    }
    assert_eq!(*document.state(), end);
    assert_eq!(Renderer::default().export(&document, &BlockText), file);
});
