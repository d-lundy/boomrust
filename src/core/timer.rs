//! A timer: how long it runs, and how boomrust says so.

use std::{
    fmt,
    str::FromStr,
    time::{Duration, SystemTime},
};

use super::awake::{left_text, moment, seconds};

/// How long a timer runs, in seconds. From one second to a day.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span(u32);

impl Span {
    const LONGEST: u32 = 24 * 60 * 60;

    /// What the menu offers. The command and quick search take any other.
    pub const USUAL: [Self; 5] = [
        Self(5 * 60),
        Self(10 * 60),
        Self(15 * 60),
        Self(30 * 60),
        Self(60 * 60),
    ];

    /// What quick search shows before anything was typed.
    pub const DEFAULT: Self = Self::USUAL[1];

    /// What the main window offers.
    pub const FEW: [Self; 3] = [Self(5 * 60), Self(10 * 60), Self(25 * 60)];

    /// `25 min`, for a small place.
    pub fn short(self) -> String {
        match self.0 % 60 {
            0 => left_text(Duration::from_secs(self.0.into())),
            _ => self.key(),
        }
    }

    fn new(seconds: u32) -> Option<Self> {
        (1..=Self::LONGEST)
            .contains(&seconds)
            .then_some(Self(seconds))
    }

    pub fn time(self) -> Duration {
        Duration::from_secs(self.0.into())
    }

    fn parts(self) -> [(u32, &'static str); 3] {
        [
            (self.0 / 3600, "hour"),
            (self.0 / 60 % 60, "minute"),
            (self.0 % 60, "second"),
        ]
    }

    /// As short as on the command line: `1h30m`.
    pub fn key(self) -> String {
        let parts = self.parts().into_iter().filter(|(count, _)| *count > 0);
        parts
            .map(|(count, unit)| format!("{count}{}", &unit[..1]))
            .collect()
    }
}

/// `1 hour 30 minutes`
impl fmt::Display for Span {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut gap = "";
        for (count, unit) in self.parts() {
            if count > 0 {
                let s = if count == 1 { "" } else { "s" };
                write!(to, "{gap}{count} {unit}{s}")?;
                gap = " ";
            }
        }
        Ok(())
    }
}

/// Reads `10`, `90s`, `1h30m` and `1 hour 30 minutes`. A number alone means minutes.
impl FromStr for Span {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let text = text.trim().to_ascii_lowercase();
        if let Ok(minutes) = text.parse::<u16>() {
            return Self::new(u32::from(minutes) * 60).ok_or(());
        }
        let mut rest = text.as_str();
        let (mut seconds, mut last) = (0u32, u32::MAX);
        while !rest.is_empty() {
            let end = rest.find(|c: char| !c.is_ascii_digit()).ok_or(())?;
            let count: u32 = rest[..end].parse().map_err(|_| ())?;
            rest = rest[end..].trim_start();
            let end = rest
                .find(|c: char| !c.is_ascii_alphabetic())
                .unwrap_or(rest.len());
            let unit = match &rest[..end] {
                "h" | "hour" | "hours" => 3600,
                "m" | "min" | "mins" | "minute" | "minutes" => 60,
                "s" | "sec" | "secs" | "second" | "seconds" => 1,
                _ => return Err(()),
            };
            // From large to small, and each only once.
            if unit >= last {
                return Err(());
            }
            last = unit;
            let part = count.checked_mul(unit).ok_or(())?;
            seconds = seconds.checked_add(part).ok_or(())?;
            rest = rest[end..].trim_start();
        }
        Self::new(seconds).ok_or(())
    }
}

/// What somebody means who types `timer 10 min` in quick search. Without a time, the usual ones.
pub fn typed(text: &str) -> Vec<Span> {
    const WORD: &str = "timer";
    let text = text.trim();
    let rest = match text.get(..WORD.len()) {
        Some(word) if word.eq_ignore_ascii_case(WORD) => &text[WORD.len()..],
        _ => return Vec::new(),
    };
    if rest.is_empty() {
        return Span::USUAL.into();
    }
    rest.parse().into_iter().collect()
}

/// What the user asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// A timer that runs already ends without a word.
    Start(Span),
    Stop,
}

impl Wish {
    /// The word on the command line, too.
    pub fn key(self) -> String {
        match self {
            Self::Start(span) => span.key(),
            Self::Stop => "off".into(),
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        match key {
            "off" => Some(Self::Stop),
            _ => key.parse().ok().map(Self::Start),
        }
    }
}

/// A timer that runs. The end is a time of day, because timers of the system stand still while the
/// computer sleeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timer {
    pub span: Span,
    until: SystemTime,
}

impl Timer {
    /// `None` if the clock of the computer is at the end of its time.
    pub fn new(span: Span, now: SystemTime) -> Option<Self> {
        let until = now.checked_add(Duration::from_secs(span.0.into()))?;
        Some(Self { span, until })
    }

