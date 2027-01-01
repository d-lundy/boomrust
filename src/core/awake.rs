//! For how long the computer stays awake, and how boomrust says so.

use std::{
    fmt,
    str::FromStr,
    time::{Duration, SystemTime},
};

use super::files::LocalTime;

/// A time of day, in minutes since midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clock(u16);

impl Clock {
    const DAY: u16 = 24 * 60;

    /// Later or earlier by that many minutes, also past midnight.
    pub fn step(self, minutes: i16) -> Self {
        let day = i32::from(Self::DAY);
        let new = (i32::from(self.0) + i32::from(minutes)).rem_euclid(day);
        Self(new as u16)
    }

    /// Whether this time comes only tomorrow.
    fn is_tomorrow(self, now: LocalTime) -> bool {
        self.0 <= u16::from(now.hour) * 60 + u16::from(now.minute)
    }

    /// What the clock shows then. If the clocks change before that, it is an hour off.
    pub fn after(now: LocalTime, left: Duration) -> Self {
        let now = u64::from(now.hour) * 3600 + u64::from(now.minute) * 60 + u64::from(now.second);
        let day = u64::from(Self::DAY);
        Self(((now + left.as_secs() % (day * 60)) / 60 % day) as u16)
    }

    /// How long it takes until the clock shows this time again.
    fn wait(self, now: LocalTime) -> Duration {
        let now = u64::from(now.hour) * 3600 + u64::from(now.minute) * 60 + u64::from(now.second);
        let day = u64::from(Self::DAY) * 60;
        // A leap second can be the 60th one.
        let seconds = (u64::from(self.0) * 60 + day - now.min(day - 1)) % day;
        Duration::from_secs(if seconds == 0 { day } else { seconds })
    }
}

/// When most people stop working.
impl Default for Clock {
    fn default() -> Self {
        Self(18 * 60)
    }
}

impl fmt::Display for Clock {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

/// Reads `18:00` and `6pm`.
impl FromStr for Clock {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let text = text.to_ascii_lowercase();
        let number = |text: &str| {
            let is_right = matches!(text.len(), 1 | 2) && text.bytes().all(|b| b.is_ascii_digit());
            is_right
                .then(|| text.parse::<u16>().ok())
                .flatten()
                .ok_or(())
        };
        let (time, half) = match (text.strip_suffix("am"), text.strip_suffix("pm")) {
            (Some(time), _) => (time, Some(0)),
            (_, Some(time)) => (time, Some(12)),
            _ => (text.as_str(), None),
        };
        let (hour, minute) = match time.split_once(':') {
            Some((hour, minute)) if minute.len() == 2 => (number(hour)?, number(minute)?),
            // A number alone could mean hours or minutes too.
            None if half.is_some() => (number(time)?, 0),
            _ => return Err(()),
        };
        let hour = match half {
            Some(half) if (1..=12).contains(&hour) => hour % 12 + half,
            None if hour < 24 => hour,
            _ => return Err(()),
        };
        (minute < 60).then_some(Self(hour * 60 + minute)).ok_or(())
    }
}

/// What the menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    Hour,
    TwoHours,
    Until(Clock),
    UntilStopped,
}

impl Length {
    fn time(self, now: LocalTime) -> Option<Duration> {
        const HOUR: Duration = Duration::from_secs(60 * 60);
        match self {
            Self::Hour => Some(HOUR),
            Self::TwoHours => Some(2 * HOUR),
            // In a night when the clocks change, this can be an hour off.
            Self::Until(clock) => Some(clock.wait(now)),
            Self::UntilStopped => None,
        }
    }

