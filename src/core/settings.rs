//! The settings file: TOML that the user may also edit by hand.
//!
//! Saving changes one value and leaves comments, order and unknown entries alone.

use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, Item, Table, value};

use super::{
    awake::Clock,
    color::ColorFormat,
    document::{Color, Font},
    files::{self, Format},
    history::Limits,
    moving::{self, Moved},
    shortcut::{Purpose, Shortcut, Then},
    snap::Place,
    snippets::SnippetFile,
    style::{Dash, HIGHLIGHT, Heads, MOST_CORNERS, OPACITIES, Part, Style},
};

const MAX_BYTES: u64 = 1024 * 1024;
/// The settings from before others were loaded.
pub const BEFORE: &str = "settings-before.toml";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Pen,
    Highlighter,
    Arrow,
    Rectangle,
    Text,
    Hide,
    Ellipse,
    Marker,
    Spotlight,
    Line,
}

impl Tool {
    pub const ALL: [Self; 10] = [
        Self::Pen,
        Self::Highlighter,
        Self::Arrow,
        Self::Rectangle,
        Self::Text,
        Self::Hide,
        Self::Ellipse,
        Self::Marker,
        Self::Spotlight,
        Self::Line,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Pen => "pen",
            Self::Highlighter => "highlighter",
            Self::Arrow => "arrow",
            Self::Rectangle => "rectangle",
            Self::Text => "text",
            Self::Hide => "hide",
            Self::Ellipse => "ellipse",
            Self::Marker => "marker",
            Self::Spotlight => "spotlight",
            Self::Line => "line",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolStyle {
    pub color: Color,
    pub size: f32,
    pub style: Style,
}

const LONGEST_FONT: usize = 200;
pub const SIZES: std::ops::RangeInclusive<f32> = 1.0..=400.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub shortcut: Shortcut,
    /// Shortcuts that copy or save at once.
    pub copy_shortcut: Option<Shortcut>,
    pub save_shortcut: Option<Shortcut>,
    pub record_shortcut: Option<Shortcut>,
    pub color_shortcut: Option<Shortcut>,
    pub text_shortcut: Option<Shortcut>,
    pub history_shortcut: Option<Shortcut>,
    pub change_shortcut: Option<Shortcut>,
    pub ports_shortcut: Option<Shortcut>,
    pub convert_shortcut: Option<Shortcut>,
    pub ruler_shortcut: Option<Shortcut>,
    pub search_shortcut: Option<Shortcut>,
    pub snippets_shortcut: Option<Shortcut>,
    pub monitor_shortcut: Option<Shortcut>,
    pub draw_shortcut: Option<Shortcut>,
    /// One for each `Place`.
    pub snap_shortcuts: [Option<Shortcut>; Place::COUNT],
    /// What the main shortcut does with a selection.
    pub then: Then,
    /// Seconds to wait after a shortcut.
    pub delay: u32,
    pub highlight_windows: bool,
    pub magnifier: bool,
    /// Whether pictures show the mouse pointer.
    pub pointer: bool,
    /// Whether the capture screen's buttons are icons.
    pub icon_buttons: bool,
    /// Whether to say "Copied" and "Saved".
    pub confirmations: bool,
    pub sounds: bool,
    pub dock_icon: bool,
    /// Whether to write times and sizes to a file, to look for problems.
    pub log: bool,
    /// Whether to look for a newer version once a day. The only thing that uses the network.
    pub updates: bool,
    /// Whether recordings have the computer's sound, and the microphone.
    pub record_sound: bool,
    pub record_microphone: bool,
    /// Whether they show the mouse pointer, and wait for three seconds before they start.
    pub record_pointer: bool,
    pub record_later: bool,
    /// The tools that are on.
    pub screenshots: bool,
    /// Keeps the last captures until boomrust quits.
    pub recent_captures: bool,
    /// The main window lists the files that were saved.
    pub list_captures: bool,
    pub scrolling: bool,
    pub recording: bool,
    pub color_picker: bool,
    /// How the color picker writes a color.
    pub color_format: ColorFormat,
    pub copy_text: bool,
    pub change_text: bool,
    pub port_finder: bool,
    pub convert_pictures: bool,
    pub screen_ruler: bool,
    /// Whether the ruler counts as apps and web pages do, not every pixel of a sharp display.
    pub ruler_points: bool,
    pub quick_search: bool,
    pub text_snippets: bool,
    pub system_monitor: bool,
    pub draw_on_screen: bool,
    pub snap_windows: bool,
    pub password_maker: bool,
    pub rename_files: bool,
    pub timer: bool,
    pub keep_awake: bool,
    /// Lets the display turn off while the computer is kept awake.
    pub display_sleeps: bool,
    /// The time of day that the menu offers for that.
    pub awake_until: Clock,
    pub clipboard_history: bool,
    /// How much of it is kept.
    pub history_entries: u32,
    pub history_days: u32,
    /// In megabytes, for pictures.
    pub history_disk: u32,
    /// Keeps it after boomrust quits.
    pub save_history: bool,
    /// Takes tracking out of links that are copied from it.
    pub clean_links: bool,
    /// The user's own shell command, which runs after each copy or save.
    pub command: Option<String>,
    /// Where to save. `None` asks every time.
    pub folder: Option<PathBuf>,
    /// Where the last file went that boomrust asked about.
    pub last_folder: Option<PathBuf>,
    pub format: Format,
    pub jpeg_quality: u8,
    /// The tool that the editor starts with.
    pub last_tool: Tool,
    /// For the text tool.
    pub font: Font,
    tools: [ToolStyle; 10],
}

impl Default for Settings {
    fn default() -> Self {
        let style = |color, size| ToolStyle {
            color,
            size,
            style: Style::default(),
        };
        const RED: Color = [255, 59, 48];
        Self {
            shortcut: Shortcut::default(),
            copy_shortcut: None,
            save_shortcut: None,
            record_shortcut: None,
            color_shortcut: None,
            text_shortcut: None,
            history_shortcut: None,
            change_shortcut: None,
            ports_shortcut: None,
            convert_shortcut: None,
            ruler_shortcut: None,
            search_shortcut: None,
            snippets_shortcut: None,
            monitor_shortcut: None,
            draw_shortcut: None,
            snap_shortcuts: [None; Place::COUNT],
            then: Then::Choose,
            delay: 0,
            highlight_windows: true,
            magnifier: true,
            pointer: false,
            icon_buttons: false,
            confirmations: true,
            sounds: false,
            dock_icon: false,
            log: false,
            updates: false,
            record_sound: false,
            record_microphone: false,
            record_pointer: true,
            record_later: false,
            screenshots: true,
            recent_captures: false,
            list_captures: true,
            scrolling: false,
            recording: true,
            color_picker: false,
            color_format: ColorFormat::Hex,
            copy_text: false,
            change_text: false,
            port_finder: false,
            convert_pictures: false,
            screen_ruler: false,
            ruler_points: false,
            quick_search: false,
            text_snippets: false,
            system_monitor: false,
            draw_on_screen: false,
            snap_windows: false,
            password_maker: false,
            rename_files: false,
            timer: false,
            keep_awake: false,
            display_sleeps: false,
            awake_until: Clock::default(),
            clipboard_history: false,
            history_entries: 200,
            history_days: 7,
            history_disk: 200,
            save_history: false,
            clean_links: false,
            command: None,
            folder: None,
            last_folder: None,
            format: Format::Png,
            jpeg_quality: 90,
            last_tool: Tool::Arrow,
            font: Font::default(),
            tools: [
                style(RED, 4.0),
                ToolStyle {
                    style: Style {
                        opacity: HIGHLIGHT,
                        ..Style::default()
                    },
                    ..style([255, 204, 0], 24.0)
                },
                style(RED, 4.0),
                style(RED, 4.0),
                style(RED, 24.0),
                style([0, 0, 0], 8.0),
                style(RED, 4.0),
                style(RED, 36.0),
                style(RED, 4.0),
                ToolStyle {
                    style: Style {
                        heads: Heads::None,
                        ..Style::default()
                    },
                    ..style(RED, 4.0)
                },
            ],
        }
    }
}

/// One change to save.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// `None` turns a shortcut off. The first one is always on.
    Shortcut(Purpose, Option<Shortcut>),
    Then(Then),
    Delay(u32),
    Switch(Switch, bool),
    Amount(Amount, u32),
    Command(Option<String>),
    Folder(Option<PathBuf>),
    LastFolder(PathBuf),
    Format(Format),
    JpegQuality(u8),
    Color(Tool, Color),
    Size(Tool, f32),
    Style(Tool, Part),
    LastTool(Tool),
    ColorFormat(ColorFormat),
    AwakeUntil(Clock),
    Font(Font),
}

