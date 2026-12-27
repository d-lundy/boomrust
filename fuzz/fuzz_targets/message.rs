//! Reads any bytes as what the menu bar and the windows send each other.
#![no_main]

use std::io::Cursor;

use boomrust_fuzz::core::{
    last_areas::LastAreas,
    message::{self, FromWindow, ToWindow},
    request::Request,
};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    if let Ok(Some(picture)) = message::read_picture(&mut Cursor::new(bytes)) {
        let mut sent = Vec::new();
        message::write_picture(&mut sent, &picture).unwrap();
        assert_eq!(
            message::read_picture(&mut sent.as_slice()),
            Ok(Some(picture))
        );
    }
    let mut input = Cursor::new(bytes);
    while let Some(line) = message::read_line(&mut input) {
        if let Some(request) = Request::from_line(&line) {
            assert_eq!(Request::from_line(&request.to_line()), Some(request));
        }
        let areas = LastAreas::parse(&line);
        assert_eq!(LastAreas::parse(&areas.to_text()), areas);
        if let Some(news) = FromWindow::from_line(&line) {
            assert_eq!(FromWindow::from_line(&news.to_line()), Some(news));
        }
        if let Some(news) = ToWindow::from_line(&line) {
            assert_eq!(ToWindow::from_line(&news.to_line()), Some(news));
        }
    }
});