    /// For the windows, which are other processes: `10m@1767225600`.
    pub fn to_word(self) -> String {
        format!("{}@{}", self.span.key(), seconds(self.until))
    }

    pub fn from_word(word: &str) -> Option<Self> {
        let (span, until) = word.split_once('@')?;
        Some(Self {
            span: span.parse().ok()?,
            until: moment(until)?,
        })
    }

    /// What is left, in seconds. The last one counts, too.
    pub fn left(self, now: SystemTime) -> u64 {
        let left = self.until.duration_since(now).unwrap_or_default();
        left.as_millis().div_ceil(1000) as u64
    }

    pub fn until(self) -> SystemTime {
        self.until
    }

    pub fn is_over(self, now: SystemTime) -> bool {
        self.until <= now
    }

    /// Shown when it starts.
    pub fn says(self) -> String {
        format!("Timer for {}", self.span)
    }

    /// The message at the end. It says so when it comes late.
    pub fn message(self, now: SystemTime) -> String {
        let late = now.duration_since(self.until).unwrap_or_default();
        let is_over = format!("Your timer for {} is over.", self.span);
        match late.as_secs() / 60 {
            0 => is_over,
            minutes => {
                let late = match minutes {
                    1..60 => format!("{minutes} min"),
                    _ => format!("{} h {} min", minutes / 60, minutes % 60),
                };
                format!("{is_over} It ended {late} ago, while the computer was asleep.")
            }
        }
    }

    /// The title in the menu, with the time that is left.
    fn title(self, now: SystemTime) -> String {
        let left = self.until.duration_since(now).unwrap_or_default();
        format!("Timer: {} left", left_text(left))
    }
}

/// The title of the menu, whether it runs or not.
pub fn title(timer: Option<Timer>, now: SystemTime) -> String {
    timer.map_or_else(|| "Timer".into(), |timer| timer.title(now))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn span(text: &str) -> Option<Span> {
        text.parse().ok()
    }

    #[test]
    fn times_are_read() {
        for (text, seconds) in [
            ("10", 600),
            (" 10 min ", 600),
            ("10m", 600),
            ("90s", 90),
            ("1h30m", 5400),
            ("1 Hour 30 Minutes", 5400),
            ("1h 1s", 3601),
            ("24h", 86_400),
            ("1440", 86_400),
        ] {
            assert_eq!(span(text), Some(Span(seconds)), "{text}");
        }
        for wrong in [
            "",
            "0",
            "0m",
            "-5",
            "1.5h",
            "10x",
            "m",
            "1h30",
            "30m1h",
            "5m5m",
            "25h",
            "1441",
            "99999999999s",
            "4294967295h",
            "5 мин",
        ] {
            assert_eq!(span(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn times_are_written() {
        assert_eq!(Span(5400).to_string(), "1 hour 30 minutes");
        assert_eq!(Span(61).to_string(), "1 minute 1 second");
        assert_eq!(Span(5400).key(), "1h30m");
        assert_eq!(Wish::Stop.key(), "off");
    }

    #[test]
    fn quick_search_knows_the_word() {
        assert_eq!(typed("Timer 10 min"), [Span(600)]);
        assert_eq!(typed("timer25"), [Span(1500)]);
        assert_eq!(typed(" timer "), Span::USUAL);
        for other in ["", "time", "timers", "timer x", "a timer 5", "timeé"] {
            assert!(typed(other).is_empty(), "{other}");
        }
    }

    #[test]
    fn it_says_what_is_left_and_how_late_it_is() {
        let start = SystemTime::UNIX_EPOCH;
        let after = |seconds| start + Duration::from_secs(seconds);
        let timer = Timer::new(Span(600), start).unwrap();
        assert_eq!(timer.says(), "Timer for 10 minutes");
        assert_eq!(title(None, start), "Timer");
        assert_eq!(title(Some(timer), start), "Timer: 10 min left");
        assert_eq!(title(Some(timer), after(541)), "Timer: 1 min left");
        assert!(!timer.is_over(after(599)) && timer.is_over(after(600)));
        let over = "Your timer for 10 minutes is over.";
        assert_eq!(timer.message(after(601)), over);
        assert!(timer.message(after(600 + 180)).contains("ended 3 min ago"));
        assert!(timer.message(after(600 + 3900)).contains("1 h 5 min ago"));
    }

    proptest! {
        #[test]
        fn times_survive(seconds in 1u32..=Span::LONGEST, text in any::<String>()) {
            let span = Span(seconds);
            prop_assert_eq!(span.key().parse(), Ok(span));
            prop_assert_eq!(span.to_string().parse(), Ok(span));
            let _ = typed(&text);
        }
    }
}
