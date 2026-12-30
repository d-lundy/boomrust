//! Everything that needs no window and no system call, apart from files and
//! `curl` for updates. Tested and fuzzed on its own.

pub mod awake;
pub mod calculator;
pub mod change;
pub mod checksum;
pub mod clip;
pub mod color;
pub mod command;
pub mod compare;
pub mod convert;
pub mod dates;
pub mod design;
pub mod desktop_entry;
pub mod document;
pub mod drawing;
pub mod files;
pub mod frame;
pub mod geometry;
pub mod gif;
pub mod history;
pub mod icon;
pub mod last_areas;
pub mod link;
pub mod mark;
pub mod message;
pub mod monitor;
pub mod moving;
pub mod parts;
pub mod password;
pub mod picture;
pub mod ports;
pub mod qr;
pub mod reading;
pub mod recording;
pub mod rename;
pub mod render;
pub mod request;
pub mod ruler;
pub mod scroll;
pub mod search;
pub mod selection;
pub mod settings;
pub mod shortcut;
pub mod snippets;
pub mod style;
pub mod text_edit;
pub mod tiles;
pub mod timer;
pub mod trim;
pub mod units;
pub mod update;
pub mod vault;
pub mod view;
pub mod words;

#[cfg(test)]
mod tests;
