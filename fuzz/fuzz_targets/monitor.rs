//! What Linux says about itself. Whatever it is, the numbers stay in their limits.
#![no_main]

use std::time::{Duration, Instant};

use boomrust_fuzz::core::monitor::{self, Counters, Load, Process};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: ([&str; 2], &str, &str, &str, &str, u8)| {
    let (stat, memory, network, process, pages, cores) = input;
    let start = Instant::now();
    let look = |stat, after| {
        let (busy, all) = monitor::linux_processor(stat)?;
        let (received, sent) = monitor::linux_network(network, |name| name != "lo");
        let (name, time) = monitor::linux_process(process)?;
        Some(Counters {
            time: start + Duration::from_secs(after),
            busy,
            all,
            memory: monitor::linux_memory(memory).unwrap_or_default(),
            disk: Default::default(),
            received,
            sent,
            processes: vec![Process {
                number: 1,
                name: name.into(),
                busy: Duration::from_millis(time),
                memory: monitor::linux_pages(pages).unwrap_or(0),
            }],
        })
    };
    let (Some(old), Some(new)) = (look(stat[0], 0), look(stat[1], 2)) else {
        return;
    };
    let load = Load::between(&old, &new, cores.into());
    for share in [load.processor, load.memory.share(), load.programs[0].processor] {
        assert!((0.0..=1.0).contains(&share));
    }
});