/// How much the clipboard history keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Amount {
    Entries,
    Days,
    /// In megabytes.
    Disk,
}

impl Amount {
    const ALL: [Self; 3] = [Self::Entries, Self::Days, Self::Disk];

    /// The key in the file, and what the user may write there.
    fn place(self) -> (&'static str, std::ops::RangeInclusive<u32>) {
        match self {
            Self::Entries => ("entries", 10..=1000),
            Self::Days => ("days", 1..=365),
            Self::Disk => ("picture_megabytes", 10..=5000),
        }
    }
}

/// Everything that is on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switch {
    HighlightWindows,
    Magnifier,
    Pointer,
    IconButtons,
    Confirmations,
    Sounds,
    DockIcon,
    Log,
    Updates,
    RecordSound,
    RecordMicrophone,
    RecordPointer,
    RecordLater,
    DisplaySleeps,
    SaveHistory,
    CleanLinks,
    RecentCaptures,
    ListCaptures,
    /// The capture screen can also follow a page while the user scrolls.
    Scrolling,
    /// These are whole tools. While one is off, nothing of it runs.
    Screenshots,
    Recording,
    ColorPicker,
    CopyText,
    PasswordMaker,
    RenameFiles,
    Timer,
    KeepAwake,
    ClipboardHistory,
    ChangeText,
    PortFinder,
    ConvertPictures,
    ScreenRuler,
    RulerPoints,
    QuickSearch,
    TextSnippets,
    SystemMonitor,
    DrawOnScreen,
    SnapWindows,
}

impl Switch {
    /// The tools, in the order in which the user sees them: by name, so that none comes first for being
    /// more important.
    pub const TOOLS: [Self; 18] = [
        Self::ChangeText,
        Self::ClipboardHistory,
        Self::ColorPicker,
        Self::ConvertPictures,
        Self::CopyText,
        Self::DrawOnScreen,
        Self::KeepAwake,
        Self::PasswordMaker,
        Self::PortFinder,
        Self::QuickSearch,
        Self::Recording,
        Self::RenameFiles,
        Self::ScreenRuler,
        Self::Screenshots,
        Self::SnapWindows,
        Self::SystemMonitor,
        Self::TextSnippets,
        Self::Timer,
    ];

    pub const ALL: [Self; 38] = [
        Self::HighlightWindows,
        Self::Magnifier,
        Self::Pointer,
        Self::IconButtons,
        Self::Confirmations,
        Self::Sounds,
        Self::DockIcon,
        Self::Log,
        Self::Updates,
        Self::RecordSound,
        Self::RecordMicrophone,
        Self::RecordPointer,
        Self::RecordLater,
        Self::Screenshots,
        Self::Recording,
        Self::ColorPicker,
        Self::CopyText,
        Self::PasswordMaker,
        Self::RenameFiles,
        Self::Timer,
        Self::KeepAwake,
        Self::DisplaySleeps,
        Self::ClipboardHistory,
        Self::SaveHistory,
        Self::CleanLinks,
        Self::RecentCaptures,
        Self::ListCaptures,
        Self::Scrolling,
        Self::ChangeText,
        Self::PortFinder,
        Self::ConvertPictures,
        Self::ScreenRuler,
        Self::RulerPoints,
        Self::QuickSearch,
        Self::TextSnippets,
        Self::SystemMonitor,
        Self::DrawOnScreen,
        Self::SnapWindows,
    ];

    /// What the user reads. Only the tools have a name.
    pub fn tool_name(self) -> &'static str {
        match self {
            Self::Screenshots => "Screenshots",
            Self::Recording => "Recording",
            Self::ColorPicker => "Color Picker",
            Self::CopyText => "Copy Text",
            Self::PasswordMaker => "Password Maker",
            Self::RenameFiles => "Rename Files",
            Self::Timer => "Timer",
            Self::KeepAwake => "Keep Awake",
            Self::ClipboardHistory => "Clipboard History",
            Self::ChangeText => "Change Text",
            Self::PortFinder => "Port Finder",
            Self::ConvertPictures => "Convert Pictures",
            Self::ScreenRuler => "Screen Ruler",
            Self::QuickSearch => "Quick Search",
            Self::TextSnippets => "Text Snippets",
            Self::SystemMonitor => "System Monitor",
            Self::DrawOnScreen => "Draw on Screen",
            Self::SnapWindows => "Snap Windows",
            _ => "",
        }
    }

    /// Table and key in the file.
    fn place(self) -> (&'static str, &'static str) {
        match self {
            Self::HighlightWindows => ("", "highlight_windows"),
            Self::Magnifier => ("", "magnifier"),
            Self::Pointer => ("", "pointer"),
            Self::IconButtons => ("", "icon_buttons"),
            Self::Confirmations => ("", "confirmations"),
            Self::Sounds => ("", "sounds"),
            Self::DockIcon => ("", "dock_icon"),
            Self::Log => ("", "log"),
            Self::Updates => ("", "updates"),
            Self::RecordSound => ("record", "sound"),
            Self::RecordMicrophone => ("record", "microphone"),
            Self::RecordPointer => ("record", "pointer"),
            Self::RecordLater => ("record", "later"),
            // `tools` was taken by the ones of the editor.
            Self::Screenshots => ("toolbox", "screenshots"),
            Self::Recording => ("toolbox", "recording"),
            Self::ColorPicker => ("toolbox", "color_picker"),
            Self::CopyText => ("toolbox", "copy_text"),
            Self::ChangeText => ("toolbox", "change_text"),
            Self::PortFinder => ("toolbox", "port_finder"),
            Self::ConvertPictures => ("toolbox", "convert_pictures"),
            Self::ScreenRuler => ("toolbox", "screen_ruler"),
            Self::RulerPoints => ("ruler", "points"),
            Self::QuickSearch => ("toolbox", "quick_search"),
            Self::TextSnippets => ("toolbox", "text_snippets"),
            Self::SystemMonitor => ("toolbox", "system_monitor"),
            Self::DrawOnScreen => ("toolbox", "draw_on_screen"),
            Self::SnapWindows => ("toolbox", "snap_windows"),
            Self::PasswordMaker => ("toolbox", "password_maker"),
            Self::RenameFiles => ("toolbox", "rename_files"),
            Self::Timer => ("toolbox", "timer"),
            Self::KeepAwake => ("toolbox", "keep_awake"),
            Self::DisplaySleeps => ("awake", "display_sleeps"),
            Self::ClipboardHistory => ("toolbox", "clipboard_history"),
            Self::SaveHistory => ("history", "save"),
            Self::CleanLinks => ("history", "clean_links"),
            Self::RecentCaptures => ("", "recent_captures"),
            Self::ListCaptures => ("", "list_captures"),
            Self::Scrolling => ("", "scrolling_captures"),
        }
    }
}

