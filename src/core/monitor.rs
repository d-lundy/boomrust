//! What the computer is busy with. Two looks at the system's counters, a moment apart, say how much happened
//! in between.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

/// One running program. A program that runs several times is there several times.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Process {
    pub number: u32,
    pub name: String,
    /// How long it has used a processor core so far.
    pub busy: Duration,
    pub memory: u64,
}

/// Everything the system counts, at one moment.
#[derive(Clone, Debug)]
pub struct Counters {
    pub time: Instant,
    /// Of all cores together, in any unit: how long they worked, and how long they were there.
    pub busy: u64,
    pub all: u64,
    pub memory: Part,
    pub disk: Part,
    /// In bytes, since the start of the computer.
    pub received: u64,
    pub sent: u64,
    pub processes: Vec<Process>,
}

/// How much of something is used, in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub used: u64,
    pub all: u64,
}

impl Part {
    /// From 0 to 1.
    pub fn share(self) -> f32 {
        share(self.used as f64, self.all as f64)
    }
}

fn share(part: f64, all: f64) -> f32 {
    if all > 0.0 {
        (part / all).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// All running copies of a program together.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub name: String,
    /// The share of the whole computer, from 0 to 1.
    pub processor: f32,
    pub memory: u64,
}

/// What happened between two moments.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Load {
    pub processor: f32,
    pub memory: Part,
    pub disk: Part,
    /// In bytes per second.
    pub received: u64,
    pub sent: u64,
    pub programs: Vec<Program>,
}

impl Load {
    /// A counter can also go back, for example if a network card is taken out. Then nothing happened.
    pub fn between(old: &Counters, new: &Counters, cores: usize) -> Self {
        let time = new.time.saturating_duration_since(old.time).as_secs_f64();
        let per_second = |old: u64, new: u64| {
            if time > 0.0 {
                (new.saturating_sub(old) as f64 / time) as u64
            } else {
                0
            }
        };
        let before: HashMap<_, _> = old.processes.iter().map(|one| (one.number, one)).collect();
        let mut programs: HashMap<&str, Program> = HashMap::new();
        for one in &new.processes {
            // A new program can have the number of an old one. All that it did was in between then.
            let before = before.get(&one.number).filter(|old| old.name == one.name);
            let before = before.map_or(Duration::ZERO, |old| old.busy);
            let busy = one.busy.saturating_sub(before).as_secs_f64();
            let program = programs.entry(&one.name).or_insert_with(|| Program {
                name: one.name.clone(),
                processor: 0.0,
                memory: 0,
            });
            let part = share(busy, time * cores.max(1) as f64);
            program.processor = (program.processor + part).min(1.0);
            program.memory = program.memory.saturating_add(one.memory);
        }
        Self {
            processor: share(
                new.busy.saturating_sub(old.busy) as f64,
                new.all.saturating_sub(old.all) as f64,
            ),
            memory: new.memory,
            disk: new.disk,
            received: per_second(old.received, new.received),
            sent: per_second(old.sent, new.sent),
            programs: programs.into_values().collect(),
        }
    }

    /// The ones that use most, the first one most of all.
    pub fn top(&self, by: By, count: usize) -> Vec<&Program> {
        let mut all: Vec<_> = self.programs.iter().collect();
        all.sort_by(|a, b| {
            let processor = b.processor.total_cmp(&a.processor);
            let memory = b.memory.cmp(&a.memory);
            let order = match by {
                By::Processor => processor.then(memory),
                By::Memory => memory.then(processor),
            };
            order.then_with(|| a.name.cmp(&b.name))
        });
        all.truncate(count);
        all
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Processor,
    Memory,
}

/// `1.5 GB`. With 1000, as the systems show disks, or 1024 for memory.
pub fn size(bytes: u64, step: u32) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let step = f64::from(step);
    let mut size = bytes as f64;
    let mut unit = 0;
    // What would be shown as 1000 is one of the next.
    while size >= step - 0.5 && unit + 1 < UNITS.len() {
        size /= step;
        unit += 1;
    }
    if unit > 1 && size < 9.95 {
        format!("{size:.1} {}", UNITS[unit])
    } else {
        format!("{size:.0} {}", UNITS[unit])
    }
}

