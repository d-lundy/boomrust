//! The icons, from Lucide (https://lucide.dev, ISC license), unchanged. Their names there are above
//! each one. The few that Lucide does not have are drawn on the same grid. `core::icon` draws them.

use std::{cell::RefCell, collections::HashMap, sync::Arc};

use gpui::{App, Bounds, Canvas, Hsla, Pixels, RenderImage, Window, canvas, prelude::*, px};

use super::{controls::ICON, to_texture};
use crate::core::icon;

macro_rules! icons {
    ($($(#[$about:meta])* $name:ident: $($shape:literal)*;)*) => {
        $($(#[$about])* pub const $name: &str = concat!($($shape),*);)*

        #[cfg(test)]
        pub const ALL: &[(&str, &str)] = &[$((stringify!($name), $name)),*];
    };
}

icons! {
    /// boomrust itself, as in `core/mark.rs`.
    BOOMRUST: r##"<circle cx="12" cy="12" r="2.4" fill="#000"/>"##
        r#"<path d="M12 5.9v1.4M12 16.7v1.4M5.9 12h1.4M16.7 12h1.4"/>"#
        r#"<path d="M3 6.6V3h3.6M17.4 3H21v3.6M21 17.4V21h-3.6M6.6 21H3v-3.6"/>"#;
    /// `house`
    HOUSE: r#"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8"/>"#
        r#"<path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>"#;
    /// `images`
    IMAGES: r#"<path d="m22 11-1.296-1.296a2.4 2.4 0 0 0-3.408 0L11 16"/>"#
        r#"<path d="M4 8a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2"/>"#
        r##"<circle cx="13" cy="7" r="1" fill="#000"/>"##
        r#"<rect x="8" y="2" width="14" height="14" rx="2"/>"#;
    /// `palette`
    PALETTE: r#"<path d="M12 22a1 1 0 0 1 0-20 10 9 0 0 1 10 9 5 5 0 0 1-5 5h-2.25a1.75 1.75 0 0 0-1.4 2.8l.3.4a1.75 1.75 0 0 1-1.4 2.8z"/>"#
        r##"<circle cx="13.5" cy="6.5" r=".5" fill="#000"/>"##
        r##"<circle cx="17.5" cy="10.5" r=".5" fill="#000"/>"##
        r##"<circle cx="6.5" cy="12.5" r=".5" fill="#000"/>"##
        r##"<circle cx="8.5" cy="7.5" r=".5" fill="#000"/>"##;
    /// `files`
    FILES: r#"<path d="M15 2a2 2 0 0 1 1.414.586l4 4A2 2 0 0 1 21 8v7a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z"/>"#
        r#"<path d="M15 2v4a2 2 0 0 0 2 2h4"/>"#
        r#"<path d="M5 7a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h8a2 2 0 0 0 1.732-1"/>"#;
    /// `folder-open`
    FOLDER: r#"<path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2"/>"#;
    /// `play`, filled.
    PLAY: r##"<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z" fill="#000"/>"##;
    /// `scissors`
    SCISSORS: r#"<circle cx="6" cy="6" r="3"/>"#
        r#"<path d="M8.12 8.12 12 12"/>"#
        r#"<path d="M20 4 8.12 15.88"/>"#
        r#"<circle cx="6" cy="18" r="3"/>"#
        r#"<path d="M14.8 14.8 20 20"/>"#;
    /// Between `minus` and `ellipsis`.
    DASHED_LINE: r#"<path d="M3 12h4M10 12h4M17 12h4"/>"#;
    /// Filled, as macOS draws it.
    POINTER: r##"<path d="M6 3v15.6l4.1-3.7 2.5 5.8 2.6-1.2-2.5-5.6H18z" fill="#000"/>"##;
    /// `chevron-down`
    CHEVRON: r#"<path d="m6 9 6 6 6-6"/>"#;
    /// `mouse-pointer-2`
    SELECT: r#"<path d="M13.97 15.76a3 3 0 0 1 1.8-1.8l5.71-2.08a1 1 0 0 0-.1-1.8l-17-7a1 1 0 0 0-1.3 1.3l7 17a1 1 0 0 0 1.86-.04z"/>"#;
    /// `move-up-right`
    ARROW: r#"<path d="M13 5h6v6"/>"#
        r#"<path d="M19 5 5 19"/>"#;
    /// `slash`
    LINE: r#"<path d="M22 2 2 22"/>"#;
    /// `rectangle-horizontal`
    RECTANGLE: r#"<rect x="2" y="5" width="20" height="14" rx="2"/>"#;
    /// `circle`
    ELLIPSE: r#"<circle cx="12" cy="12" r="10"/>"#;
    /// `type`
    TEXT: r#"<path d="M12 4v16"/>"#
        r#"<path d="M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2"/>"#
        r#"<path d="M9 20h6"/>"#;
    /// `pencil`
    PEN: r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>"#
        r#"<path d="m15 5 4 4"/>"#;
    /// `pencil-line`
    DRAW: r#"<path d="M13 21h8"/>"#
        r#"<path d="m15 5 4 4"/>"#
        r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>"#;
    /// `arrow-up-down`
    UP_DOWN: r#"<path d="m21 16-4 4-4-4"/>"#
        r#"<path d="M17 20V4"/>"#
        r#"<path d="m3 8 4-4 4 4"/>"#
        r#"<path d="M7 4v16"/>"#;
    /// `highlighter`
    HIGHLIGHTER: r#"<path d="m9 11-6 6v3h9l3-3"/>"#
        r#"<path d="m22 12-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4"/>"#;
    /// `hash`
    MARKER: r#"<line x1="4" x2="20" y1="9" y2="9"/>"#
        r#"<line x1="4" x2="20" y1="15" y2="15"/>"#
        r#"<line x1="10" x2="8" y1="3" y2="21"/>"#
        r#"<line x1="16" x2="14" y1="3" y2="21"/>"#;
    /// `spotlight`
    SPOTLIGHT: r#"<path d="M15.295 19.562 16 22"/>"#
        r#"<path d="m17 16 3.758 2.098"/>"#
        r#"<path d="m19 12.5 3.026-.598"/>"#
        r#"<path d="M7.61 6.3a3 3 0 0 0-3.92 1.3l-1.38 2.79a3 3 0 0 0 1.3 3.91l6.89 3.597a1 1 0 0 0 1.342-.447l3.106-6.211a1 1 0 0 0-.447-1.341z"/>"#
        r#"<path d="M8 9V2"/>"#;
    /// `eye-off`
    HIDE: r#"<path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49"/>"#
        r#"<path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/>"#
        r#"<path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/>"#
        r#"<path d="m2 2 20 20"/>"#;
    /// `image-plus`
    IMAGE: r#"<path d="M16 5h6"/>"#
        r#"<path d="M19 2v6"/>"#
        r#"<path d="M21 11.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h7.5"/>"#
        r#"<path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/>"#
        r#"<circle cx="9" cy="9" r="2"/>"#;
    /// `crop`
    CROP: r#"<path d="M6 2v14a2 2 0 0 0 2 2h14"/>"#
        r#"<path d="M18 22V8a2 2 0 0 0-2-2H2"/>"#;
    /// `square-square`
    FRAME: r#"<rect x="3" y="3" width="18" height="18" rx="2"/>"#
        r#"<rect x="8" y="8" width="8" height="8" rx="1"/>"#;
    /// `minus`
    SOLID_LINE: r#"<path d="M5 12h14"/>"#;
    /// `ellipsis`
    DOTTED_LINE: r#"<circle cx="12" cy="12" r="1"/>"#
        r#"<circle cx="19" cy="12" r="1"/>"#
        r#"<circle cx="5" cy="12" r="1"/>"#;
    /// `undo-2`
    UNDO: r#"<path d="M9 14 4 9l5-5"/>"#
        r#"<path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11"/>"#;
    /// `redo-2`
    REDO: r#"<path d="m15 14 5-5-5-5"/>"#
        r#"<path d="M20 9H9.5A5.5 5.5 0 0 0 4 14.5 5.5 5.5 0 0 0 9.5 20H13"/>"#;
    /// `circle-question-mark`
    HELP: r#"<circle cx="12" cy="12" r="10"/>"#
        r#"<path d="M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5"/>"#
        r#"<path d="M12 17h.01"/>"#;
    /// `scan-text`
    READ_TEXT: r#"<path d="M3 7V5a2 2 0 0 1 2-2h2"/>"#
        r#"<path d="M17 3h2a2 2 0 0 1 2 2v2"/>"#
        r#"<path d="M21 17v2a2 2 0 0 1-2 2h-2"/>"#
        r#"<path d="M7 21H5a2 2 0 0 1-2-2v-2"/>"#
        r#"<path d="M7 8h8"/>"#
        r#"<path d="M7 12h10"/>"#
        r#"<path d="M7 16h6"/>"#;
    /// `pin`
    PIN: r#"<path d="M12 17v5"/>"#
        r#"<path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#;
    /// `plus`
    PLUS: r#"<path d="M5 12h14"/>"#
        r#"<path d="M12 5v14"/>"#;
    /// `rotate-ccw-square`
    TURN_LEFT: r#"<path d="M20 9V7a2 2 0 0 0-2-2h-6"/>"#
        r#"<path d="m15 2-3 3 3 3"/>"#
        r#"<path d="M20 13v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h2"/>"#;
    /// `rotate-cw-square`
    TURN_RIGHT: r#"<path d="M12 5H6a2 2 0 0 0-2 2v3"/>"#
        r#"<path d="m9 8 3-3-3-3"/>"#
        r#"<path d="M4 14v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2"/>"#;
    /// `carets-to-axis-dashed-horizontal`
    FLIP_DOWN: r#"<path d="M10 12H8"/>"#
        r#"<path d="M16 12h-2"/>"#
        r#"<path d="M22 12h-2"/>"#
        r#"<path d="M4 12H2"/>"#
        r#"<path d="M7.298 20.288A1 1 0 0 0 8 22h8a1 1 0 0 0 .703-1.712l-3.991-3.99a1 1 0 0 0-1.424-.001z"/>"#
        r#"<path d="M7.298 3.712A1 1 0 0 1 8 2h8a1 1 0 0 1 .703 1.712l-3.991 3.99a1 1 0 0 1-1.424.001z"/>"#;
    /// `carets-to-axis-dashed-vertical`
    FLIP_ACROSS: r#"<path d="M12 14v2"/>"#
        r#"<path d="M12 20v2"/>"#
        r#"<path d="M12 2v2"/>"#
        r#"<path d="M12 8v2"/>"#
        r#"<path d="M20.288 16.703A1 1 0 0 0 22 16V8a1 1 0 0 0-1.712-.703l-3.99 3.991a1 1 0 0 0-.001 1.424z"/>"#
        r#"<path d="M3.712 16.703A1 1 0 0 1 2 16V8a1 1 0 0 1 1.712-.703l3.99 3.991a1 1 0 0 1 .001 1.424z"/>"#;
    /// `copy`
    DUPLICATE: r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/>"#
        r#"<path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#;
    /// `bring-to-front`
    FORWARD: r#"<rect x="8" y="8" width="8" height="8" rx="2"/>"#
        r#"<path d="M4 10a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2"/>"#
        r#"<path d="M14 20a2 2 0 0 0 2 2h4a2 2 0 0 0 2-2v-4a2 2 0 0 0-2-2"/>"#;
    /// `send-to-back`
    BACKWARD: r#"<rect x="14" y="14" width="8" height="8" rx="2"/>"#
        r#"<rect x="2" y="2" width="8" height="8" rx="2"/>"#
        r#"<path d="M7 14v1a2 2 0 0 0 2 2h1"/>"#
        r#"<path d="M14 7h1a2 2 0 0 1 2 2v1"/>"#;
    /// `trash`
    DELETE: r#"<path d="M10 11v6"/>"#
        r#"<path d="M14 11v6"/>"#
        r#"<path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/>"#
        r#"<path d="M3 6h18"/>"#
        r#"<path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#;
    /// `ruler-dimension-line`, without the lower line
    RULER: r#"<rect width="20" height="10" x="2" y="7" rx="2"/>"#
        r#"<path d="M6 7v4"/>"#
        r#"<path d="M10 7v3"/>"#
        r#"<path d="M14 7v4"/>"#
        r#"<path d="M18 7v3"/>"#;
    /// `rocket`
    ROCKET: r#"<path d="M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z"/>"#
        r#"<path d="m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z"/>"#
        r#"<path d="M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0"/>"#
        r#"<path d="M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5"/>"#;
    /// `text-quote`
    SNIPPET: r#"<path d="M17 5H3"/>"#
        r#"<path d="M21 12H8"/>"#
        r#"<path d="M21 19H8"/>"#
        r#"<path d="M3 12v7"/>"#;
    /// `activity`
    ACTIVITY: r#"<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>"#;
    /// `app-window`
    PROGRAM: r#"<rect width="20" height="16" x="2" y="4" rx="2"/>"#
        r#"<path d="M10 4v4"/>"#
        r#"<path d="M2 8h20"/>"#
        r#"<path d="M6 4v4"/>"#;
    /// `equal`
    EQUALS: r#"<path d="M5 9h14"/>"# r#"<path d="M5 15h14"/>"#;
    /// `image-down`
    CONVERT: r#"<path d="M10.3 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v10l-3.1-3.1a2 2 0 0 0-2.814.014L6 21"/>"#
        r#"<path d="m14 19 3 3v-5.5"/>"#
        r#"<path d="m17 22 3-3"/>"#
        r#"<circle cx="9" cy="9" r="2"/>"#;
    /// `columns-2`
    SNAP: r#"<rect width="18" height="18" x="3" y="3" rx="2"/>"#
        r#"<path d="M12 3v18"/>"#;
    /// `timer`
    TIMER: r#"<line x1="10" x2="14" y1="2" y2="2"/>"#
        r#"<line x1="12" x2="15" y1="14" y2="11"/>"#
        r#"<circle cx="12" cy="14" r="8"/>"#;
    /// `file-check`
    FILE_CHECK: r#"<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z"/>"#
        r#"<path d="M14 2v5a1 1 0 0 0 1 1h5"/>"#
        r#"<path d="m9 15 2 2 4-4"/>"#;
    /// `key-round`
    KEY: r#"<path d="M2.586 17.414A2 2 0 0 0 2 18.828V21a1 1 0 0 0 1 1h3a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h1"#
        r#"a1 1 0 0 0 1-1v-1a1 1 0 0 1 1-1h.172a2 2 0 0 0 1.414-.586l.814-.814a6.5 6.5 0 1 0-4-4z"/>"#
        r#"<path d="M16.5 7.5h.01"/>"#;
    /// `text-cursor-input`
    RENAME: r#"<path d="M12 20h-1a2 2 0 0 1-2-2 2 2 0 0 1-2 2H6"/>"#
        r#"<path d="M13 8h7a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2h-7"/>"#
        r#"<path d="M5 16H4a2 2 0 0 1-2-2v-4a2 2 0 0 1 2-2h1"/>"#
        r#"<path d="M6 4h1a2 2 0 0 1 2 2 2 2 0 0 1 2-2h1"/>"#
        r#"<path d="M9 6v12"/>"#;
    /// `ethernet-port`
    PORT: r#"<path d="m15 20 3-3h2a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h2l3 3z"/>"#
        r#"<path d="M6 8v1"/>"#
        r#"<path d="M10 8v1"/>"#
        r#"<path d="M14 8v1"/>"#
        r#"<path d="M18 8v1"/>"#;
    /// `case-sensitive`
    LETTERS: r#"<path d="m2 16 4.039-9.69a.5.5 0 0 1 .923 0L11 16"/>"#
        r#"<path d="M22 9v7"/>"#
        r#"<path d="M3.304 13h6.392"/>"#
        r#"<circle cx="18.5" cy="12.5" r="3.5"/>"#;
    /// `scan-text`
    SCAN_TEXT: r#"<path d="M3 7V5a2 2 0 0 1 2-2h2"/>"#
        r#"<path d="M17 3h2a2 2 0 0 1 2 2v2"/>"#
        r#"<path d="M21 17v2a2 2 0 0 1-2 2h-2"/>"#
        r#"<path d="M7 21H5a2 2 0 0 1-2-2v-2"/>"#
        r#"<path d="M7 8h8"/>"#
        r#"<path d="M7 12h10"/>"#
        r#"<path d="M7 16h6"/>"#;
    /// `search`
    SEARCH: r#"<path d="m21 21-4.34-4.34"/>"#
        r#"<circle cx="11" cy="11" r="8"/>"#;
    /// `link`
    LINK: r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>"#
        r#"<path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#;
    /// `qr-code`
    QR_CODE: r#"<rect width="5" height="5" x="3" y="3" rx="1"/>"#
        r#"<rect width="5" height="5" x="16" y="3" rx="1"/>"#
        r#"<rect width="5" height="5" x="3" y="16" rx="1"/>"#
        r#"<path d="M21 16h-3a2 2 0 0 0-2 2v3"/>"#
        r#"<path d="M21 21v.01"/>"#
        r#"<path d="M12 7v3a2 2 0 0 1-2 2H7"/>"#
        r#"<path d="M3 12h.01"/>"#
        r#"<path d="M12 3h.01"/>"#
        r#"<path d="M12 16v.01"/>"#
        r#"<path d="M16 12h1"/>"#
        r#"<path d="M21 12v.01"/>"#
        r#"<path d="M12 21v-1"/>"#;
    /// `clipboard-list`
    CLIPBOARD: r#"<rect width="8" height="4" x="8" y="2" rx="1" ry="1"/>"#
        r#"<path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>"#
        r#"<path d="M12 11h4"/>"#
        r#"<path d="M12 16h4"/>"#
        r#"<path d="M8 11h.01"/>"#
        r#"<path d="M8 16h.01"/>"#;
    /// `coffee`
    COFFEE: r#"<path d="M10 2v2"/>"#
        r#"<path d="M14 2v2"/>"#
        r#"<path d="M16 8a1 1 0 0 1 1 1v8a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1h14a4 4 0 1 1 0 8h-1"/>"#
        r#"<path d="M6 2v2"/>"#;
    /// `pipette`
    PIPETTE: r#"<path d="m12 9-8.414 8.414A2 2 0 0 0 3 18.828v1.344a2 2 0 0 1-.586 1.414A2 2 0 0 1 3.828 21h1.344a2 2 0 0 0 1.414-.586L15 12"/>"#
        r#"<path d="m18 9 .4.4a1 1 0 1 1-3 3l-3.8-3.8a1 1 0 1 1 3-3l.4.4 3.4-3.4a1 1 0 1 1 3 3z"/>"#
        r#"<path d="m2 22 .414-.414"/>"#;
    /// `download`
    SAVE: r#"<path d="M12 15V3"/>"#
        r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>"#
        r#"<path d="m7 10 5 5 5-5"/>"#;
    /// Three lines that go down
    SCROLL: r#"<path d="M4 3h16"/><path d="M4 8h16"/><path d="M12 12v9"/><path d="m8 17 4 4 4-4"/>"#;
    /// `circle-dot`
    RECORD: r#"<circle cx="12" cy="12" r="1"/>"#
        r#"<circle cx="12" cy="12" r="10"/>"#;
    /// `square`
    SQUARE: r#"<rect width="18" height="18" x="3" y="3" rx="2"/>"#;
    /// `x`
    CLOSE: r#"<path d="M18 6 6 18"/>"#
        r#"<path d="m6 6 12 12"/>"#;
    /// `focus`
    CAPTURE: r#"<circle cx="12" cy="12" r="3"/>"#
        r#"<path d="M3 7V5a2 2 0 0 1 2-2h2"/>"#
        r#"<path d="M17 3h2a2 2 0 0 1 2 2v2"/>"#
        r#"<path d="M21 17v2a2 2 0 0 1-2 2h-2"/>"#
        r#"<path d="M7 21H5a2 2 0 0 1-2-2v-2"/>"#;
    /// `layout-grid`
    TOOLS: r#"<rect width="7" height="7" x="3" y="3" rx="1"/>"#
        r#"<rect width="7" height="7" x="14" y="3" rx="1"/>"#
        r#"<rect width="7" height="7" x="14" y="14" rx="1"/>"#
        r#"<rect width="7" height="7" x="3" y="14" rx="1"/>"#;
    /// `keyboard`
    KEYBOARD: r#"<path d="M10 8h.01"/>"#
        r#"<path d="M12 12h.01"/>"#
        r#"<path d="M14 8h.01"/>"#
        r#"<path d="M16 12h.01"/>"#
        r#"<path d="M18 8h.01"/>"#
        r#"<path d="M6 8h.01"/>"#
        r#"<path d="M7 16h10"/>"#
        r#"<path d="M8 12h.01"/>"#
        r#"<rect width="20" height="16" x="2" y="4" rx="2"/>"#;
    /// `sliders-horizontal`
    SLIDERS: r#"<path d="M10 5H3"/>"#
        r#"<path d="M12 19H3"/>"#
        r#"<path d="M14 3v4"/>"#
        r#"<path d="M16 17v4"/>"#
        r#"<path d="M21 12h-9"/>"#
        r#"<path d="M21 19h-5"/>"#
        r#"<path d="M21 5h-7"/>"#
        r#"<path d="M8 10v4"/>"#
        r#"<path d="M8 12H3"/>"#;
    /// `check`
    CHECK: r#"<path d="M20 6 9 17l-5-5"/>"#;
    /// `circle-check`
    DONE: r#"<circle cx="12" cy="12" r="10"/>"#
        r#"<path d="m16 9-5.5 5.5L8 12"/>"#;
    /// `circle-exclamation-point`
    ALERT: r#"<circle cx="12" cy="12" r="10"/>"#
        r#"<line x1="12" x2="12" y1="8" y2="12"/>"#
        r#"<line x1="12" x2="12.01" y1="16" y2="16"/>"#;
}
pub const MINUS: &str = SOLID_LINE;

/// Each size and color is drawn once. There are few.
type Drawn = HashMap<(&'static str, u32, [u8; 4]), Arc<RenderImage>>;

thread_local! {
    static DRAWN: RefCell<Drawn> = RefCell::default();
}

fn drawn(shape: &'static str, side: u32, color: Hsla) -> Arc<RenderImage> {
    let [red, green, blue, alpha] = {
        let color = color.to_rgb();
        [color.r, color.g, color.b, color.a].map(|part| (part * 255.0).round() as u8)
    };
    let draw = || {
        let covered = icon::draw(shape, side).unwrap_or_default();
        debug_assert!(!covered.is_empty(), "{shape}");
        let pixel = |covered: u8| {
            let alpha = u16::from(covered) * u16::from(alpha) / 255;
            [red, green, blue, alpha as u8]
        };
        let mut pixels: Vec<u8> = covered.into_iter().flat_map(pixel).collect();
        pixels.resize(side as usize * side as usize * 4, 0);
        to_texture(side, side, &pixels)
    };
    DRAWN.with_borrow_mut(|all| {
        let known = all.entry((shape, side, [red, green, blue, alpha]));
        known.or_insert_with(draw).clone()
    })
}

pub fn icon(shape: &'static str, color: Hsla) -> Canvas<()> {
    let paint = move |bounds: Bounds<Pixels>, (), window: &mut Window, _: &mut App| {
        let side = (f32::from(bounds.size.width) * window.scale_factor()).round();
        // Nothing here is larger, whatever the scale of the display.
        let side = side.clamp(1.0, 512.0) as u32;
        let image = drawn(shape, side, color);
        let painted = window.paint_image(bounds, bounds, Default::default(), image, 0, false);
        debug_assert!(painted.is_ok());
    };
    canvas(|_, _, _| (), paint).size(px(ICON)).flex_none()
}
