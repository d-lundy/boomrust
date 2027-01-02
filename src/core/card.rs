//! The small card that stays for a moment after something on the screen was copied: what it was, and what
//! can be done next.

use super::{
    color,
    document::Color,
    geometry::Area,
    message::{escape, unescape},
    reading::Found,
    recording,
    selection::PointRect,
};

/// Between the card and what was copied.
const GAP: i32 = 12;
/// The frame around a recording is in between, and nothing may reach into the video.
const GAP_FOR_VIDEO: i32 = 16;
/// Between the panel and the bar that it belongs to.
const GAP_FOR_PANEL: i32 = 6;
/// Between the card and the edge of the display, if there is no room next to it.
const EDGE: i32 = 24;
/// A longer text is not passed on. Only the beginning could be shown anyway.
const LONGEST: usize = 12 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub what: What,
    pub near: Near,
}

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Width and height, as they were copied.
    Size(String, String),
    Text(Found),
    /// How it was copied, and the color itself.
    Color(String, Color),
    /// What a recording should have, before it starts. Linux adds what its frame needs.
    Ask(String),
    /// A recording runs.
    Runs,
    /// The panel at the icon of boomrust: for how many copies it has room, and whether there is an update.
    Panel(usize, bool),
}

/// Where the thing is that was copied. Both are in the same units and count from the same corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Near {
    /// The number of the display. 0 where a window can't be told by a number.
    pub display: u64,
    pub screen: PointRect,
    pub area: PointRect,
}

impl Near {
    /// Where a card of this size goes, from the corner of the display. `free` is the size of that display,
    /// in the units of the card.
    pub fn place(&self, free: (f64, f64), size: (i32, i32)) -> (i32, i32) {
        self.beside(free, size, GAP).unwrap_or_else(|| {
            let left = (free.0 as i32 - size.0) / 2;
            let top = free.1 as i32 - size.1 - EDGE;
            (left.max(0), top.max(0))
        })
    }

    /// `None` if there is no room next to the area.
    fn beside(&self, free: (f64, f64), size: (i32, i32), gap: i32) -> Option<(i32, i32)> {
        let (screen, area) = (self.screen, self.area);
        let across = free.0 / screen.width.max(1.0);
        let down = free.1 / screen.height.max(1.0);
        // `as` limits values that do not fit.
        let area = Area::new(
            ((area.x - screen.x) * across).floor() as i32,
            ((area.y - screen.y) * down).floor() as i32,
            ((area.x - screen.x + area.width) * across).ceil() as i32,
            ((area.y - screen.y + area.height) * down).ceil() as i32,
        );
        let display = Area::new(0, 0, free.0 as i32, free.1 as i32);
        let place = recording::beside(area, display, size, gap)?;
        Some((place.left, place.top))
    }

    pub fn to_words(self) -> String {
        let rect = |at: PointRect| format!("{} {} {} {}", at.x, at.y, at.width, at.height);
        let (screen, area) = (rect(self.screen), rect(self.area));
        format!("{} {screen} {area}", self.display)
    }

    pub fn from_words<'a>(mut words: impl Iterator<Item = &'a str>) -> Option<Self> {
        let display = words.next()?.parse().ok()?;
        let mut rect = || {
            let mut one = || words.next()?.parse().ok().filter(|n: &f64| n.is_finite());
            Some(PointRect {
                x: one()?,
                y: one()?,
                width: one()?,
                height: one()?,
            })
        };
        Some(Self {
            display,
            screen: rect()?,
            area: rect()?,
        })
    }
}

impl What {
    /// `None` if there is nothing that a card could show.
    pub fn of_text(found: Found) -> Option<Self> {
        let text = found.text()?;
        (escape(text).len() <= LONGEST).then_some(Self::Text(found))
    }

    /// From a size as `ruler::size_text` writes it.
    pub fn of_size(size: &str) -> Option<Self> {
        let (width, height) = size.split_once(" × ")?;
        Some(Self::Size(width.into(), height.into()))
    }

    /// For people who do not see the card.
    pub fn says(&self) -> String {
        match self {
            Self::Size(width, height) => format!("Copied {width} × {height}"),
            Self::Text(found) => found.says(),
            Self::Color(name, _) => format!("Copied {name}"),
            Self::Ask(_) => "Ready to record".into(),
            Self::Runs => "The recording runs".into(),
            Self::Panel(..) => "boomrust".into(),
        }
    }
}

impl Card {
    /// Whether it gets the keyboard at once. Otherwise the user goes on where they were.
    pub fn has_keyboard(&self) -> bool {
        matches!(self.what, What::Ask(_) | What::Panel(..))
    }

    /// As `Near::place`. `None` if it would be in the video.
    pub fn place(&self, free: (f64, f64), size: (i32, i32)) -> Option<(i32, i32)> {
        match self.what {
            What::Runs => self.near.beside(free, size, GAP_FOR_VIDEO),
            What::Panel(..) => {
                let close = self.near.beside(free, size, GAP_FOR_PANEL);
                Some(close.unwrap_or_else(|| self.near.place(free, size)))
            }
            _ => Some(self.near.place(free, size)),
        }
    }