pub fn percent(share: f32) -> String {
    format!("{:.0}%", share * 100.0)
}

/// `/proc/stat`: how long all cores worked, and how long they were there.
pub fn linux_processor(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().next()?.strip_prefix("cpu ")?;
    let mut times = [0u64; 8];
    // The times of guests, which come after these, are in the first two.
    for (time, word) in times.iter_mut().zip(line.split_whitespace()) {
        *time = word.parse().ok()?;
    }
    let all = times
        .iter()
        .fold(0, |sum: u64, time| sum.saturating_add(*time));
    // Waiting for a disk is no work.
    let idle = times[3].saturating_add(times[4]);
    Some((all.saturating_sub(idle), all))
}

/// `/proc/meminfo`. What Linux only keeps because nobody needs the room is free.
pub fn linux_memory(text: &str) -> Option<Part> {
    let find = |name: &str| {
        let line = text.lines().find_map(|line| line.strip_prefix(name))?;
        let number: u64 = line
            .strip_prefix(':')?
            .split_whitespace()
            .next()?
            .parse()
            .ok()?;
        number.checked_mul(1024)
    };
    let all = find("MemTotal")?;
    let used = all.saturating_sub(find("MemAvailable")?);
    Some(Part { used, all })
}

/// `/proc/net/dev`: received and sent, without what stays in the computer. `is_real` knows which
/// ones are cards, because what goes through a bridge or a tunnel goes through one of them as well.
pub fn linux_network(text: &str, is_real: impl Fn(&str) -> bool) -> (u64, u64) {
    let mut sum = (0u64, 0u64);
    for (name, numbers) in text.lines().filter_map(|line| line.split_once(':')) {
        if !is_real(name.trim()) {
            continue;
        }
        let number = |at| -> Option<u64> { numbers.split_whitespace().nth(at)?.parse().ok() };
        sum.0 = sum.0.saturating_add(number(0).unwrap_or(0));
        sum.1 = sum.1.saturating_add(number(8).unwrap_or(0));
    }
    sum
}

/// `/proc/1/stat`: the short name, and how long it worked, in ticks.
pub fn linux_process(text: &str) -> Option<(&str, u64)> {
    // The name can have spaces and brackets itself.
    let (start, end) = (text.find('(')?, text.rfind(')')?);
    let name = text.get(start + 1..end)?;
    let mut words = text.get(end + 1..)?.split_whitespace().skip(11);
    let (user, system): (u64, u64) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
    Some((name, user.saturating_add(system)))
}

