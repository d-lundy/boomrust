//! Ends all that runs under a name.

use super::{monitor, ports};

/// One program often runs several times, and is one line in the list. So all of them end. boomrust itself goes
/// on.
pub fn end_all(name: &str, at_once: bool) -> Result<(), String> {
    let me = std::process::id();
    let all = monitor::look()?.processes.into_iter();
    let all: Vec<_> = all
        .filter(|one| one.name == name && one.number != me)
        .collect();
    if all.is_empty() {
        return Err("It is not running any more.".into());
    }
    // One that can't be ended is no reason to leave the others.
    let ends = all
        .iter()
        .map(|one| ports::end_named(one.number, name, at_once));
    let ends: Vec<_> = ends.collect();
    ends.into_iter().collect()
}
