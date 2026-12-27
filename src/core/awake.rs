//! For how long the computer stays awake, and how boomrust says so.

use std::time::{Duration, SystemTime};

/// What the menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    Hour,
    TwoHours,
    UntilStopped,
}

impl Length {
    pub const ALL: [Self; 3] = [Self::Hour, Self::TwoHours, Self::UntilStopped];

    fn time(self) -> Option<Duration> {
        const HOUR: Duration = Duration::from_secs(60 * 60);
        match self {
            Self::Hour => Some(HOUR),
            Self::TwoHours => Some(2 * HOUR),
            Self::UntilStopped => None,
        }
    }

    /// Shown when it starts.
    pub fn says(self) -> &'static str {
        match self {
            Self::Hour => "Awake for 1 hour",
            Self::TwoHours => "Awake for 2 hours",
            Self::UntilStopped => "Awake until you stop it",
        }
    }
}

/// What the user asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Start(Length),
    Stop,
    /// Stops if it runs, and else starts until it is stopped.
    Toggle,
}

impl Wish {
    pub const ALL: [Self; 5] = [
        Self::Start(Length::Hour),
        Self::Start(Length::TwoHours),
        Self::Start(Length::UntilStopped),
        Self::Stop,
        Self::Toggle,
    ];

    /// The word on the command line, too.
    pub fn key(self) -> &'static str {
        match self {
            Self::Start(Length::Hour) => "1h",
            Self::Start(Length::TwoHours) => "2h",
            Self::Start(Length::UntilStopped) => "on",
            Self::Stop => "off",
            Self::Toggle => "toggle",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|wish| wish.key() == key)
    }
}

/// The computer is kept awake. The end is a time of day, so it is also right after the computer slept,
/// for example because it was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Awake {
    until: Option<SystemTime>,
}

impl Awake {
    pub fn new(length: Length, now: SystemTime) -> Self {
        Self {
            until: length.time().and_then(|time| now.checked_add(time)),
        }
    }

    pub fn until(self) -> Option<SystemTime> {
        self.until
    }

    pub fn is_over(self, now: SystemTime) -> bool {
        self.until.is_some_and(|until| until <= now)
    }

    /// The title in the menu, with the time that is left.
    pub fn title(self, now: SystemTime) -> String {
        let Some(until) = self.until else {
            return "Awake until You Stop It".into();
        };
        let left = until.duration_since(now).unwrap_or_default();
        // The last minute counts as one.
        let minutes = left.as_secs().div_ceil(60);
        match (minutes / 60, minutes % 60) {
            (0, minutes) => format!("Awake: {minutes} min left"),
            (hours, 0) => format!("Awake: {hours} h left"),
            (hours, minutes) => format!("Awake: {hours} h {minutes} min left"),
        }
    }
}

/// The title of the menu, whether it runs or not.
pub fn title(awake: Option<Awake>, now: SystemTime) -> String {
    awake.map_or_else(|| "Keep Awake".into(), |awake| awake.title(now))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_says_how_long_it_still_takes() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let at = |seconds| start + Duration::from_secs(seconds);
        let two = Awake::new(Length::TwoHours, start);
        for (seconds, title) in [
            (0, "Awake: 2 h left"),
            (1, "Awake: 2 h left"),
            (60, "Awake: 1 h 59 min left"),
            (3600, "Awake: 1 h left"),
            (3660, "Awake: 59 min left"),
            (7199, "Awake: 1 min left"),
            (9000, "Awake: 0 min left"),
        ] {
            assert_eq!(two.title(at(seconds)), title, "{seconds}");
        }
        assert!(!two.is_over(at(7199)));
        assert!(two.is_over(at(7200)));
        let endless = Awake::new(Length::UntilStopped, start);
        assert!(!endless.is_over(at(1_000_000_000)));
        assert_eq!(endless.title(start), "Awake until You Stop It");
        assert_eq!(title(None, start), "Keep Awake");
    }

    #[test]
    fn wishes_have_different_words() {
        for wish in Wish::ALL {
            assert_eq!(Wish::from_key(wish.key()), Some(wish));
        }
        assert_eq!(Wish::from_key("3h"), None);
    }
}
