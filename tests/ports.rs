//! Tests of the real list of open ports, with programs of its own.

use std::{
    io::{BufRead, BufReader, Read},
    net::{Ipv4Addr, Ipv6Addr, TcpListener, TcpStream},
    process::{Command, Stdio},
};

use boomrust::{
    core::ports::Open,
    platform::{ending::end_all, ports},
};

const LISTEN: &str = "listen";

fn main() {
    if std::env::args().nth(1).as_deref() == Some(LISTEN) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        println!("{}", listener.local_addr().unwrap().port());
        // Until the test ends it, or ends itself.
        let _ = std::io::stdin().read(&mut [0]);
        return;
    }
    let find = |port: u16| -> Vec<Open> {
        let all = ports::list().unwrap();
        all.into_iter().filter(|open| open.port == port).collect()
    };
    let me = std::process::id();
    let program = std::env::current_exe().unwrap();
    let name = program.file_stem().unwrap().to_string_lossy().into_owned();
    let port_of = |listener: &TcpListener| listener.local_addr().unwrap().port();

    let private = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let mine = |listener: &TcpListener, is_public| {
        let port = port_of(listener);
        let process = Some((me, name.clone()));
        let right = Open {
            port,
            process,
            is_public,
        };
        assert_eq!(find(port), [right]);
    };
    mine(&private, false);
    if cfg!(windows) {
        // Opening one here would make the firewall ask, above all windows of the next tests. Windows itself
        // always has this one.
        let found = find(135);
        assert!(found.len() == 1 && found[0].is_public, "{found:?}");
    } else {
        mine(
            &TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap(),
            true,
        );
    }
    if let Ok(private) = TcpListener::bind((Ipv6Addr::LOCALHOST, 0)) {
        let found = find(port_of(&private));
        assert!(found.len() == 1 && !found[0].is_public, "{found:?}");
    }
    // A connection is not a port that waits.
    let connection = TcpStream::connect(private.local_addr().unwrap()).unwrap();
    assert!(find(connection.local_addr().unwrap().port()).is_empty());
    let port = port_of(&private);
    drop((private, connection));
    assert!(find(port).is_empty(), "a closed port is gone");
    println!("ok: open ports are found, with their program");

    let start = || {
        let mut command = Command::new(&program);
        let command = command.arg(LISTEN).stdin(Stdio::piped());
        command.stdout(Stdio::piped()).spawn().unwrap()
    };
    let mut child = start();
    let mut line = String::new();
    let mut said = BufReader::new(child.stdout.take().unwrap());
    said.read_line(&mut line).unwrap();
    let open = find(line.trim().parse().unwrap()).remove(0);
    assert_eq!(open.process, Some((child.id(), name.clone())));
    let other = Open {
        port: open.port ^ 1,
        ..open.clone()
    };
    assert!(
        ports::end(&other, false).is_err(),
        "only who has this very port"
    );
    assert!(child.try_wait().unwrap().is_none());
    ports::end(&open, false).unwrap();
    assert!(!child.wait().unwrap().success());
    assert!(ports::end(&open, false).is_err(), "it is already gone");
    println!("ok: a program is ended, and only the right one");

    // All with this name, but not this one.
    for at_once in [false, true] {
        let mut children = [start(), start()];
        for child in &mut children {
            // It has its name as soon as it says something.
            let mut said = BufReader::new(child.stdout.take().unwrap());
            said.read_line(&mut String::new()).unwrap();
        }
        end_all(&name, at_once).unwrap();
        for mut child in children {
            assert!(!child.wait().unwrap().success());
        }
    }
    assert!(end_all("no program has this name", false).is_err());
    println!("ok: a program that runs several times is ended");
}