    /// Shown when it starts.
    pub fn says(self, now: LocalTime) -> String {
        match self {
            Self::Hour => "Awake for 1 hour".into(),
            Self::TwoHours => "Awake for 2 hours".into(),
            Self::Until(clock) if clock.is_tomorrow(now) => format!("Awake until {clock} tomorrow"),
            Self::Until(clock) => format!("Awake until {clock}"),
            Self::UntilStopped => "Awake until you stop it".into(),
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
    /// Those with a word of their own.
    const WORDS: [Self; 5] = [
        Self::Start(Length::Hour),
        Self::Start(Length::TwoHours),
        Self::Start(Length::UntilStopped),
        Self::Stop,
        Self::Toggle,
    ];

    /// The word on the command line, too.
    pub fn key(self) -> String {
        match self {
            Self::Start(Length::Hour) => "1h".into(),
            Self::Start(Length::TwoHours) => "2h".into(),
            Self::Start(Length::Until(clock)) => clock.to_string(),
            Self::Start(Length::UntilStopped) => "on".into(),
            Self::Stop => "off".into(),
            Self::Toggle => "toggle".into(),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        let until = || Some(Self::Start(Length::Until(key.parse().ok()?)));
        let word = Self::WORDS.into_iter().find(|wish| wish.key() == key);
        word.or_else(until)
    }
}

/// The computer is kept awake. The end is a time of day, so it is also right after the computer slept,
/// for example because it was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Awake {
    until: Option<SystemTime>,
    /// What the user chose.
    pub length: Length,
}

impl Awake {
    /// `now` and `local` are the same moment.
    pub fn new(length: Length, now: SystemTime, local: LocalTime) -> Self {
        Self {
            until: length.time(local).and_then(|time| now.checked_add(time)),
            length,
        }
    }

    /// For the windows, which are other processes: `1h@1767225600`. Without an end, it is only `on`.
    pub fn to_word(self) -> String {
        let length = Wish::Start(self.length).key();
        match self.until {
            Some(until) => format!("{length}@{}", seconds(until)),
            None => length,
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        let (length, until) = match word.split_once('@') {
            Some((length, until)) => (length, Some(moment(until)?)),
            None => (word, None),
        };
        match Wish::from_key(length)? {
            Wish::Start(length) => Some(Self { until, length }),
            Wish::Stop | Wish::Toggle => None,
        }
    }

    /// In a window: `On until 18:00`. `now` and `local` are the same moment.
    pub fn state(self, now: SystemTime, local: LocalTime) -> String {
        let clock = match (self.length, self.until) {
            (Length::Until(clock), _) => clock,
            (_, Some(until)) => {
                let left = until.duration_since(now).unwrap_or_default();
                Clock::after(local, left)
            }
            (_, None) => return "On until you stop it".into(),
        };
        format!("On until {clock}")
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
        if let Length::Until(clock) = self.length {
            return format!("Awake until {clock}");
        }
        let left = until.duration_since(now).unwrap_or_default();
        format!("Awake: {} left", left_text(left))
    }
}

/// Since 1970.
pub(super) fn seconds(time: SystemTime) -> u64 {
    let since = time.duration_since(SystemTime::UNIX_EPOCH);
    since.map_or(0, |since| since.as_secs())
}

pub(super) fn moment(seconds: &str) -> Option<SystemTime> {
    let since = Duration::from_secs(seconds.parse().ok()?);
    SystemTime::UNIX_EPOCH.checked_add(since)
}

/// `1 h 5 min`. The last minute counts as one.
pub fn left_text(left: Duration) -> String {
    let minutes = left.as_secs().div_ceil(60);
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// The title of the menu, whether it runs or not.
pub fn title(awake: Option<Awake>, now: SystemTime) -> String {
    awake.map_or_else(|| "Keep Awake".into(), |awake| awake.title(now))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn local(hour: u8, minute: u8, second: u8) -> LocalTime {
        LocalTime {
            year: 2026,
            month: 12,
            day: 28,
            hour,
            minute,
            second,
        }
    }

    #[test]
    fn windows_say_until_when() {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let local = local(23, 30, 15);
        for (length, says) in [
            (Length::Hour, "On until 00:30"),
            (Length::TwoHours, "On until 01:30"),
            (Length::Until("18:00".parse().unwrap()), "On until 18:00"),
            (Length::UntilStopped, "On until you stop it"),
        ] {
            let awake = Awake::new(length, now, local);
            assert_eq!(awake.state(now, local), says);
            assert_eq!(Awake::from_word(&awake.to_word()), Some(awake));
        }
        for wrong in ["", "off", "toggle", "1h@", "1h@x", "3h@5", "@5"] {
            assert_eq!(Awake::from_word(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn times_of_day_are_read_and_written() {
        for (text, written) in [
            ("18:00", "18:00"),
            ("8:05", "08:05"),
            ("00:00", "00:00"),
            ("23:59", "23:59"),
            ("6pm", "18:00"),
            ("6:30PM", "18:30"),
            ("12am", "00:00"),
            ("12pm", "12:00"),
        ] {
            let clock: Clock = text.parse().unwrap();
            assert_eq!(clock.to_string(), written, "{text}");
        }
        for wrong in [
            "", "18", "24:00", "18:60", "18:0", "18:000", "0pm", "13pm", "pm", ":30", "+6:00",
            "6:30:00", "-1:00", "6 pm", "é:00",
        ] {
            assert_eq!(wrong.parse::<Clock>(), Err(()), "{wrong}");
        }
        assert_eq!(Clock::default().step(30).to_string(), "18:30");
        let midnight: Clock = "00:00".parse().unwrap();
        assert_eq!(midnight.step(-30).to_string(), "23:30");
        assert_eq!(midnight.step(-30).step(30), midnight);
    }

    #[test]
    fn a_time_of_day_is_the_next_one() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let six = Length::Until(Clock::default());
        for (now, seconds, says) in [
            (local(17, 30, 0), 1800, "Awake until 18:00"),
            (local(17, 59, 59), 1, "Awake until 18:00"),
            (local(18, 0, 0), 86_400, "Awake until 18:00 tomorrow"),
            (local(18, 0, 1), 86_399, "Awake until 18:00 tomorrow"),
            (local(0, 0, 0), 64_800, "Awake until 18:00"),
            (local(23, 59, 60), 64_801, "Awake until 18:00 tomorrow"),
        ] {
            let awake = Awake::new(six, start, now);
            assert_eq!(awake.until(), Some(start + Duration::from_secs(seconds)));
            assert_eq!(six.says(now), says);
            assert_eq!(awake.title(start), "Awake until 18:00");
        }
    }

    proptest! {
        #[test]
        fn every_time_of_day_survives(minutes in 0..Clock::DAY, any in ".{0,8}") {
            let wish = Wish::Start(Length::Until(Clock(minutes)));
            prop_assert_eq!(Wish::from_key(&wish.key()), Some(wish));
            if let Some(wish) = Wish::from_key(&any) {
                prop_assert_eq!(Wish::from_key(&wish.key()), Some(wish));
            }
        }
    }

    #[test]
    fn the_menu_says_how_long_it_still_takes() {
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000);
        let at = |seconds| start + Duration::from_secs(seconds);
        let two = Awake::new(Length::TwoHours, start, local(9, 0, 0));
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
        let endless = Awake::new(Length::UntilStopped, start, local(9, 0, 0));
        assert!(!endless.is_over(at(1_000_000_000)));
        assert_eq!(endless.title(start), "Awake until You Stop It");
        assert_eq!(title(None, start), "Keep Awake");
    }

    #[test]
    fn wishes_have_different_words() {
        for wish in Wish::WORDS {
            assert_eq!(Wish::from_key(&wish.key()), Some(wish));
        }
        assert_eq!(Wish::from_key("3h"), None);
    }
}
