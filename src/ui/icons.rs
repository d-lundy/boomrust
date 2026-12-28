//! The icons, from Lucide (https://lucide.dev, ISC license), unchanged. Their names there are above
//! each one. The few that Lucide does not have are drawn on the same grid.

use gpui::{Hsla, Svg, prelude::*, px, svg};

use super::controls::ICON;

/// Lines with round ends. GPUI uses only the shape, and fills it with the color of the text.
macro_rules! lines {
    ($($shape:literal)*) => {
        concat!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" "##,
            r##"stroke="#000" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">"##,
            $($shape,)*
            "</svg>"
        )
    };
}

/// boomrust itself, as in `core/mark.rs`.
pub const BOOMRUST: &str = lines!(
    r##"<circle cx="12" cy="12" r="2.4" fill="#000"/>"##
    r#"<path d="M12 5.9v1.4M12 16.7v1.4M5.9 12h1.4M16.7 12h1.4"/>"#
    r#"<path d="M3 6.6V3h3.6M17.4 3H21v3.6M21 17.4V21h-3.6M6.6 21H3v-3.6"/>"#
);
/// Between `minus` and `ellipsis`.
pub const DASHED_LINE: &str = lines!(r#"<path d="M3 12h4M10 12h4M17 12h4"/>"#);
/// Filled, as macOS draws it.
pub const POINTER: &str =
    lines!(r##"<path d="M6 3v15.6l4.1-3.7 2.5 5.8 2.6-1.2-2.5-5.6H18z" fill="#000"/>"##);
/// `chevron-down`
pub const CHEVRON: &str = lines!(r#"<path d="m6 9 6 6 6-6"/>"#);
/// `mouse-pointer-2`
pub const SELECT: &str = lines!(
    r#"<path d="M13.97 15.76a3 3 0 0 1 1.8-1.8l5.71-2.08a1 1 0 0 0-.1-1.8l-17-7a1 1 0 0 0-1.3 1.3l7 17a1 1 0 0 0 1.86-.04z"/>"#
);
/// `move-up-right`
pub const ARROW: &str = lines!(
    r#"<path d="M13 5h6v6"/>"#
    r#"<path d="M19 5 5 19"/>"#
);
/// `slash`
pub const LINE: &str = lines!(r#"<path d="M22 2 2 22"/>"#);
/// `rectangle-horizontal`
pub const RECTANGLE: &str = lines!(r#"<rect x="2" y="5" width="20" height="14" rx="2"/>"#);
/// `circle`
pub const ELLIPSE: &str = lines!(r#"<circle cx="12" cy="12" r="10"/>"#);
/// `type`
pub const TEXT: &str = lines!(
    r#"<path d="M12 4v16"/>"#
    r#"<path d="M4 7V5a1 1 0 0 1 1-1h14a1 1 0 0 1 1 1v2"/>"#
    r#"<path d="M9 20h6"/>"#
);
/// `pencil`
pub const PEN: &str = lines!(
    r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z"/>"#
    r#"<path d="m15 5 4 4"/>"#
);
/// `highlighter`
pub const HIGHLIGHTER: &str = lines!(
    r#"<path d="m9 11-6 6v3h9l3-3"/>"#
    r#"<path d="m22 12-4.6 4.6a2 2 0 0 1-2.8 0l-5.2-5.2a2 2 0 0 1 0-2.8L14 4"/>"#
);
/// `hash`
pub const MARKER: &str = lines!(
    r#"<line x1="4" x2="20" y1="9" y2="9"/>"#
    r#"<line x1="4" x2="20" y1="15" y2="15"/>"#
    r#"<line x1="10" x2="8" y1="3" y2="21"/>"#
    r#"<line x1="16" x2="14" y1="3" y2="21"/>"#
);
/// `spotlight`
pub const SPOTLIGHT: &str = lines!(
    r#"<path d="M15.295 19.562 16 22"/>"#
    r#"<path d="m17 16 3.758 2.098"/>"#
    r#"<path d="m19 12.5 3.026-.598"/>"#
    r#"<path d="M7.61 6.3a3 3 0 0 0-3.92 1.3l-1.38 2.79a3 3 0 0 0 1.3 3.91l6.89 3.597a1 1 0 0 0 1.342-.447l3.106-6.211a1 1 0 0 0-.447-1.341z"/>"#
    r#"<path d="M8 9V2"/>"#
);
/// `eye-off`
pub const HIDE: &str = lines!(
    r#"<path d="M10.733 5.076a10.744 10.744 0 0 1 11.205 6.575 1 1 0 0 1 0 .696 10.8 10.8 0 0 1-1.444 2.49"/>"#
    r#"<path d="M14.084 14.158a3 3 0 0 1-4.242-4.242"/>"#
    r#"<path d="M17.479 17.499a10.75 10.75 0 0 1-15.417-5.151 1 1 0 0 1 0-.696 10.75 10.75 0 0 1 4.446-5.143"/>"#
    r#"<path d="m2 2 20 20"/>"#
);
/// `image-plus`
pub const IMAGE: &str = lines!(
    r#"<path d="M16 5h6"/>"#
    r#"<path d="M19 2v6"/>"#
    r#"<path d="M21 11.5V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h7.5"/>"#
    r#"<path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21"/>"#
    r#"<circle cx="9" cy="9" r="2"/>"#
);
/// `crop`
pub const CROP: &str = lines!(
    r#"<path d="M6 2v14a2 2 0 0 0 2 2h14"/>"#
    r#"<path d="M18 22V8a2 2 0 0 0-2-2H2"/>"#
);
/// `square-square`
pub const FRAME: &str = lines!(
    r#"<rect x="3" y="3" width="18" height="18" rx="2"/>"#
    r#"<rect x="8" y="8" width="8" height="8" rx="1"/>"#
);
/// `minus`
pub const SOLID_LINE: &str = lines!(r#"<path d="M5 12h14"/>"#);
/// `ellipsis`
pub const DOTTED_LINE: &str = lines!(
    r#"<circle cx="12" cy="12" r="1"/>"#
    r#"<circle cx="19" cy="12" r="1"/>"#
    r#"<circle cx="5" cy="12" r="1"/>"#
);
/// `undo-2`
pub const UNDO: &str = lines!(
    r#"<path d="M9 14 4 9l5-5"/>"#
    r#"<path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11"/>"#
);
/// `redo-2`
pub const REDO: &str = lines!(
    r#"<path d="m15 14 5-5-5-5"/>"#
    r#"<path d="M20 9H9.5A5.5 5.5 0 0 0 4 14.5 5.5 5.5 0 0 0 9.5 20H13"/>"#
);
/// `circle-question-mark`
pub const HELP: &str = lines!(
    r#"<circle cx="12" cy="12" r="10"/>"#
    r#"<path d="M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5"/>"#
    r#"<path d="M12 17h.01"/>"#
);
/// `scan-text`
pub const READ_TEXT: &str = lines!(
    r#"<path d="M3 7V5a2 2 0 0 1 2-2h2"/>"#
    r#"<path d="M17 3h2a2 2 0 0 1 2 2v2"/>"#
    r#"<path d="M21 17v2a2 2 0 0 1-2 2h-2"/>"#
    r#"<path d="M7 21H5a2 2 0 0 1-2-2v-2"/>"#
    r#"<path d="M7 8h8"/>"#
    r#"<path d="M7 12h10"/>"#
    r#"<path d="M7 16h6"/>"#
);
/// `pin`
pub const PIN: &str = lines!(
    r#"<path d="M12 17v5"/>"#
    r#"<path d="M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>"#
);
pub const MINUS: &str = SOLID_LINE;
/// `plus`
pub const PLUS: &str = lines!(
    r#"<path d="M5 12h14"/>"#
    r#"<path d="M12 5v14"/>"#
);
/// `rotate-ccw-square`
pub const TURN_LEFT: &str = lines!(
    r#"<path d="M20 9V7a2 2 0 0 0-2-2h-6"/>"#
    r#"<path d="m15 2-3 3 3 3"/>"#
    r#"<path d="M20 13v5a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h2"/>"#
);
/// `rotate-cw-square`
pub const TURN_RIGHT: &str = lines!(
    r#"<path d="M12 5H6a2 2 0 0 0-2 2v3"/>"#
    r#"<path d="m9 8 3-3-3-3"/>"#
    r#"<path d="M4 14v4a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-2"/>"#
);
/// `carets-to-axis-dashed-horizontal`
pub const FLIP_DOWN: &str = lines!(
    r#"<path d="M10 12H8"/>"#
    r#"<path d="M16 12h-2"/>"#
    r#"<path d="M22 12h-2"/>"#
    r#"<path d="M4 12H2"/>"#
    r#"<path d="M7.298 20.288A1 1 0 0 0 8 22h8a1 1 0 0 0 .703-1.712l-3.991-3.99a1 1 0 0 0-1.424-.001z"/>"#
    r#"<path d="M7.298 3.712A1 1 0 0 1 8 2h8a1 1 0 0 1 .703 1.712l-3.991 3.99a1 1 0 0 1-1.424.001z"/>"#
);
/// `carets-to-axis-dashed-vertical`
pub const FLIP_ACROSS: &str = lines!(
    r#"<path d="M12 14v2"/>"#
    r#"<path d="M12 20v2"/>"#
    r#"<path d="M12 2v2"/>"#
    r#"<path d="M12 8v2"/>"#
    r#"<path d="M20.288 16.703A1 1 0 0 0 22 16V8a1 1 0 0 0-1.712-.703l-3.99 3.991a1 1 0 0 0-.001 1.424z"/>"#
    r#"<path d="M3.712 16.703A1 1 0 0 1 2 16V8a1 1 0 0 1 1.712-.703l3.99 3.991a1 1 0 0 1 .001 1.424z"/>"#
);
/// `copy`
pub const DUPLICATE: &str = lines!(
    r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2"/>"#
    r#"<path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>"#
);
/// `bring-to-front`
pub const FORWARD: &str = lines!(
    r#"<rect x="8" y="8" width="8" height="8" rx="2"/>"#
    r#"<path d="M4 10a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2"/>"#
    r#"<path d="M14 20a2 2 0 0 0 2 2h4a2 2 0 0 0 2-2v-4a2 2 0 0 0-2-2"/>"#
);
/// `send-to-back`
pub const BACKWARD: &str = lines!(
    r#"<rect x="14" y="14" width="8" height="8" rx="2"/>"#
    r#"<rect x="2" y="2" width="8" height="8" rx="2"/>"#
    r#"<path d="M7 14v1a2 2 0 0 0 2 2h1"/>"#
    r#"<path d="M14 7h1a2 2 0 0 1 2 2v1"/>"#
);
/// `trash`
pub const DELETE: &str = lines!(
    r#"<path d="M10 11v6"/>"#
    r#"<path d="M14 11v6"/>"#
    r#"<path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/>"#
    r#"<path d="M3 6h18"/>"#
    r#"<path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>"#
);
/// `ruler-dimension-line`, without the lower line
pub const RULER: &str = lines!(
    r#"<rect width="20" height="10" x="2" y="7" rx="2"/>"#
    r#"<path d="M6 7v4"/>"#
    r#"<path d="M10 7v3"/>"#
    r#"<path d="M14 7v4"/>"#
    r#"<path d="M18 7v3"/>"#
);
/// `rocket`
pub const ROCKET: &str = lines!(
    r#"<path d="M4.5 16.5c-1.5 1.26-2 5-2 5s3.74-.5 5-2c.71-.84.7-2.13-.09-2.91a2.18 2.18 0 0 0-2.91-.09z"/>"#
    r#"<path d="m12 15-3-3a22 22 0 0 1 2-3.95A12.88 12.88 0 0 1 22 2c0 2.72-.78 7.5-6 11a22.35 22.35 0 0 1-4 2z"/>"#
    r#"<path d="M9 12H4s.55-3.03 2-4c1.62-1.08 5 0 5 0"/>"#
    r#"<path d="M12 15v5s3.03-.55 4-2c1.08-1.62 0-5 0-5"/>"#
);
/// `text-quote`
pub const SNIPPET: &str = lines!(
    r#"<path d="M17 5H3"/>"#
    r#"<path d="M21 12H8"/>"#
    r#"<path d="M21 19H8"/>"#
    r#"<path d="M3 12v7"/>"#
);
/// `activity`
pub const ACTIVITY: &str = r#"<path d="M22 12h-2.48a2 2 0 0 0-1.93 1.46l-2.35 8.36a.25.25 0 0 1-.48 0L9.24 2.18a.25.25 0 0 0-.48 0l-2.35 8.36A2 2 0 0 1 4.49 12H2"/>"#;
/// `app-window`
pub const PROGRAM: &str = lines!(
    r#"<rect width="20" height="16" x="2" y="4" rx="2"/>"#
    r#"<path d="M10 4v4"/>"#
    r#"<path d="M2 8h20"/>"#
    r#"<path d="M6 4v4"/>"#
);
/// `equal`
pub const EQUALS: &str = lines!(r#"<path d="M5 9h14"/>"# r#"<path d="M5 15h14"/>"#);
/// `image-down`
pub const CONVERT: &str = lines!(
    r#"<path d="M10.3 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v10l-3.1-3.1a2 2 0 0 0-2.814.014L6 21"/>"#
    r#"<path d="m14 19 3 3v-5.5"/>"#
    r#"<path d="m17 22 3-3"/>"#
    r#"<circle cx="9" cy="9" r="2"/>"#
);
/// `ethernet-port`
pub const PORT: &str = lines!(
    r#"<path d="m15 20 3-3h2a2 2 0 0 0 2-2V6a2 2 0 0 0-2-2H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h2l3 3z"/>"#
    r#"<path d="M6 8v1"/>"#
    r#"<path d="M10 8v1"/>"#
    r#"<path d="M14 8v1"/>"#
    r#"<path d="M18 8v1"/>"#
);
/// `case-sensitive`
pub const LETTERS: &str = lines!(
    r#"<path d="m2 16 4.039-9.69a.5.5 0 0 1 .923 0L11 16"/>"#
    r#"<path d="M22 9v7"/>"#
    r#"<path d="M3.304 13h6.392"/>"#
    r#"<circle cx="18.5" cy="12.5" r="3.5"/>"#
);
/// `scan-text`
pub const SCAN_TEXT: &str = lines!(
    r#"<path d="M3 7V5a2 2 0 0 1 2-2h2"/>"#
    r#"<path d="M17 3h2a2 2 0 0 1 2 2v2"/>"#
    r#"<path d="M21 17v2a2 2 0 0 1-2 2h-2"/>"#
    r#"<path d="M7 21H5a2 2 0 0 1-2-2v-2"/>"#
    r#"<path d="M7 8h8"/>"#
    r#"<path d="M7 12h10"/>"#
    r#"<path d="M7 16h6"/>"#
);
/// `search`
pub const SEARCH: &str = lines!(
    r#"<path d="m21 21-4.34-4.34"/>"#
    r#"<circle cx="11" cy="11" r="8"/>"#
);
/// `link`
pub const LINK: &str = lines!(
    r#"<path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71"/>"#
    r#"<path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71"/>"#
);
/// `qr-code`
pub const QR_CODE: &str = lines!(
    r#"<rect width="5" height="5" x="3" y="3" rx="1"/>"#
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
    r#"<path d="M12 21v-1"/>"#
);
/// `clipboard-list`
pub const CLIPBOARD: &str = lines!(
    r#"<rect width="8" height="4" x="8" y="2" rx="1" ry="1"/>"#
    r#"<path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2"/>"#
    r#"<path d="M12 11h4"/>"#
    r#"<path d="M12 16h4"/>"#
    r#"<path d="M8 11h.01"/>"#
    r#"<path d="M8 16h.01"/>"#
);
/// `coffee`
pub const COFFEE: &str = lines!(
    r#"<path d="M10 2v2"/>"#
    r#"<path d="M14 2v2"/>"#
    r#"<path d="M16 8a1 1 0 0 1 1 1v8a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4V9a1 1 0 0 1 1-1h14a4 4 0 1 1 0 8h-1"/>"#
    r#"<path d="M6 2v2"/>"#
);
/// `pipette`
pub const PIPETTE: &str = lines!(
    r#"<path d="m12 9-8.414 8.414A2 2 0 0 0 3 18.828v1.344a2 2 0 0 1-.586 1.414A2 2 0 0 1 3.828 21h1.344a2 2 0 0 0 1.414-.586L15 12"/>"#
    r#"<path d="m18 9 .4.4a1 1 0 1 1-3 3l-3.8-3.8a1 1 0 1 1 3-3l.4.4 3.4-3.4a1 1 0 1 1 3 3z"/>"#
    r#"<path d="m2 22 .414-.414"/>"#
);
/// `download`
pub const SAVE: &str = lines!(
    r#"<path d="M12 15V3"/>"#
    r#"<path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>"#
    r#"<path d="m7 10 5 5 5-5"/>"#
);
/// `circle-dot`
pub const SCROLL: &str = lines!(
    r#"<path d="M4 3h16"/><path d="M4 8h16"/><path d="M12 12v9"/><path d="m8 17 4 4 4-4"/>"#
);

pub const RECORD: &str = lines!(
    r#"<circle cx="12" cy="12" r="1"/>"#
    r#"<circle cx="12" cy="12" r="10"/>"#
);
/// `square`
pub const SQUARE: &str = lines!(r#"<rect width="18" height="18" x="3" y="3" rx="2"/>"#);
/// `x`
pub const CLOSE: &str = lines!(
    r#"<path d="M18 6 6 18"/>"#
    r#"<path d="m6 6 12 12"/>"#
);
/// `focus`
pub const CAPTURE: &str = lines!(
    r#"<circle cx="12" cy="12" r="3"/>"#
    r#"<path d="M3 7V5a2 2 0 0 1 2-2h2"/>"#
    r#"<path d="M17 3h2a2 2 0 0 1 2 2v2"/>"#
    r#"<path d="M21 17v2a2 2 0 0 1-2 2h-2"/>"#
    r#"<path d="M7 21H5a2 2 0 0 1-2-2v-2"/>"#
);
/// `layout-grid`
pub const TOOLS: &str = lines!(
    r#"<rect width="7" height="7" x="3" y="3" rx="1"/>"#
    r#"<rect width="7" height="7" x="14" y="3" rx="1"/>"#
    r#"<rect width="7" height="7" x="14" y="14" rx="1"/>"#
    r#"<rect width="7" height="7" x="3" y="14" rx="1"/>"#
);
/// `keyboard`
pub const KEYBOARD: &str = lines!(
    r#"<path d="M10 8h.01"/>"#
    r#"<path d="M12 12h.01"/>"#
    r#"<path d="M14 8h.01"/>"#
    r#"<path d="M16 12h.01"/>"#
    r#"<path d="M18 8h.01"/>"#
    r#"<path d="M6 8h.01"/>"#
    r#"<path d="M7 16h10"/>"#
    r#"<path d="M8 12h.01"/>"#
    r#"<rect width="20" height="16" x="2" y="4" rx="2"/>"#
);
/// `sliders-horizontal`
pub const SLIDERS: &str = lines!(
    r#"<path d="M10 5H3"/>"#
    r#"<path d="M12 19H3"/>"#
    r#"<path d="M14 3v4"/>"#
    r#"<path d="M16 17v4"/>"#
    r#"<path d="M21 12h-9"/>"#
    r#"<path d="M21 19h-5"/>"#
    r#"<path d="M21 5h-7"/>"#
    r#"<path d="M8 10v4"/>"#
    r#"<path d="M8 12H3"/>"#
);
/// `check`
pub const CHECK: &str = lines!(r#"<path d="M20 6 9 17l-5-5"/>"#);
/// `circle-check`
pub const DONE: &str = lines!(
    r#"<circle cx="12" cy="12" r="10"/>"#
    r#"<path d="m16 9-5.5 5.5L8 12"/>"#
);
/// `circle-exclamation-point`
pub const ALERT: &str = lines!(
    r#"<circle cx="12" cy="12" r="10"/>"#
    r#"<line x1="12" x2="12" y1="8" y2="12"/>"#
    r#"<line x1="12" x2="12.01" y1="16" y2="16"/>"#
);

pub fn icon(shape: &'static str, color: Hsla) -> Svg {
    svg()
        .data(shape.as_bytes())
        .size(px(ICON))
        .flex_none()
        .text_color(color)
}
