//! The list of files that boomrust saved, for the main window. It has only where they are and when they
//! were saved. Nobody searches the disk, and the files themselves stay where they are whatever happens here.

use std::path::{Path, PathBuf};

use super::{
    files::LocalTime,
    message::{escape, unescape},
};

/// Older ones leave the list.
pub const MOST: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub path: PathBuf,
    /// In seconds since 1970.
    pub time: u64,
}

/// The newest is first, and each file is there once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Library(Vec<Saved>);

impl Library {
    /// Ignores lines that it does not understand.
    pub fn read(text: &str) -> Self {
        let mut library = Self::default();
        let lines = text.lines().filter_map(|line| {
            let (time, path) = line.split_once(' ')?;
            let path = PathBuf::from(unescape(path));
            let time = time.parse().ok()?;
            path.is_absolute().then_some(Saved { path, time })
        });
        for saved in lines {
            if library.0.len() == MOST {
                break;
            }
            if !library.has(&saved.path) {
                library.0.push(saved);
            }
        }
        library
    }

    /// Names that are no text, which only Linux has, are left out.
    pub fn write(&self) -> String {
        let lines = self.0.iter().filter_map(|saved| {
            let path = escape(saved.path.to_str()?);
            Some(format!("{} {path}\n", saved.time))
        });
        lines.collect()
    }

    fn has(&self, path: &Path) -> bool {
        self.0.iter().any(|saved| saved.path == path)
    }

    /// One that was saved again is at the top again.
    pub fn add(&mut self, path: PathBuf, time: u64) {
        self.forget(&path);
        self.0.insert(0, Saved { path, time });
        self.0.truncate(MOST);
    }

    pub fn forget(&mut self, path: &Path) {
        self.0.retain(|saved| saved.path != path);
    }

    pub fn into_all(self) -> Vec<Saved> {
        self.0
    }
}

/// A short name for a file. The ones that boomrust made up are long and begin alike, so they become the day and
/// the time.
pub fn name(path: &Path, now: LocalTime) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    moment(&stem, now).unwrap_or_else(|| stem.into_owned())
}

fn moment(stem: &str, now: LocalTime) -> Option<String> {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (day, time) = stem.strip_prefix("boomrust ")?.split_once(" at ")?;
    let parts = |text: &str, by| -> Option<[u32; 3]> {
        let parts: Option<Vec<u32>> = text.split(by).map(|part| part.parse().ok()).collect();
        parts?.try_into().ok()
    };
    let [year, month, day] = parts(day, '-')?;
    // A second one of the same second has a number behind it.
    let (time, more) = time
        .split_once(' ')
        .map_or((time, None), |(time, more)| (time, Some(more)));
    let [hour, minute, _] = parts(time, '.')?;
    let name = MONTHS.get(month.checked_sub(1)? as usize)?;
    let today = (now.year as i64, i64::from(now.month), u32::from(now.day));
    let month = i64::from(month);
    // In January, everybody knows which December that was.
    let months = (today.0 - i64::from(year)) * 12 + today.1 - month;
    let day = match (i64::from(year), month, day) == today {
        true => "Today".into(),
        false if (0..12).contains(&months) => format!("{day} {name}"),
        false => format!("{day} {name} {year}"),
    };
    let more = more.map(|more| format!(" ({more})")).unwrap_or_default();
    Some(format!("{day}, {hour:02}:{minute:02}{more}"))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn full(name: &str) -> PathBuf {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        // Not joined: on Windows, `a:` would lead to another drive.
        format!("{root}{name}").into()
    }

    #[test]
    fn each_file_is_there_once_and_the_newest_first() {
        let mut library = Library::default();
        for (name, time) in [("a.png", 1), ("b.mp4", 2), ("a.png", 3)] {
            library.add(full(name), time);
        }
        let names = |library: &Library| -> Vec<(PathBuf, u64)> {
            let all = library.clone().into_all().into_iter();
            all.map(|saved| (saved.path, saved.time)).collect()
        };
        assert_eq!(names(&library), [(full("a.png"), 3), (full("b.mp4"), 2)]);
        library.forget(&full("a.png"));
        assert_eq!(names(&library), [(full("b.mp4"), 2)]);
    }

    #[test]
    fn it_never_grows_without_an_end() {
        let mut library = Library::default();
        for number in 0..MOST + 10 {
            library.add(full(&format!("{number}.png")), number as u64);
        }
        let text = library.write();
        let all = library.into_all();
        assert_eq!(all.len(), MOST);
        assert_eq!(all[0].path, full(&format!("{}.png", MOST + 9)));
        // Somebody could have made the file longer.
        let doubled = format!("{text}{}", text.replace(".png", ".jpg"));
        assert_eq!(Library::read(&doubled).into_all().len(), MOST);
    }

    #[test]
    fn broken_lines_are_ignored() {
        let good = Library(vec![Saved {
            path: full("a b.png"),
            time: 7,
        }]);
        let text = format!("\nnonsense\n-1 /a\n8 relative.png\n9 \n{}", good.write());
        assert_eq!(Library::read(&text), good);
    }

    #[test]
    fn names_are_short() {
        let now = LocalTime {
            year: 2027,
            month: 1,
            day: 2,
            hour: 9,
            minute: 0,
            second: 0,
        };
        for (file, short) in [
            ("boomrust 2027-01-02 at 08.05.59.png", "Today, 08:05"),
            ("boomrust 2027-01-02 at 08.05.59 2.png", "Today, 08:05 (2)"),
            ("boomrust 2027-01-01 at 23.59.00.mp4", "1 Jan, 23:59"),
            ("boomrust 2026-12-31 at 23.59.00.mp4", "31 Dec, 23:59"),
            ("boomrust 2026-01-31 at 23.59.00.mp4", "31 Jan 2026, 23:59"),
            (
                "boomrust 2026-13-31 at 23.59.00.mp4",
                "boomrust 2026-13-31 at 23.59.00",
            ),
            ("plan v1.2.png", "plan v1.2"),
        ] {
            assert_eq!(name(&full(file), now), short);
        }
    }

    proptest! {
        #[test]
        fn names_with_anything_in_them_come_back(names in prop::collection::vec("[^/\\\\\0]{1,20}", 0..8)) {
            let mut library = Library::default();
            for (time, name) in names.iter().enumerate() {
                library.add(full(name), time as u64);
            }
            prop_assert_eq!(Library::read(&library.write()), library);
        }

        #[test]
        fn any_text_is_read(text in ".{0,300}") {
            let _ = Library::read(&text);
        }
    }
}
