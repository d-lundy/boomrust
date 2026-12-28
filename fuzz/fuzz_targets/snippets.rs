//! The file with snippets, and filling one in. No file breaks it, and nothing in it is lost.
#![no_main]

use boomrust_fuzz::core::{
    files::LocalTime,
    snippets::{self, Edit, Snippet},
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str, &str)| {
    let (file, name, text) = input;
    let new = Snippet::new(name, text);
    let now = LocalTime {
        year: 2026,
        month: 1,
        day: 2,
        hour: 3,
        minute: 4,
        second: 5,
    };
    let _ = new.filled(now, Some(file));
    let Ok(old) = snippets::parse(file) else {
        assert!(snippets::apply(file, &Edit::Add(new)).is_err());
        return;
    };
    if let Ok(file) = snippets::apply(file, &Edit::Add(new.clone())) {
        let mut all = snippets::parse(&file).unwrap();
        assert_eq!(all.pop(), Some(new));
        assert_eq!(all, old);
    }
});