/// Which tools are on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tools {
    pub screenshots: bool,
    /// Not a tool of its own, but it has a place in the menu.
    pub recent_captures: bool,
    /// The main window lists the files that were saved.
    pub list_captures: bool,
    pub recording: bool,
    pub color_picker: bool,
    pub copy_text: bool,
    pub password_maker: bool,
    pub rename_files: bool,
    pub timer: bool,
    pub keep_awake: bool,
    pub clipboard_history: bool,
    pub change_text: bool,
    pub port_finder: bool,
    pub convert_pictures: bool,
    pub screen_ruler: bool,
    pub quick_search: bool,
    pub text_snippets: bool,
    pub system_monitor: bool,
    pub draw_on_screen: bool,
    pub snap_windows: bool,
}

impl Tools {
    pub fn any(self) -> bool {
        self.have_shortcuts()
            || self.keep_awake
            || self.rename_files
            || self.password_maker
            || self.timer
    }

    /// Whether one is on that has a line in the menu.
    pub fn have_lines(self) -> bool {
        Self {
            snap_windows: false,
            ..self
        }
        .any()
    }

    pub fn have_shortcuts(self) -> bool {
        self.use_screen()
            || self.clipboard_history
            || self.change_text
            || self.port_finder
            || self.convert_pictures
            || self.quick_search
            || self.text_snippets
            || self.system_monitor
            || self.draw_on_screen
            || self.snap_windows
    }

    /// Whether one is on that looks at the screen.
    pub fn use_screen(self) -> bool {
        self.saves() || self.color_picker || self.copy_text || self.screen_ruler
    }

    /// Whether one is on that saves files.
    pub fn saves(self) -> bool {
        self.screenshots || self.recording
    }
}

/// In seconds.
pub const LONGEST_DELAY: u32 = 60;

pub(super) const SHORTCUT_KEYS: [&str; Purpose::COUNT] = [
    "shortcut",
    "copy_shortcut",
    "save_shortcut",
    "record_shortcut",
    "color_shortcut",
    "text_shortcut",
    "history_shortcut",
    "change_shortcut",
    "ports_shortcut",
    "convert_shortcut",
    "ruler_shortcut",
    "search_shortcut",
    "snippets_shortcut",
    "monitor_shortcut",
    "draw_shortcut",
    "snap_left_shortcut",
    "snap_right_shortcut",
    "snap_top_shortcut",
    "snap_bottom_shortcut",
    "snap_top_left_shortcut",
    "snap_top_right_shortcut",
    "snap_bottom_left_shortcut",
    "snap_bottom_right_shortcut",
    "snap_full_shortcut",
    "snap_center_shortcut",
    "snap_back_shortcut",
];

impl Settings {
    pub fn is_on(&self, switch: Switch) -> bool {
        match switch {
            Switch::HighlightWindows => self.highlight_windows,
            Switch::Magnifier => self.magnifier,
            Switch::Pointer => self.pointer,
            Switch::IconButtons => self.icon_buttons,
            Switch::Confirmations => self.confirmations,
            Switch::Sounds => self.sounds,
            Switch::DockIcon => self.dock_icon,
            Switch::Log => self.log,
            Switch::Updates => self.updates,
            Switch::RecordSound => self.record_sound,
            Switch::RecordMicrophone => self.record_microphone,
            Switch::RecordPointer => self.record_pointer,
            Switch::RecordLater => self.record_later,
            Switch::Screenshots => self.screenshots,
            Switch::Recording => self.recording,
            Switch::ColorPicker => self.color_picker,
            Switch::CopyText => self.copy_text,
            Switch::ChangeText => self.change_text,
            Switch::PortFinder => self.port_finder,
            Switch::ConvertPictures => self.convert_pictures,
            Switch::ScreenRuler => self.screen_ruler,
            Switch::RulerPoints => self.ruler_points,
            Switch::QuickSearch => self.quick_search,
            Switch::TextSnippets => self.text_snippets,
            Switch::SystemMonitor => self.system_monitor,
            Switch::DrawOnScreen => self.draw_on_screen,
            Switch::SnapWindows => self.snap_windows,
            Switch::PasswordMaker => self.password_maker,
            Switch::RenameFiles => self.rename_files,
            Switch::Timer => self.timer,
            Switch::KeepAwake => self.keep_awake,
            Switch::DisplaySleeps => self.display_sleeps,
            Switch::ClipboardHistory => self.clipboard_history,
            Switch::SaveHistory => self.save_history,
            Switch::CleanLinks => self.clean_links,
            Switch::RecentCaptures => self.recent_captures,
            Switch::ListCaptures => self.list_captures,
            Switch::Scrolling => self.scrolling,
        }
    }

    fn switch(&mut self, switch: Switch) -> &mut bool {
        match switch {
            Switch::HighlightWindows => &mut self.highlight_windows,
            Switch::Magnifier => &mut self.magnifier,
            Switch::Pointer => &mut self.pointer,
            Switch::IconButtons => &mut self.icon_buttons,
            Switch::Confirmations => &mut self.confirmations,
            Switch::Sounds => &mut self.sounds,
            Switch::DockIcon => &mut self.dock_icon,
            Switch::Log => &mut self.log,
            Switch::Updates => &mut self.updates,
            Switch::RecordSound => &mut self.record_sound,
            Switch::RecordMicrophone => &mut self.record_microphone,
            Switch::RecordPointer => &mut self.record_pointer,
            Switch::RecordLater => &mut self.record_later,
            Switch::Screenshots => &mut self.screenshots,
            Switch::Recording => &mut self.recording,
            Switch::ColorPicker => &mut self.color_picker,
            Switch::CopyText => &mut self.copy_text,
            Switch::ChangeText => &mut self.change_text,
            Switch::PortFinder => &mut self.port_finder,
            Switch::ConvertPictures => &mut self.convert_pictures,
            Switch::ScreenRuler => &mut self.screen_ruler,
            Switch::RulerPoints => &mut self.ruler_points,
            Switch::QuickSearch => &mut self.quick_search,
            Switch::TextSnippets => &mut self.text_snippets,
            Switch::SystemMonitor => &mut self.system_monitor,
            Switch::DrawOnScreen => &mut self.draw_on_screen,
            Switch::SnapWindows => &mut self.snap_windows,
            Switch::PasswordMaker => &mut self.password_maker,
            Switch::RenameFiles => &mut self.rename_files,
            Switch::Timer => &mut self.timer,
            Switch::KeepAwake => &mut self.keep_awake,
            Switch::DisplaySleeps => &mut self.display_sleeps,
            Switch::ClipboardHistory => &mut self.clipboard_history,
            Switch::SaveHistory => &mut self.save_history,
            Switch::CleanLinks => &mut self.clean_links,
            Switch::RecentCaptures => &mut self.recent_captures,
            Switch::ListCaptures => &mut self.list_captures,
            Switch::Scrolling => &mut self.scrolling,
        }
    }

    pub fn amount(&self, amount: Amount) -> u32 {
        match amount {
            Amount::Entries => self.history_entries,
            Amount::Days => self.history_days,
            Amount::Disk => self.history_disk,
        }
    }

    fn amount_mut(&mut self, amount: Amount) -> &mut u32 {
        match amount {
            Amount::Entries => &mut self.history_entries,
            Amount::Days => &mut self.history_days,
            Amount::Disk => &mut self.history_disk,
        }
    }

    pub fn history_limits(&self) -> Limits {
        Limits {
            entries: self.history_entries as usize,
            days: self.history_days,
            disk: u64::from(self.history_disk) * 1024 * 1024,
        }
    }

