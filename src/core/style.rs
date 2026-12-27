//! How an item is drawn, besides its color and size.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dash {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

impl Dash {
    pub const ALL: [Self; 3] = [Self::Solid, Self::Dashed, Self::Dotted];

    pub fn key(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Dashed => "dashed",
            Self::Dotted => "dotted",
        }
    }
}

/// Where a line has the tip of an arrow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Heads {
    /// A plain line.
    None,
    #[default]
    End,
    Both,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    /// In percent.
    pub opacity: u8,
    pub dash: Dash,
    /// Rectangles and ellipses have a color inside, and text has a box behind it.
    pub is_filled: bool,
    /// The radius of a rectangle's corners.
    pub corners: u16,
    pub heads: Heads,
    /// The tip of an arrow is two lines instead of a triangle.
    pub is_open: bool,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            opacity: 100,
            dash: Dash::Solid,
            is_filled: false,
            corners: 0,
            heads: Heads::End,
            is_open: false,
        }
    }
}

pub const OPACITIES: std::ops::RangeInclusive<u8> = 5..=100;
/// How much a highlighter covers unless the user says otherwise.
pub const HIGHLIGHT: u8 = 40;
pub const MOST_CORNERS: u16 = 999;

/// One part of a style, to change or remember it alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Opacity(u8),
    Dash(Dash),
    Filled(bool),
    Corners(u16),
    /// An arrow has a tip at both ends.
    Both(bool),
    Open(bool),
}

impl Style {
    pub fn set(&mut self, part: Part) {
        match part {
            Part::Opacity(opacity) => {
                self.opacity = opacity.clamp(*OPACITIES.start(), *OPACITIES.end());
            }
            Part::Dash(dash) => self.dash = dash,
            Part::Filled(on) => self.is_filled = on,
            Part::Corners(corners) => self.corners = corners.min(MOST_CORNERS),
            // A plain line stays one.
            Part::Both(_) if self.heads == Heads::None => {}
            Part::Both(on) => self.heads = if on { Heads::Both } else { Heads::End },
            Part::Open(on) => self.is_open = on,
        }
    }

    /// For the inside of a drawing: from percent to a byte.
    pub fn alpha(self) -> u8 {
        ((u32::from(self.opacity.min(100)) * 255 + 50) / 100) as u8
    }
}
