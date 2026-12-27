//! Reads any bytes as a clipboard history, as an encrypted picture, and as the HTML of Windows. Then it
//! copies, pins and removes things at random.
#![no_main]

use boomrust_fuzz::core::{
    clip,
    history::{self, Content, History, Kept, Limits, Search},
    link, message,
    vault::{self, Key, Part},
};
use libfuzzer_sys::fuzz_target;

const MOST_MEMORY: usize = 2 << 20;

fuzz_target!(|input: (&[u8], Vec<(u8, u16, &str)>)| {
    let (bytes, steps) = input;
    if let Some(entries) = history::read(&mut &*bytes) {
        let mut sent = Vec::new();
        history::write(&mut sent, &entries).unwrap();
        assert_eq!(history::read(&mut sent.as_slice()), Some(entries));
    }
    let _ = message::read_history(&mut &*bytes);
    if let Some(key) = Key::read(&mut &*bytes) {
        assert_eq!(
            vault::open(&key, 1, Part::Picture, &bytes[Key::LENGTH..]),
            None
        );
        let sealed = vault::seal(&key, 1, Part::Picture, bytes).unwrap();
        assert_eq!(
            vault::open(&key, 1, Part::Picture, &sealed).as_deref(),
            Some(bytes)
        );
        assert_eq!(vault::open(&key, 2, Part::Picture, &sealed), None);
    }
    let _ = clip::from_windows_html(bytes);
    let sent = clip::to_windows_html(bytes);
    let expected = (!bytes.is_empty()).then_some(bytes);
    assert_eq!(clip::from_windows_html(&sent).as_deref(), expected);

    let limits = Limits {
        entries: 10,
        days: 2,
        disk: 100_000,
    };
    let mut history = History::new(limits, 0);
    let mut now = 0;
    for (step, number, text) in steps {
        now += u64::from(number);
        let id = u64::from(number % 16);
        match step % 8 {
            0..=2 => drop(history.add_text(text, None, now)),
            3 => {
                let id = history.next_id();
                let kept = Kept {
                    width: 1,
                    height: 1,
                    size: u64::from(number),
                    mark: u64::from(step),
                };
                drop(history.add_picture(id, kept, now));
            }
            4 => drop(history.pin(id, true)),
            5 => drop(history.pin(id, false)),
            6 => drop(history.remove(id)),
            _ => drop(history.tidy(now)),
        }
        let entries = history.entries();
        let (mut letters, mut disk) = (0, 0);
        for entry in entries {
            match &entry.content {
                Content::Text(text, _) => letters += text.len(),
                Content::Picture(kept) => disk += kept.size,
            }
        }
        assert!(entries.len() <= 10 && letters <= MOST_MEMORY && disk <= 100_000);
        let search = Search::new(text);
        let _ = entries.iter().filter(|entry| search.finds(entry)).count();
        assert!(history::line(text, 20).chars().count() <= 41, "with spaces");
        for text in [text.to_owned(), format!("https://a.example/?{text}")] {
            if let Some(clean) = link::cleaned(&text) {
                assert!(clean.len() < text.len());
                assert_eq!(link::cleaned(&clean), None);
            }
        }
    }
});