    pub fn shortcut_for(&self, purpose: Purpose) -> Option<Shortcut> {
        match purpose {
            Purpose::Choose => Some(self.shortcut),
            Purpose::Copy => self.copy_shortcut,
            Purpose::Save => self.save_shortcut,
            Purpose::Record => self.record_shortcut,
            Purpose::Color => self.color_shortcut,
            Purpose::Text => self.text_shortcut,
            Purpose::History => self.history_shortcut,
            Purpose::Change => self.change_shortcut,
            Purpose::Ports => self.ports_shortcut,
            Purpose::Convert => self.convert_shortcut,
            Purpose::Ruler => self.ruler_shortcut,
            Purpose::Search => self.search_shortcut,
            Purpose::Snippets => self.snippets_shortcut,
            Purpose::Monitor => self.monitor_shortcut,
            Purpose::Draw => self.draw_shortcut,
            _ => purpose
                .place()
                .and_then(|place| self.snap_shortcuts[place as usize]),
        }
    }

    /// The same, but only if its tool is on.
    pub fn active_shortcut(&self, purpose: Purpose) -> Option<Shortcut> {
        self.shortcut_for(purpose)
            .filter(|_| self.is_on(purpose.tool()))
    }

    /// What happens with a selection after this shortcut. `None` if nothing is selected.
    pub fn then_for(&self, purpose: Purpose) -> Option<Then> {
        Some(match purpose {
            Purpose::Choose => self.then,
            Purpose::Copy => Then::Copy,
            Purpose::Save => Then::Save,
            Purpose::Record => Then::Record,
            Purpose::Color => Then::Color,
            Purpose::Text => Then::Text,
            Purpose::Ruler => Then::Measure,
            _ => return None,
        })
    }

    /// How long to wait after this shortcut, in seconds. The delay is for pictures of open menus.
    pub fn delay_for(&self, purpose: Purpose) -> u32 {
        match purpose {
            Purpose::Choose | Purpose::Copy | Purpose::Save => self.delay,
            _ => 0,
        }
    }

    pub fn tools(&self) -> Tools {
        Tools {
            screenshots: self.screenshots,
            recent_captures: self.screenshots && self.recent_captures,
            list_captures: (self.screenshots || self.recording) && self.list_captures,
            recording: self.recording,
            color_picker: self.color_picker,
            copy_text: self.copy_text,
            password_maker: self.password_maker,
            rename_files: self.rename_files,
            timer: self.timer,
            keep_awake: self.keep_awake,
            clipboard_history: self.clipboard_history,
            change_text: self.change_text,
            port_finder: self.port_finder,
            convert_pictures: self.convert_pictures,
            screen_ruler: self.screen_ruler,
            quick_search: self.quick_search,
            text_snippets: self.text_snippets,
            system_monitor: self.system_monitor,
            draw_on_screen: self.draw_on_screen,
            snap_windows: self.snap_windows,
        }
    }

    /// How many pixels the ruler counts as one on a display with this scale.
    pub fn ruler_scale(&self, display: f64) -> f64 {
        if self.ruler_points { display } else { 1.0 }
    }

    /// How a copied color is written. Without the color picker, nobody can see or change its setting.
    pub fn copies_colors_as(&self) -> ColorFormat {
        if self.color_picker {
            self.color_format
        } else {
            ColorFormat::Hex
        }
    }

    pub fn tool(&self, tool: Tool) -> ToolStyle {
        self.tools[tool as usize]
    }

    pub fn apply(&mut self, change: &Change) {
        match change {
            Change::Shortcut(Purpose::Choose, shortcut) => {
                self.shortcut = shortcut.unwrap_or(self.shortcut);
            }
            Change::Shortcut(Purpose::Copy, shortcut) => self.copy_shortcut = *shortcut,
            Change::Shortcut(Purpose::Save, shortcut) => self.save_shortcut = *shortcut,
            Change::Shortcut(Purpose::Record, shortcut) => self.record_shortcut = *shortcut,
            Change::Shortcut(Purpose::Color, shortcut) => self.color_shortcut = *shortcut,
            Change::Shortcut(Purpose::Text, shortcut) => self.text_shortcut = *shortcut,
            Change::Shortcut(Purpose::History, shortcut) => self.history_shortcut = *shortcut,
            Change::Shortcut(Purpose::Change, shortcut) => self.change_shortcut = *shortcut,
            Change::Shortcut(Purpose::Ports, shortcut) => self.ports_shortcut = *shortcut,
            Change::Shortcut(Purpose::Convert, shortcut) => self.convert_shortcut = *shortcut,
            Change::Shortcut(Purpose::Ruler, shortcut) => self.ruler_shortcut = *shortcut,
            Change::Shortcut(Purpose::Search, shortcut) => self.search_shortcut = *shortcut,
            Change::Shortcut(Purpose::Snippets, shortcut) => self.snippets_shortcut = *shortcut,
            Change::Shortcut(Purpose::Monitor, shortcut) => self.monitor_shortcut = *shortcut,
            Change::Shortcut(Purpose::Draw, shortcut) => self.draw_shortcut = *shortcut,
            Change::Shortcut(purpose, shortcut) => {
                if let Some(place) = purpose.place() {
                    self.snap_shortcuts[place as usize] = *shortcut;
                }
            }
            Change::Then(then) => self.then = *then,
            Change::Delay(seconds) => self.delay = *seconds,
            Change::Amount(amount, new) => *self.amount_mut(*amount) = *new,
            Change::Switch(switch, on) => *self.switch(*switch) = *on,
            Change::Command(command) => self.command = command.clone(),
            Change::Folder(folder) => self.folder = folder.clone(),
            Change::LastFolder(folder) => self.last_folder = Some(folder.clone()),
            Change::Format(format) => self.format = *format,
            Change::JpegQuality(quality) => self.jpeg_quality = *quality,
            Change::Color(tool, color) => self.tools[*tool as usize].color = *color,
            Change::LastTool(tool) => self.last_tool = *tool,
            Change::ColorFormat(format) => self.color_format = *format,
            Change::AwakeUntil(clock) => self.awake_until = *clock,
            Change::Font(font) => self.font = font.clone(),
            Change::Size(tool, size) => self.tools[*tool as usize].size = *size,
            Change::Style(tool, part) => self.tools[*tool as usize].style.set(*part),
        }
    }

