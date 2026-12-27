//! Reads single pictures from a video with what the system has for it, before and after trimming.

use std::{fs::File, path::Path};

use boomrust::{
    core::trim::{Movie, Time},
    platform::video_pictures::Video,
};

const TENTH: Time = 100_000_000;

/// How bright the middle is. Each picture of the sample is brighter than the one before.
fn brightness(video: &mut Video, picture: i64) -> i32 {
    let shown = video.picture(picture * TENTH + 1_000_000).unwrap();
    assert_eq!(shown.size(), (70, 50));
    let [r, g, b, a] = shown.rgba().as_chunks::<4>().0[25 * 70 + 35];
    assert!(r.abs_diff(g) < 4 && g.abs_diff(b) < 4 && a == 255);
    r.into()
}

#[test]
fn each_picture_is_the_right_one() {
    let sample = Path::new("tests/samples/brighter.mp4");
    let mut video = match Video::open(sample, 200) {
        Ok(video) => video,
        Err(reason) => {
            // Linux may have no decoder, and some editions of Windows no videos.
            let is_needed = cfg!(target_os = "macos") || std::env::var_os("CI").is_some();
            assert!(!is_needed, "{reason}");
            println!("skipped, because: {reason}");
            return;
        }
    };
    let all: Vec<i32> = (0..30).map(|at| brightness(&mut video, at)).collect();
    assert!(all.windows(2).all(|two| two[0] + 3 < two[1]), "{all:?}");
    // Back again, and somewhere in the middle.
    for at in [29, 3, 17, 0] {
        assert_eq!(brightness(&mut video, at), all[at as usize]);
    }

    let mut file = File::open(sample).unwrap();
    let movie = Movie::read(&mut file).unwrap();
    assert_eq!(movie.starts(), [0, 10 * TENTH, 20 * TENTH]);
    let folder = tempfile::tempdir().unwrap();
    // Paths can have all kinds of letters.
    let new = folder.path().join("it's \"new\" & schön.mp4");
    let new = if cfg!(windows) {
        folder.path().join("it's new & schön.mp4")
    } else {
        new
    };
    let end = *movie
        .ends()
        .iter()
        .rfind(|end| **end <= 26 * TENTH)
        .unwrap();
    movie
        .write(10 * TENTH, end, &mut file, &mut File::create(&new).unwrap())
        .unwrap();
    let mut video = Video::open(&new, 200).unwrap();
    for at in 0..end / TENTH - 10 {
        assert_eq!(brightness(&mut video, at), all[at as usize + 10], "{at}");
    }
    let small = Video::open(sample, 40).unwrap().picture(0).unwrap();
    assert!(small.size().0 <= 40 && small.size().1 <= 30);
    assert!(
        Video::open(Path::new("Cargo.toml"), 40)
            .and_then(|mut video| video.picture(0))
            .is_err()
    );
}
