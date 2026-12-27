//! Starts the real program to read a picture, as the tray does.

use std::{
    io::Write,
    process::{Command, Stdio},
};

use boomrust::core::{
    message,
    picture::Picture,
    reading::{Found, read_answer},
};

fn ask(order: &str, input: &[u8]) -> (bool, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_boomrust"))
        .arg(order)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stdout).unwrap(),
    )
}

fn sent(picture: &Picture) -> Vec<u8> {
    let mut bytes = Vec::new();
    message::write_picture(&mut bytes, picture).unwrap();
    bytes
}

fn read(picture: &Picture) -> Result<Found, String> {
    let (well, answer) = ask("--read", &sent(picture));
    assert!(well);
    read_answer(&answer).unwrap()
}

#[test]
fn a_process_reads_codes() {
    const SQUARE: usize = 3;
    let text = "https://example.com/a";
    let code = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Low).unwrap();
    let side = (code.size() as usize + 8) * SQUARE;
    let rgba = (0..side * side).flat_map(|n| {
        let at = |place: usize| (place / SQUARE) as i32 - 4;
        let gray = if code.get_module(at(n % side), at(n / side)) {
            0
        } else {
            255
        };
        [gray, gray, gray, 255]
    });
    let picture = Picture::new(side as u32, side as u32, rgba.collect()).unwrap();
    assert_eq!(read(&picture), Ok(Found::Code(text.into())));
}

#[test]
fn a_process_finds_nothing_in_an_empty_picture() {
    let blank = Picture::new(200, 100, vec![255; 80_000]).unwrap();
    // Without an engine for text, it can't know.
    if boomrust::platform::text_problem().is_none() {
        assert_eq!(read(&blank), Ok(Found::Nothing));
    }
}

#[test]
fn without_a_whole_picture_there_is_no_answer() {
    for input in [
        &b""[..],
        b"picture 9 9\nxx",
        b"picture 4000000000 4000000000\n",
        b"\xff\n",
    ] {
        assert_eq!(ask("--read", input), (false, String::new()));
    }
}

/// Random input found this one: the library for QR codes gives up on it.
#[test]
fn a_picture_that_is_too_much_for_codes_still_has_text() {
    const BITS: &[u8] = b"\
        \x1d\x00\x00\x00\x00\x00\x00\x00\xf0\xe7\xd1\x1f\x82\x98\x0a\x42\x97\x5d\x5d\xe8\
        \x42\xa0\x0b\x5d\xc2\x75\x21\x28\xb5\x20\x0b\xa5\xf4\x07\x00\x00\x00\x00\x00\x00\
        \x00\x00\xf0\xe7\xd1\x1f\x82\x98\x0a\x42\x97\x5d\x5d\xe8\x42\xa4\x0b\x5d\xc2\x75\
        \x21\x28\xb5\x20\xfc\x79\x00\x10\xf4\xe2\xa5\xff\xff\x06\xff\x00\x10\xf4\xe2\x19\
        \x6e\x95\xe2\x42\xe0\x0c\x3e\xb8\x8d\x7c\x04\x49\xc0\x49\x19\x41\x6e";
    let (width, height) = (29, BITS.len() * 8 / 29);
    let rgba = (0..width * height).flat_map(|n| {
        let gray = if BITS[n / 8] >> (n % 8) & 1 == 1 {
            0
        } else {
            255
        };
        [gray, gray, gray, 255]
    });
    let picture = Picture::new(width as u32, height as u32, rgba.collect()).unwrap();
    let picture = sent(&picture);
    let (well, answer) = ask("--read", &picture);
    assert_eq!(well, read_answer(&answer).is_some());
    let (well, answer) = ask("--read-text", &picture);
    assert!(well && read_answer(&answer).is_some());
}