    /// Reads settings. A bad value keeps its default and is named in the second part.
    /// An error means the file is not valid TOML.
    pub fn parse(text: &str) -> Result<(Self, Vec<String>), String> {
        let document: DocumentMut = text
            .parse()
            .map_err(|error: toml_edit::TomlError| error.to_string())?;
        let mut settings = Self::default();
        let mut reader = Reader {
            root: document.as_table(),
            bad: Vec::new(),
        };
        reader.read(
            "shortcut",
            "",
            |item| item.as_str()?.parse().ok(),
            &mut settings.shortcut,
        );
        for (key, into) in [
            (SHORTCUT_KEYS[1], &mut settings.copy_shortcut),
            (SHORTCUT_KEYS[2], &mut settings.save_shortcut),
            (SHORTCUT_KEYS[3], &mut settings.record_shortcut),
            (SHORTCUT_KEYS[4], &mut settings.color_shortcut),
            (SHORTCUT_KEYS[5], &mut settings.text_shortcut),
            (SHORTCUT_KEYS[6], &mut settings.history_shortcut),
            (SHORTCUT_KEYS[7], &mut settings.change_shortcut),
            (SHORTCUT_KEYS[8], &mut settings.ports_shortcut),
            (SHORTCUT_KEYS[9], &mut settings.convert_shortcut),
            (SHORTCUT_KEYS[10], &mut settings.ruler_shortcut),
            (SHORTCUT_KEYS[11], &mut settings.search_shortcut),
            (SHORTCUT_KEYS[12], &mut settings.snippets_shortcut),
            (SHORTCUT_KEYS[13], &mut settings.monitor_shortcut),
            (SHORTCUT_KEYS[14], &mut settings.draw_shortcut),
        ]
        .into_iter()
        .chain(
            SHORTCUT_KEYS[15..]
                .iter()
                .copied()
                .zip(&mut settings.snap_shortcuts),
        ) {
            let get = |item: &Item| match item.as_str()? {
                "" => Some(None),
                shortcut => shortcut.parse().ok().map(Some),
            };
            reader.read(key, "", get, into);
        }
        reader.read(
            "after_selecting",
            "",
            |item| {
                let name = item.as_str()?;
                Then::ALL.into_iter().find(|then| then.key() == name)
            },
            &mut settings.then,
        );
        reader.read(
            "delay",
            "",
            |item| {
                let seconds = u32::try_from(item.as_integer()?).ok()?;
                (seconds <= LONGEST_DELAY).then_some(seconds)
            },
            &mut settings.delay,
        );
        for amount in Amount::ALL {
            let (key, allowed) = amount.place();
            reader.read(
                key,
                "history",
                |item| {
                    let amount = u32::try_from(item.as_integer()?).ok()?;
                    Some(amount).filter(|amount| allowed.contains(amount))
                },
                settings.amount_mut(amount),
            );
        }
        for switch in Switch::ALL {
            let (table, key) = switch.place();
            reader.read(key, table, Item::as_bool, settings.switch(switch));
        }
        reader.read(
            "command",
            "",
            |item| {
                let command = item.as_str()?;
                Some((!command.trim().is_empty()).then(|| command.into()))
            },
            &mut settings.command,
        );
        reader.read(
            "folder",
            "save",
            |item| match item.as_str()? {
                "" => Some(None),
                folder => Path::new(folder).is_absolute().then(|| Some(folder.into())),
            },
            &mut settings.folder,
        );
        reader.read(
            "last_folder",
            "save",
            |item| match item.as_str()? {
                "" => Some(None),
                folder => Path::new(folder).is_absolute().then(|| Some(folder.into())),
            },
            &mut settings.last_folder,
        );
        reader.read(
            "format",
            "save",
            |item| Format::from_extension(item.as_str()?),
            &mut settings.format,
        );
        reader.read(
            "jpeg_quality",
            "save",
            |item| {
                u8::try_from(item.as_integer()?)
                    .ok()
                    .filter(|quality| (1..=100).contains(quality))
            },
            &mut settings.jpeg_quality,
        );
        reader.read(
            "format",
            "color_picker",
            |item| ColorFormat::from_key(item.as_str()?),
            &mut settings.color_format,
        );
        reader.read(
            "until",
            "awake",
            |item| item.as_str()?.parse().ok(),
            &mut settings.awake_until,
        );
        reader.read(
            "last_tool",
            "",
            |item| {
                let name = item.as_str()?;
                Tool::ALL.into_iter().find(|tool| tool.key() == name)
            },
            &mut settings.last_tool,
        );
        let text = format!("tools.{}", Tool::Text.key());
        reader.read(
            "font",
            &text,
            |item| {
                let name = item.as_str().filter(|name| name.len() <= LONGEST_FONT)?;
                Some((!name.is_empty()).then(|| name.into()))
            },
            &mut settings.font.family,
        );
        for (key, into) in [
            ("bold", &mut settings.font.is_bold),
            ("italic", &mut settings.font.is_italic),
        ] {
            reader.read(key, &text, Item::as_bool, into);
        }
        for tool in Tool::ALL {
            let style = &mut settings.tools[tool as usize];
            let table = format!("tools.{}", tool.key());
            reader.read(
                "color",
                &table,
                |item| color(item.as_str()?),
                &mut style.color,
            );
            reader.read(
                "size",
                &table,
                |item| {
                    let size = item
                        .as_float()
                        .or_else(|| item.as_integer().map(|size| size as f64))?;
                    Some(size as f32).filter(|size| SIZES.contains(size))
                },
                &mut style.size,
            );
            let looks = &mut style.style;
            reader.read(
                "opacity",
                &table,
                |item| {
                    let opacity = u8::try_from(item.as_integer()?).ok()?;
                    Some(opacity).filter(|opacity| OPACITIES.contains(opacity))
                },
                &mut looks.opacity,
            );
            reader.read(
                "line",
                &table,
                |item| {
                    let name = item.as_str()?;
                    Dash::ALL.into_iter().find(|dash| dash.key() == name)
                },
                &mut looks.dash,
            );
            reader.read("filled", &table, Item::as_bool, &mut looks.is_filled);
            reader.read("open_tip", &table, Item::as_bool, &mut looks.is_open);
            reader.read(
                "corners",
                &table,
                |item| {
                    let corners = u16::try_from(item.as_integer()?).ok()?;
                    Some(corners).filter(|corners| *corners <= MOST_CORNERS)
                },
                &mut looks.corners,
            );
            let mut has_both = looks.heads == Heads::Both;
            reader.read("both_ends", &table, Item::as_bool, &mut has_both);
            looks.set(Part::Both(has_both));
        }
        Ok((settings, reader.bad))
    }
}

struct Reader<'a> {
    root: &'a Table,
    bad: Vec<String>,
}

impl Reader<'_> {
    /// Reads `key` from a table such as `tools.pen`, or from the top if `table` is empty.
    fn read<T>(&mut self, key: &str, table: &str, get: impl Fn(&Item) -> Option<T>, into: &mut T) {
        let mut at = Some(self.root as &dyn toml_edit::TableLike);
        for part in table.split('.').filter(|part| !part.is_empty()) {
            at = at
                .and_then(|table| table.get(part))
                .and_then(Item::as_table_like);
        }
        let Some(item) = at.and_then(|table| table.get(key)) else {
            return;
        };
        match get(item) {
            Some(value) => *into = value,
            None if table.is_empty() => self.bad.push(key.into()),
            None => self.bad.push(format!("{table}.{key}")),
        }
    }
}

pub fn color(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
    Some([channel(0)?, channel(2)?, channel(4)?])
}

pub fn color_text([r, g, b]: Color) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Changes one value in the text of a settings file.
pub fn edit(text: &str, change: &Change) -> Result<String, String> {
    let mut document: DocumentMut = text
        .parse()
        .map_err(|error: toml_edit::TomlError| error.to_string())?;
    let root = document.as_table_mut();
    match change {
        Change::Shortcut(Purpose::Choose, None) => return Err("One shortcut has to stay.".into()),
        Change::Shortcut(purpose, shortcut) => {
            let shortcut = shortcut.map(|shortcut| shortcut.to_string());
            let key = SHORTCUT_KEYS[*purpose as usize];
            set(root, &[], key, value(shortcut.unwrap_or_default()))
        }
        Change::Then(then) => set(root, &[], "after_selecting", value(then.key())),
        Change::Delay(seconds) => set(root, &[], "delay", value(i64::from(*seconds))),
        Change::Switch(switch, on) => {
            let (table, key) = switch.place();
            let tables = [table];
            let tables = if table.is_empty() { &[][..] } else { &tables };
            set(root, tables, key, value(*on))
        }
        Change::Amount(amount, new) => {
            set(root, &["history"], amount.place().0, value(i64::from(*new)))
        }
        Change::Command(command) => set(
            root,
            &[],
            "command",
            value(command.clone().unwrap_or_default()),
        ),
        Change::LastFolder(folder) => {
            let folder = folder
                .to_str()
                .ok_or("This folder's name can't be saved.")?;
            set(root, &["save"], "last_folder", value(folder))
        }
        Change::Folder(folder) => {
            let folder = folder
                .as_deref()
                .map(|folder| folder.to_str().ok_or("This folder's name can't be saved."));
            let folder = folder.transpose()?.unwrap_or_default();
            set(root, &["save"], "folder", value(folder))
        }
        Change::Format(format) => set(root, &["save"], "format", value(format.extension())),
        Change::JpegQuality(quality) => {
            set(root, &["save"], "jpeg_quality", value(i64::from(*quality)))
        }
        Change::LastTool(tool) => set(root, &[], "last_tool", value(tool.key())),
        Change::ColorFormat(format) => set(root, &["color_picker"], "format", value(format.key())),
        Change::AwakeUntil(clock) => set(root, &["awake"], "until", value(clock.to_string())),
        Change::Font(font) => {
            let table = ["tools", Tool::Text.key()];
            set(
                root,
                &table,
                "font",
                value(font.family.as_deref().unwrap_or_default()),
            )?;
            set(root, &table, "bold", value(font.is_bold))?;
            set(root, &table, "italic", value(font.is_italic))
        }
        Change::Color(tool, color) => {
            let table = ["tools", tool.key()];
            set(root, &table, "color", value(color_text(*color)))
        }
        Change::Style(tool, part) => {
            let table = ["tools", tool.key()];
            let (key, new) = match part {
                Part::Opacity(opacity) => ("opacity", value(i64::from(*opacity))),
                Part::Dash(dash) => ("line", value(dash.key())),
                Part::Filled(on) => ("filled", value(*on)),
                Part::Corners(corners) => ("corners", value(i64::from(*corners))),
                Part::Both(on) => ("both_ends", value(*on)),
                Part::Open(on) => ("open_tip", value(*on)),
            };
            set(root, &table, key, new)
        }
        Change::Size(tool, size) => {
            let table = ["tools", tool.key()];
            set(root, &table, "size", value(f64::from(*size)))
        }
    }?;
    Ok(document.to_string())
}

