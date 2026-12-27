//! Copied text can be anything. No change breaks, and what goes there and back stays the same.
#![no_main]

use boomrust_fuzz::core::change::TextChange;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    for change in TextChange::ALL {
        let _ = change.apply(text);
    }
    let again = |there: TextChange, back: TextChange| {
        there.apply(text).and_then(|new| back.apply(&new))
    };
    if !text.contains('\0') {
        assert_eq!(again(TextChange::ToLink, TextChange::FromLink).as_deref(), Ok(text));
        if !text.is_empty() {
            assert_eq!(again(TextChange::ToBase64, TextChange::FromBase64).as_deref(), Ok(text));
        }
    }
    if let Ok(short) = TextChange::ShortJson.apply(text) {
        assert_eq!(again(TextChange::Json, TextChange::ShortJson), Ok(short));
    }
});