    pub fn to_words(&self) -> String {
        let near = self.near.to_words();
        match &self.what {
            What::Size(width, height) => format!("{near} size {width} {height}"),
            What::Text(Found::Code(text)) => format!("{near} code {}", escape(text)),
            What::Text(found) => {
                format!("{near} text {}", escape(found.text().unwrap_or_default()))
            }
            What::Ask(line) => format!("{near} ask {}", escape(line)),
            What::Runs => format!("{near} runs "),
            What::Panel(copies, has_update) => format!("{near} panel {copies} {has_update}"),
            What::Color(name, color) => {
                format!(
                    "{near} color {} {}",
                    color::to_words(&[*color]),
                    escape(name)
                )
            }
        }
    }

    pub fn from_words(words: &str) -> Option<Self> {
        let mut parts = words.splitn(11, ' ');
        let near = Near::from_words(parts.by_ref().take(9))?;
        let (kind, rest) = (parts.next()?, parts.next()?);
        let what = match kind {
            "size" => {
                let (width, height) = rest.split_once(' ')?;
                What::Size(width.into(), height.into())
            }
            "text" => What::Text(Found::Text(unescape(rest))),
            "code" => What::Text(Found::Code(unescape(rest))),
            "ask" => What::Ask(unescape(rest)),
            "runs" => What::Runs,
            "panel" => {
                let (copies, has_update) = rest.split_once(' ')?;
                What::Panel(copies.parse().ok()?, has_update.parse().ok()?)
            }
            "color" => {
                let (color, name) = rest.split_once(' ')?;
                What::Color(unescape(name), *color::from_words(color)?.first()?)
            }
            _ => return None,
        };
        Some(Self { what, near })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> PointRect {
        PointRect {
            x,
            y,
            width,
            height,
        }
    }

    proptest! {
        #[test]
        fn cards_arrive_as_they_were_sent(text in "[^\0]{1,60}", x in -5000.5..5000.0) {
            let near = Near {
                display: 7,
                screen: rect(x, 0.0, 1440.0, 900.5),
                area: rect(x + 3.0, 4.0, 20.0, 30.25),
            };
            for what in [
                What::Size("12.5".into(), "7".into()),
                What::Text(Found::Text(text.clone())),
                What::Text(Found::Code(text.clone())),
                What::Color(text.clone(), [1, 2, 255]),
                What::Ask(text),
                What::Ask(String::new()),
                What::Runs,
                What::Panel(3, true),
            ] {
                let card = Card { what, near };
                let words = card.to_words();
                prop_assert!(!words.contains('\n'));
                prop_assert_eq!(Card::from_words(&words), Some(card));
            }
        }

        #[test]
        fn broken_words_never_panic(words in "[-0-9a-z. ]{0,80}") {
            let _ = Card::from_words(&words);
        }

        #[test]
        fn cards_stay_on_the_display(x in 0.0..1500.0, y in 0.0..1000.0, width in 0.0..1500.0, height in 0.0..1000.0) {
            let near = Near {
                display: 0,
                screen: rect(100.0, 50.0, 1500.0, 1000.0),
                area: rect(100.0 + x, 50.0 + y, width, height),
            };
            let (left, top) = near.place((1500.0, 1000.0), (300, 140));
            prop_assert!(left >= 0 && top >= 0 && left + 300 <= 1500 && top + 140 <= 1000);
        }
    }

    #[test]
    fn a_card_stands_below_what_was_copied() {
        // The display has two pixels for each unit of the card.
        let near = Near {
            display: 0,
            screen: rect(2000.0, 0.0, 2000.0, 1600.0),
            area: rect(2400.0, 200.0, 400.0, 100.0),
        };
        assert_eq!(near.place((1000.0, 800.0), (100, 50)), (250, 162));
        // Something that fills the display leaves no room next to it.
        let near = Near {
            area: near.screen,
            ..near
        };
        assert_eq!(near.place((1000.0, 800.0), (100, 50)), (450, 726));
        // And no place that the video does not show.
        let card = |what| Card { what, near };
        let place = |what| card(what).place((1000.0, 800.0), (100, 50));
        assert_eq!(place(What::Runs), None);
        assert_eq!(place(What::Ask(String::new())), Some((450, 726)));
    }

    #[test]
    fn the_panel_stays_at_its_bar() {
        let screen = rect(0.0, 0.0, 1000.0, 800.0);
        let place = |area| {
            let near = Near {
                display: 0,
                screen,
                area,
            };
            let what = What::Panel(3, false);
            Card { what, near }.place((1000.0, 800.0), (340, 500))
        };
        // At the top, as on a Mac, and close to the edge.
        assert_eq!(place(rect(900.0, 0.0, 30.0, 24.0)), Some((660, 30)));
        // At the bottom, as on Windows, or at a side.
        assert_eq!(place(rect(900.0, 752.0, 0.0, 48.0)), Some((660, 246)));
        assert_eq!(place(rect(0.0, 700.0, 60.0, 0.0)), Some((0, 194)));
    }

    #[test]
    fn only_what_can_be_shown_has_a_card() {
        assert_eq!(What::of_text(Found::Nothing), None);
        assert_eq!(What::of_text(Found::Text("a".repeat(LONGEST + 1))), None);
        assert_eq!(What::of_text(Found::Text("\n".repeat(LONGEST))), None);
        assert!(What::of_text(Found::Code("a".into())).is_some());
        let size = What::Size("116".into(), "56.5".into());
        assert_eq!(What::of_size("116 × 56.5"), Some(size));
    }
}