fn set(root: &mut Table, tables: &[&str], key: &str, mut new: Item) -> Result<(), String> {
    let mut table: &mut dyn toml_edit::TableLike = root;
    for name in tables {
        let next = table.entry(name).or_insert_with(|| {
            let mut table = Table::new();
            table.set_implicit(true);
            Item::Table(table)
        });
        // The user wrote something else under this name. Do not throw it away.
        table = next
            .as_table_like_mut()
            .ok_or_else(|| format!("“{name}” in the settings file is not a table."))?;
    }
    // Keep a comment that follows the old value.
    if let (Some(old), Some(new)) = (table.get(key).and_then(Item::as_value), new.as_value_mut()) {
        *new.decor_mut() = old.decor().clone();
    }
    if let Some(old) = table.get_mut(key) {
        *old = new;
    } else {
        table.insert(key, new);
    }
    Ok(())
}

/// The settings file on disk.
#[derive(Clone, Debug)]
pub struct SettingsFile {
    path: PathBuf,
}

/// What came out of the file, and what the user should know about it.
#[derive(Debug, Default)]
pub struct Loaded {
    pub settings: Settings,
    pub problem: Option<String>,
    /// Nobody knows whether the user wants a clipboard history, and wants to keep it.
    pub history_is_unclear: bool,
}

impl SettingsFile {
    /// Remembers what the user picked in the save dialog, for the next time. It is only a
    /// convenience, so a failure is not worth a message.
    pub fn remember_choice(&self, path: &Path, settings: &Settings) {
        let folder = path.parent().map(Path::to_owned);
        if let Some(folder) = folder.filter(|folder| settings.last_folder.as_ref() != Some(folder))
        {
            let _ = self.save(&Change::LastFolder(folder));
        }
        // With a folder of its own, the format belongs to that.
        if settings.folder.is_none()
            && let Some(format) = Format::of_path(path)
            && format != settings.format
        {
            let _ = self.save(&Change::Format(format));
        }
    }

    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn exists(&self) -> bool {
        self.path.exists()
    }

    fn read(&self) -> Result<String, String> {
        files::read_text(&self.path, MAX_BYTES)
    }

    pub fn load(&self) -> Loaded {
        match self.read().and_then(|text| Settings::parse(&text)) {
            Ok((settings, bad)) => Loaded {
                settings,
                history_is_unclear: [
                    Switch::ClipboardHistory,
                    Switch::SaveHistory,
                    Switch::RecentCaptures,
                ]
                .map(|switch| switch.place())
                .iter()
                .any(|(table, key)| {
                    bad.contains(&format!("{table}.{key}").trim_start_matches('.').to_owned())
                }),
                problem: (!bad.is_empty()).then(|| {
                    format!(
                        "These settings have a value boomrust can't use, so it uses the default: {}.",
                        bad.join(", ")
                    )
                }),
            },
            Err(reason) => Loaded {
                settings: Settings::default(),
                history_is_unclear: true,
                problem: Some(format!(
                    "The settings file can't be read, so boomrust uses the defaults and leaves the file as it is.\n\n{reason}"
                )),
            },
        }
    }

    /// Creates the file if there is none. It stays empty, so that a value in it is always one
    /// the user chose, and new defaults reach everyone else.
    pub fn create(&self) -> Result<(), String> {
        self.rewrite(|old| Ok(old.into()))
    }

    /// For somebody new: every area is there, except for what this computer can't do. Nothing listens to what is
    /// copied before the user says so, and nothing looks for updates.
    pub fn begin(&self, can: impl Fn(Switch) -> bool) -> Result<(), String> {
        let tools = Switch::TOOLS.into_iter();
        let on = tools.filter(|tool| *tool != Switch::ClipboardHistory && can(*tool));
        let changes: Vec<_> = on.map(|tool| Change::Switch(tool, true)).collect();
        self.save_all(&changes)
    }

    /// Saves them with the snippets in a file for another computer.
    pub fn export(&self, to: &Path) -> Result<(), String> {
        let snippets = SnippetFile::beside(&self.path).load()?;
        let text = moving::write(&self.read()?, &snippets, std::env::consts::OS)?;
        files::replace(to, text.as_bytes())
    }

    /// Uses what another computer saved. The old settings stay next to the new ones.
    pub fn import(&self, moved: &Moved) -> Result<(), String> {
        // Before anything is changed, all of it has to fit.
        moved.settings_over(&self.read()?, std::env::consts::OS)?;
        SnippetFile::beside(&self.path).add(&moved.snippets)?;
        self.rewrite(|old| {
            let new = moved.settings_over(old, std::env::consts::OS)?;
            files::replace(&self.path.with_file_name(BEFORE), old.as_bytes())?;
            Ok(new)
        })
    }

    /// Saves one change. A file that is not valid TOML is never written to.
    pub fn save(&self, change: &Change) -> Result<(), String> {
        self.save_all(std::slice::from_ref(change))
    }

    /// Saves all of them, or none.
    pub fn save_all(&self, changes: &[Change]) -> Result<(), String> {
        self.rewrite(|old| {
            let mut changes = changes.iter();
            changes.try_fold(old.to_owned(), |text, change| edit(&text, change))
        })
    }

