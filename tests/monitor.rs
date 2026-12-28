//! Tests what the system says about itself, with work that this test does.

use std::{
    net::UdpSocket,
    time::{Duration, Instant},
};

use boomrust::{
    core::monitor::{By, Load},
    platform::monitor::look,
};

#[test]
fn work_is_seen() {
    const WORK: Duration = Duration::from_millis(1500);
    const MEMORY: usize = 200 * 1024 * 1024;
    let cores = std::thread::available_parallelism().unwrap().get();
    let old = look().unwrap();
    // Written to, or the system would not give it out.
    let mut memory = vec![0u8; MEMORY];
    memory.iter_mut().step_by(1024).for_each(|byte| *byte = 1);
    let start = Instant::now();
    let mut count = 0u64;
    while start.elapsed() < WORK {
        count = std::hint::black_box(count + 1);
    }
    let new = look().unwrap();
    let load = Load::between(&old, &new, cores);
    std::hint::black_box(&memory);

    let program = std::env::current_exe().unwrap();
    let name = program.file_stem().unwrap().to_string_lossy();
    let me = load.programs.iter().find(|one| one.name == name);
    let me = me.unwrap_or_else(|| panic!("{name} is not in {:?}", load.programs));
    // One core was busy all the time, unless others needed it too.
    let (most, mine) = (1.0 / cores as f32, me.processor);
    assert!(mine > most * 0.3 && mine < most * 1.2, "{mine} of {most}");
    assert!(
        load.processor > mine * 0.5,
        "{} with {mine}",
        load.processor
    );
    let mine = me.memory as usize;
    assert!(mine > MEMORY / 10 * 9 && mine < MEMORY * 2, "{mine}");
    assert!(load.top(By::Memory, 3).len() == 3);

    for part in [load.memory, load.disk] {
        assert!(part.used > 0 && part.used < part.all, "{part:?}");
        assert!(part.all > 1 << 30, "{part:?}");
    }
    // Nothing leaves the computer here, so it can only be checked that it works.
    let _ = UdpSocket::bind("127.0.0.1:0");
    println!(
        "{} {} {:?} {:?}",
        load.received, load.sent, load.memory, load.disk
    );
    println!("a look takes {:?}", {
        let start = Instant::now();
        look().unwrap();
        start.elapsed()
    });
}
