//! The ports on which programs of this computer wait for others.

use std::net::{IpAddr, Ipv6Addr};

/// A port that is open, and who has it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Open {
    pub port: u16,
    /// The number and the name of the program. `None` if the system does not tell, because it belongs to
    /// somebody else.
    pub process: Option<(u32, String)>,
    /// Whether other computers can reach it, if no firewall is in between.
    pub is_public: bool,
}

/// Whether others can reach a program that listens at this address.
pub fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => !address.is_loopback(),
        IpAddr::V6(address) => match address.to_ipv4_mapped() {
            Some(address) => !address.is_loopback(),
            None => !address.is_loopback(),
        },
    }
}

/// One line for each port and program. Most have the same port open twice, for the old and the new kind of
/// address.
pub fn sorted(mut all: Vec<Open>) -> Vec<Open> {
    all.sort();
    all.dedup_by(|next, first| {
        let is_same = next.port == first.port && next.process == first.process;
        first.is_public |= is_same && next.is_public;
        is_same
    });
    all
}

impl Open {
    /// What a browser opens.
    pub fn address(&self) -> String {
        format!("localhost:{}", self.port)
    }

    pub fn program(&self) -> &str {
        match &self.process {
            Some((_, name)) if !name.is_empty() => name,
            Some(_) => "Unknown program",
            None => "The system or another user",
        }
    }

    /// Whether each word is the beginning of the port, or a part of the name.
    pub fn is_found(&self, words: &str) -> bool {
        let name = self.program().to_lowercase();
        let port = self.port.to_string();
        let is_one = |word: &str| {
            word.is_empty()
                || port.starts_with(word)
                || name.contains(word)
                || ["localhost", "127.0.0.1", "0.0.0.0"].contains(&word)
        };
        words.to_lowercase().split_whitespace().all(|word| {
            // Also what somebody copied from a browser, like http://localhost:3000/start.
            let address = word.split_once("://").map_or(word, |(_, address)| address);
            let address = address.split('/').next().unwrap_or_default();
            let address = address.strip_prefix("[::1]").unwrap_or(address);
            address.split(':').all(is_one)
        })
    }
}

/// A line of `/proc/net/tcp` or `tcp6`: the port, whether it is public, and the number of the socket. `None`
/// for other lines, and for connections.
pub fn read_line(line: &str) -> Option<(u16, bool, u64)> {
    const LISTENS: &str = "0A";
    let mut parts = line.split_ascii_whitespace();
    let (address, port) = parts.nth(1)?.split_once(':')?;
    if parts.nth(1)? != LISTENS {
        return None;
    }
    let socket = parts.nth(5)?.parse().ok()?;
    // Each group of eight is a number the way this processor writes it.
    let group = |at: usize| {
        let digits = address.get(at * 8..at * 8 + 8)?;
        Some(u32::from_str_radix(digits, 16).ok()?.to_ne_bytes())
    };
    let address = match address.len() {
        8 => IpAddr::from(group(0)?),
        32 => {
            let mut all = [0; 16];
            for (at, bytes) in all.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *bytes = group(at)?;
            }
            Ipv6Addr::from(all).into()
        }
        _ => return None,
    };
    let port = u16::from_str_radix(port, 16).ok()?;
    Some((port, is_public(address), socket))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(port: u16, process: Option<(u32, &str)>, is_public: bool) -> Open {
        let process = process.map(|(number, name)| (number, name.into()));
        Open {
            port,
            process,
            is_public,
        }
    }

    #[test]
    fn each_program_has_one_line_for_a_port() {
        let node = Some((7, "node"));
        let all = vec![
            open(8080, node, false),
            open(3000, node, true),
            open(3000, node, false),
            open(3000, Some((8, "node")), false),
            open(22, None, true),
        ];
        let right = [
            open(22, None, true),
            open(3000, node, true),
            open(3000, Some((8, "node")), false),
            open(8080, node, false),
        ];
        assert_eq!(sorted(all), right);
    }

    #[test]
    fn ports_are_found_by_number_and_name() {
        let one = open(3000, Some((7, "Node Helper")), false);
        for words in [
            "",
            "3",
            "3000",
            "node",
            "help 30",
            "localhost:3000",
            " :3000",
            "http://localhost:3000/",
            "https://127.0.0.1:3000/start?a=b:c",
            "http://[::1]:3000",
        ] {
            assert!(one.is_found(words), "{words}");
        }
        for words in [
            "000",
            "30001",
            "nodes",
            "python 3000",
            "http://localhost:80/3000",
        ] {
            assert!(!one.is_found(words), "{words}");
        }
        assert_eq!(one.address(), "localhost:3000");
        assert!(open(1, None, false).is_found("another user"));
        assert_eq!(open(1, Some((1, "")), false).program(), "Unknown program");
    }

    #[test]
    #[cfg(target_endian = "little")]
    fn lines_of_linux_are_read() {
        let line = |address: &str, state: &str| {
            format!(
                "   0: {address} 00000000:0000 {state} 00000000:00000000 00:00000000 00000000  1000        0 41234 1 0 100"
            )
        };
        let read = |address: &str| read_line(&line(address, "0A"));
        assert_eq!(read("0100007F:0BB8"), Some((3000, false, 41234)));
        assert_eq!(read("3500007F:0035"), Some((53, false, 41234)));
        assert_eq!(read("00000000:0016"), Some((22, true, 41234)));
        let six = "000000000000000000000000";
        assert_eq!(
            read(&format!("{six}01000000:1F90")),
            Some((8080, false, 41234))
        );
        assert_eq!(
            read(&format!("{six}00000000:1F90")),
            Some((8080, true, 41234))
        );
        let mapped = "0000000000000000FFFF00000100007F:1F90";
        assert_eq!(read(mapped), Some((8080, false, 41234)));
        assert_eq!(read_line(&line("0100007F:0BB8", "01")), None);
        for bad in [
            "",
            "  sl  local_address rem_address   st",
            "0100007F:",
            "é00007F:0BB8",
            "00:1",
        ] {
            assert_eq!(read_line(bad), None);
            assert_eq!(read(bad), None, "{bad}");
        }
    }

    proptest::proptest! {
        #[test]
        fn any_line_is_fine(line in "[ 0-9A-F:é]{0,120}", words in ".{0,20}") {
            let _ = read_line(&line);
            let _ = open(80, Some((1, &line)), true).is_found(&words);
        }
    }
}