    fn rewrite(&self, edit: impl FnOnce(&str) -> Result<String, String>) -> Result<(), String> {
        files::rewrite(&self.path, MAX_BYTES, edit)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use proptest::prelude::*;

    use super::*;

    fn parts() -> impl Strategy<Value = Part> {
        prop_oneof![
            OPACITIES.prop_map(Part::Opacity),
            prop::sample::select(Dash::ALL.to_vec()).prop_map(Part::Dash),
            any::<bool>().prop_map(Part::Filled),
            (0..=MOST_CORNERS).prop_map(Part::Corners),
            any::<bool>().prop_map(Part::Both),
            any::<bool>().prop_map(Part::Open),
        ]
    }

    /// A path that this system takes as a full one.
    fn full(path: String) -> PathBuf {
        if cfg!(windows) {
            format!("C:{path}").into()
        } else {
            path.into()
        }
    }

    fn changes() -> impl Strategy<Value = Change> {
        prop_oneof![
            Just(Change::Shortcut(
                Purpose::Choose,
                "ctrl+alt+f5".parse().ok()
            )),
            (1..Purpose::COUNT, any::<bool>()).prop_map(|(purpose, on)| {
                let shortcut = on.then(|| "cmd+shift+c".parse().unwrap());
                Change::Shortcut(Purpose::ALL[purpose], shortcut)
            }),
            prop::sample::select(Then::ALL.to_vec()).prop_map(Change::Then),
            (0..=LONGEST_DELAY).prop_map(Change::Delay),
            "/[a-z ]{0,9}".prop_map(|folder| Change::LastFolder(full(folder))),
            (prop::sample::select(Switch::ALL.to_vec()), any::<bool>())
                .prop_map(|(switch, on)| Change::Switch(switch, on)),
            prop::option::of("[a-z][a-z \"$'\\\\#\n]{0,20}").prop_map(Change::Command),
            prop::option::of("/[a-zA-Z0-9 \"'\\\\#=é]{1,20}")
                .prop_map(|folder| Change::Folder(folder.map(full))),
            prop::sample::select(Format::ALL.to_vec()).prop_map(Change::Format),
            (1u8..=100).prop_map(Change::JpegQuality),
            prop::sample::select(Tool::ALL.to_vec()).prop_map(Change::LastTool),
            prop::sample::select(ColorFormat::ALL.to_vec()).prop_map(Change::ColorFormat),
            (0i16..1440).prop_map(|minutes| Change::AwakeUntil(Clock::default().step(minutes))),
            ("[ -~é日]{0,12}", any::<bool>(), any::<bool>()).prop_map(
                |(family, is_bold, is_italic)| Change::Font(Font {
                    family: (!family.is_empty()).then(|| family.into()),
                    is_bold,
                    is_italic,
                })
            ),
            (prop::sample::select(Tool::ALL.to_vec()), any::<Color>())
                .prop_map(|(tool, color)| Change::Color(tool, color)),
            (prop::sample::select(Tool::ALL.to_vec()), 1u16..400)
                .prop_map(|(tool, size)| Change::Size(tool, f32::from(size))),
            (prop::sample::select(Tool::ALL.to_vec()), parts())
                .prop_map(|(tool, part)| Change::Style(tool, part)),
        ]
    }

    proptest! {
        #[test]
        fn saved_changes_come_back(changes in prop::collection::vec(changes(), 0..12)) {
            let mut text = String::new();
            let mut expected = Settings::default();
            for change in &changes {
                text = edit(&text, change).unwrap();
                expected.apply(change);
            }
            let (settings, bad) = Settings::parse(&text).unwrap();
            prop_assert_eq!(settings, expected);
            prop_assert!(bad.is_empty());
        }

        #[test]
        fn any_text_gives_settings_or_an_error(text in ".{0,200}", change in changes()) {
            let _ = Settings::parse(&text);
            if let Ok(new) = edit(&text, &change) {
                prop_assert!(Settings::parse(&new).is_ok());
            }
        }
    }

    #[test]
    fn keeping_awake_has_to_be_turned_on() {
        let (settings, _) =
            Settings::parse("[awake]\ndisplay_sleeps = true\nuntil = \"17:30\"\n").unwrap();
        assert_eq!(settings.awake_until.to_string(), "17:30");
        assert!(settings.display_sleeps && !settings.tools().keep_awake);
        let all_off = "[toolbox]\nscreenshots = false\nrecording = false\n";
        let on = edit(all_off, &Change::Switch(Switch::KeepAwake, true)).unwrap();
        let (settings, bad) = Settings::parse(&on).unwrap();
        assert!(bad.is_empty());
        // It never looks at the screen.
        assert!(settings.tools().any() && !settings.tools().use_screen());
    }

    #[test]
    fn the_clipboard_history_has_to_be_turned_on() {
        let off = "history_shortcut = \"ctrl+alt+v\"\n[history]\nentries = 50\n";
        let (settings, bad) = Settings::parse(off).unwrap();
        assert!(bad.is_empty() && !settings.tools().clipboard_history);
        assert_eq!(settings.active_shortcut(Purpose::History), None);
        let new = edit(off, &Change::Switch(Switch::ClipboardHistory, true)).unwrap();
        let (settings, _) = Settings::parse(&new).unwrap();
        assert!(settings.active_shortcut(Purpose::History).is_some());
        assert_eq!(settings.then_for(Purpose::History), None);
        let tools = settings.tools();
        assert!(tools.have_shortcuts() && tools.any());
        let limits = settings.history_limits();
        let megabytes = |number: u64| number * 1024 * 1024;
        assert_eq!((limits.entries, limits.days), (50, 7));
        assert!([200_000_000, megabytes(200)].contains(&limits.disk));
    }

    #[test]
    fn the_history_never_grows_without_an_end() {
        for (text, wrong) in [
            ("entries = 100000", "history.entries"),
            ("entries = 0", "history.entries"),
            ("days = -1", "history.days"),
            ("picture_megabytes = \"all\"", "history.picture_megabytes"),
        ] {
            let (settings, bad) = Settings::parse(&format!("[history]\n{text}")).unwrap();
            assert_eq!(bad, [wrong]);
            assert_eq!(settings, Settings::default());
        }
    }

    #[test]
    fn copying_text_has_to_be_turned_on() {
        let off = "text_shortcut = \"ctrl+alt+t\"\n";
        let (settings, bad) = Settings::parse(off).unwrap();
        assert!(bad.is_empty() && !settings.tools().copy_text);
        assert_eq!(settings.active_shortcut(Purpose::Text), None);
        let new = edit(off, &Change::Switch(Switch::CopyText, true)).unwrap();
        let (settings, _) = Settings::parse(&new).unwrap();
        assert!(settings.active_shortcut(Purpose::Text).is_some());
        assert_eq!(settings.then_for(Purpose::Text), Some(Then::Text));
        assert_eq!(settings.delay_for(Purpose::Text), 0);
    }

    #[test]
    fn tools_with_only_a_window_have_to_be_turned_on() {
        for (tool, purpose, key) in [
            (Switch::ChangeText, Purpose::Change, "change"),
            (Switch::PortFinder, Purpose::Ports, "ports"),
            (Switch::ConvertPictures, Purpose::Convert, "convert"),
            (Switch::QuickSearch, Purpose::Search, "search"),
            (Switch::TextSnippets, Purpose::Snippets, "snippets"),
            (Switch::SystemMonitor, Purpose::Monitor, "monitor"),
            (Switch::DrawOnScreen, Purpose::Draw, "draw"),
            (Switch::SnapWindows, Purpose::SnapLeft, "snap_left"),
            (Switch::SnapWindows, Purpose::SnapBack, "snap_back"),
        ] {
            let off = format!(
                "{key}_shortcut = \"ctrl+alt+g\"\n[toolbox]\nscreenshots = false\nrecording = false\n"
            );
            let (settings, bad) = Settings::parse(&off).unwrap();
            assert!(bad.is_empty() && !settings.tools().any());
            assert_eq!(settings.active_shortcut(purpose), None);
            let new = edit(&off, &Change::Switch(tool, true)).unwrap();
            let (settings, _) = Settings::parse(&new).unwrap();
            assert!(settings.active_shortcut(purpose).is_some());
            assert_eq!(settings.then_for(purpose), None);
            let tools = settings.tools();
            assert!(tools.any() && tools.have_shortcuts() && !tools.use_screen());
        }
    }

    #[test]
    fn the_color_picker_has_to_be_turned_on() {
        let on = "color_shortcut = \"ctrl+alt+k\"\n[color_picker]\nformat = \"rgb\"\n";
        let (settings, bad) = Settings::parse(on).unwrap();
        assert!(bad.is_empty() && !settings.tools().color_picker);
        assert_eq!(settings.active_shortcut(Purpose::Color), None);
        assert_eq!(settings.copies_colors_as(), ColorFormat::Hex);
        let new = edit(on, &Change::Switch(Switch::ColorPicker, true)).unwrap();
        let (settings, _) = Settings::parse(&new).unwrap();
        assert!(settings.active_shortcut(Purpose::Color).is_some());
        assert_eq!(settings.copies_colors_as(), ColorFormat::Rgb);
        assert_eq!(settings.then_for(Purpose::Color), Some(Then::Color));
        let (_, bad) = Settings::parse("[color_picker]\nformat = \"cmyk\"").unwrap();
        assert_eq!(bad, ["color_picker.format"]);
    }

    #[test]
    fn hand_edits_comments_and_unknown_entries_survive() {
        let text = "# mine\nfuture = [1, 2] # keep\nmagnifier   = true # looks nice\n\n[save]\n# where\nfolder = \"/tmp\"\n\n[other]\na = 1\n";
        let new = edit(text, &Change::Switch(Switch::Magnifier, false)).unwrap();
        assert_eq!(new, text.replace("= true # looks", "= false # looks"));
        let new = edit(&new, &Change::JpegQuality(50)).unwrap();
        for kept in [
            "# mine",
            "future = [1, 2] # keep",
            "# where",
            "[other]\na = 1",
        ] {
            assert!(new.contains(kept), "{new}");
        }
    }

    #[test]
    fn a_tool_that_is_gone_is_no_mistake() {
        let old = "[toolbox]\nfile_check = true\ntimer = true\n";
        let (settings, bad) = Settings::parse(old).unwrap();
        assert!(bad.is_empty() && settings.timer);
        let new = edit(old, &Change::Switch(Switch::Timer, false)).unwrap();
        assert!(new.contains("file_check = true"), "{new}");
    }

    #[test]
    fn a_file_from_before_the_tools_keeps_everything_on() {
        let old = "shortcut = \"ctrl+alt+5\"\ncopy_shortcut = \"ctrl+alt+6\"\ndelay = 3\n\n\
                   [record]\nsound = true\nmicrophone = true\n\n[tools.pen]\nsize = 7.0\n";
        let (settings, bad) = Settings::parse(old).unwrap();
        assert!(bad.is_empty());
        assert!(settings.screenshots && settings.recording);
        assert_eq!(settings.tool(Tool::Pen).size, 7.0);
        for purpose in Purpose::ALL {
            assert_eq!(
                settings.active_shortcut(purpose),
                settings.shortcut_for(purpose)
            );
        }
        // Turning a tool off keeps all of it.
        let new = edit(old, &Change::Switch(Switch::Recording, false)).unwrap();
        assert!(new.starts_with(old), "{new}");
        let (off, bad) = Settings::parse(&new).unwrap();
        assert!(bad.is_empty() && !off.recording && off.record_sound && off.record_microphone);
        let on = edit(&new, &Change::Switch(Switch::Recording, true)).unwrap();
        assert_eq!(Settings::parse(&on).unwrap().0, settings);
    }

    #[test]
    fn a_tool_that_is_off_has_no_shortcuts() {
        let mut settings = Settings::default();
        for purpose in Purpose::ALL {
            let shortcut = "ctrl+alt+5".parse().ok();
            settings.apply(&Change::Shortcut(purpose, shortcut));
        }
        for (screenshots, recording) in [(true, true), (true, false), (false, true), (false, false)]
        {
            settings.apply(&Change::Switch(Switch::Screenshots, screenshots));
            settings.apply(&Change::Switch(Switch::Recording, recording));
            let has = |purpose| settings.active_shortcut(purpose).is_some();
            for purpose in [Purpose::Choose, Purpose::Copy, Purpose::Save] {
                assert_eq!(has(purpose), screenshots);
            }
            assert_eq!(has(Purpose::Record), recording);
            assert_eq!(settings.tools().any(), screenshots || recording);
        }
    }

    #[test]
    fn the_main_shortcut_can_not_record() {
        let (settings, bad) = Settings::parse("after_selecting = \"record\"").unwrap();
        assert_eq!(settings.then, Then::Choose);
        assert_eq!(bad, ["after_selecting"]);
    }

    #[test]
    fn a_bad_value_falls_back_and_is_named() {
        let (settings, bad) = Settings::parse(
            "shortcut = 5\nmagnifier = false\n[save]\nfolder = \"relative\"\njpeg_quality = 900\n[tools.pen]\ncolor = \"red\"\nsize = nan\n",
        )
        .unwrap();
        assert_eq!(settings.shortcut, Shortcut::default());
        assert!(!settings.magnifier);
        assert_eq!(settings.jpeg_quality, 90);
        assert_eq!(
            settings.tool(Tool::Pen),
            Settings::default().tool(Tool::Pen)
        );
        assert_eq!(
            bad,
            [
                "shortcut",
                "save.folder",
                "save.jpeg_quality",
                "tools.pen.color",
                "tools.pen.size"
            ]
        );
    }

    #[test]
    fn only_a_chosen_shortcut_is_in_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = SettingsFile::new(folder.path().join("settings.toml"));
        file.create().unwrap();
        assert!(file.exists());
        assert_eq!(fs::read_to_string(file.path()).unwrap(), "");
        assert_eq!(file.load().settings, Settings::default());
        assert_eq!(file.load().problem, None);

        // One that was the default before stays, because the user may have chosen it.
        for chosen in ["shift+cmd+4", "ctrl+printscreen"] {
            let text = format!("shortcut = \"{chosen}\"\n");
            fs::write(file.path(), &text).unwrap();
            file.create().unwrap();
            assert_eq!(fs::read_to_string(file.path()).unwrap(), text);
            assert_eq!(file.load().settings.shortcut.to_string(), chosen);
        }
    }