/// `/proc/1/statm`: how many pages of memory belong to this program alone.
pub fn linux_pages(text: &str) -> Option<u64> {
    let mut words = text.split_whitespace().skip(1).map(str::parse::<u64>);
    let (all, shared) = (words.next()?.ok()?, words.next()?.ok()?);
    Some(all.saturating_sub(shared))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn one(number: u32, name: &str, busy: u64, memory: u64) -> Process {
        Process {
            number,
            name: name.into(),
            busy: Duration::from_millis(busy),
            memory,
        }
    }

    fn counters(time: Instant, count: u64, processes: Vec<Process>) -> Counters {
        Counters {
            time,
            busy: count,
            all: count * 4,
            memory: Part { used: 3, all: 4 },
            disk: Part::default(),
            received: count * 10,
            sent: count,
            processes,
        }
    }

    #[test]
    fn a_load_is_what_happened_in_between() {
        let start = Instant::now();
        let old = [
            one(1, "web", 5000, 10),
            one(2, "mail", 100, 50),
            one(4, "old", 9000, 1),
        ];
        let new = [
            one(1, "web", 6000, 20),
            one(3, "web", 1000, 30),
            one(2, "mail", 100, 40),
            // This number belonged to another program before.
            one(4, "new", 200, 1),
        ];
        let old = counters(start, 1000, old.into());
        let new = counters(start + Duration::from_secs(2), 2000, new.into());
        let load = Load::between(&old, &new, 4);
        assert_eq!(load.processor, 0.25);
        assert_eq!((load.received, load.sent), (5000, 500));
        assert_eq!(load.memory.share(), 0.75);
        assert_eq!(load.disk.share(), 0.0);
        let names = |by| -> Vec<_> { load.top(by, 2).iter().map(|one| &*one.name).collect() };
        assert_eq!(names(By::Processor), ["web", "new"]);
        assert_eq!(names(By::Memory), ["web", "mail"]);
        let web = load.top(By::Processor, 1)[0];
        assert_eq!((web.processor, web.memory), (0.25, 50));
        // Counters that went back.
        let back = Load::between(&new, &old, 4);
        assert_eq!((back.processor, back.received), (0.0, 0));
    }

    #[test]
    fn sizes_are_short() {
        let all = [
            (0, "0 B"),
            (999, "999 B"),
            (1000, "1 KB"),
            (999_900, "1.0 MB"),
            (1_500_000, "1.5 MB"),
            (9_960_000, "10 MB"),
            (245_000_000_000, "245 GB"),
        ];
        for (bytes, right) in all {
            assert_eq!(size(bytes, 1000), right);
        }
        assert_eq!(size(16 << 30, 1024), "16 GB");
        assert_eq!(percent(0.256), "26%");
    }

    #[test]
    fn linux_is_understood() {
        let stat = "cpu  100 20 30 800 50 1 2 3 40 0\ncpu0 1 2 3\n";
        assert_eq!(linux_processor(stat), Some((156, 1006)));
        assert_eq!(linux_processor("cpu0 1 2"), None);
        let memory = "MemTotal:       1000 kB\nMemFree:  1 kB\nMemAvailable:    400 kB\n";
        let right = Part {
            used: 600 * 1024,
            all: 1000 * 1024,
        };
        assert_eq!(linux_memory(memory), Some(right));
        let net = "Inter-|   Receive\n face |bytes\n    lo: 5 1 0 0 0 0 0 0 5 1\n  eth0: 100 1 0 0 0 0 0 0 200 1 0 0 0 0 0 0\n wlan0:7 0 0 0 0 0 0 0 8\n";
        assert_eq!(linux_network(net, |name| name != "lo"), (107, 208));
        let process = "12 (a ) b) S 1 12 12 0 -1 4194560 1 2 3 4 70 30 0 0 20 0";
        assert_eq!(linux_process(process), Some(("a ) b", 100)));
        assert_eq!(linux_pages("500 90 30 1 0 5 0\n"), Some(60));
    }

    proptest! {
        #[test]
        fn no_numbers_break_it(numbers in prop::array::uniform8(any::<u64>()), cores in 0usize..300, wait in 0u64..5000) {
            let [a, b, c, d, e, f, g, h] = numbers;
            let start = Instant::now();
            let make = |time, busy, all, x: u64, y| Counters {
                time,
                busy,
                all,
                memory: Part { used: x, all: y },
                disk: Part { used: y, all: x },
                received: x,
                sent: y,
                processes: vec![one(1, "a", x, y), one(2, "a", y, x), one(1, "b", x, y)],
            };
            let later = start + Duration::from_millis(wait);
            let load = Load::between(&make(start, a, b, c, d), &make(later, e, f, g, h), cores);
            let shares = [load.processor, load.memory.share(), load.disk.share()];
            for share in shares.into_iter().chain(load.programs.iter().map(|one| one.processor)) {
                prop_assert!((0.0..=1.0).contains(&share), "{share}");
            }
            for step in [1000, 1024] {
                prop_assert!(size(a, step).len() <= 11, "{}", size(a, step));
            }
        }

        #[test]
        fn no_text_breaks_it(text in "(cpu |Mem(Total|Available):|eth0:|[0-9]{1,20}| |\\(|\\)|\n|\\PC){0,40}") {
            let _ = linux_processor(&text);
            let _ = linux_memory(&text);
            let _ = linux_network(&text, |_| true);
            let _ = linux_process(&text);
            let _ = linux_pages(&text);
        }
    }
}
