//! What Linux says about open ports, and what is typed to find one. No line breaks it.
#![no_main]

use boomrust_fuzz::core::ports::{self, Open};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str)| {
    let (lines, words) = input;
    let found = lines.lines().filter_map(ports::read_line);
    let all: Vec<_> = found
        .map(|(port, is_public, socket)| Open {
            port,
            process: (socket % 3 > 0).then(|| (socket as u32, words.into())),
            is_public,
        })
        .collect();
    let sorted = ports::sorted(all.clone());
    for open in &all {
        let has_it = |one: &Open| {
            one.port == open.port && one.process == open.process && one.is_public >= open.is_public
        };
        assert_eq!(sorted.iter().filter(|one| has_it(one)).count(), 1);
        let _ = open.is_found(words);
        assert!(open.is_found(&open.address()));
    }
});