    #[test]
    fn a_file_with_a_syntax_error_is_never_overwritten() {
        let folder = tempfile::tempdir().unwrap();
        let file = SettingsFile::new(folder.path().join("settings.toml"));
        fs::write(file.path(), "magnifier = = true").unwrap();
        assert!(file.load().problem.is_some());
        assert_eq!(file.load().settings, Settings::default());
        assert!(
            file.save(&Change::Switch(Switch::Magnifier, false))
                .is_err()
        );
        assert_eq!(
            fs::read_to_string(file.path()).unwrap(),
            "magnifier = = true"
        );
    }

    #[test]
    fn it_is_known_when_the_history_is_unclear() {
        let folder = tempfile::tempdir().unwrap();
        let file = SettingsFile::new(folder.path().join("settings.toml"));
        for (text, is_unclear) in [
            ("", false),
            ("magnifier = 3", false),
            ("[history]\nsave = false\ndays = true", false),
            ("[history]\nsave = \"yes\"", true),
            ("[toolbox]\nclipboard_history = 1", true),
            ("recent_captures = 3", true),
            ("magnifier = = true", true),
        ] {
            fs::write(file.path(), text).unwrap();
            assert_eq!(file.load().history_is_unclear, is_unclear, "{text}");
        }
        fs::remove_file(file.path()).unwrap();
        assert!(!file.load().history_is_unclear, "a new user has no history");
    }

    #[test]
    fn a_value_where_a_table_belongs_is_kept() {
        assert!(edit("save = 1", &Change::JpegQuality(5)).is_err());
    }

    #[test]
    fn saving_creates_the_folder_and_the_file() {
        let folder = tempfile::tempdir().unwrap();
        let file = SettingsFile::new(folder.path().join("new/settings.toml"));
        assert!(!file.exists() && file.load().problem.is_none());
        file.save(&Change::Switch(Switch::Magnifier, false))
            .unwrap();
        assert!(!file.load().settings.magnifier);
    }

    #[test]
    fn saves_from_several_places_do_not_get_lost() {
        let folder = tempfile::tempdir().unwrap();
        let file = SettingsFile::new(folder.path().join("settings.toml"));
        std::thread::scope(|scope| {
            for tool in Tool::ALL {
                let file = &file;
                scope.spawn(move || {
                    for size in 1..20u8 {
                        file.save(&Change::Size(tool, size.into())).unwrap();
                    }
                });
            }
        });
        let settings = file.load().settings;
        for tool in Tool::ALL {
            assert_eq!(settings.tool(tool).size, 19.0);
        }
    }
}
