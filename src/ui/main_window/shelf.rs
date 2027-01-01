//! What the main window knows about captures: the saved files, the last ones that are not saved, and how they
//! look. The pictures are read one after the other in the background, and only those that are seen.

use std::{collections::HashMap, fs::File, path::PathBuf, sync::Arc};

use gpui::{Context, RenderImage, Window};

use super::Hub;
use crate::{
    core::{
        files,
        history::{Content, Entry, Source},
        library::{Saved, name},
        picture::Picture,
        trim::{Movie, Time},
    },
    ui::{GONE, outside::OpenVideo, to_texture},
};

/// The longer side of a preview, in pixels.
const PREVIEW: u32 = 480;
/// More than a window shows at once.
const MOST_PREVIEWS: usize = 40;
/// Somebody who keeps recent captures and saves one has it twice. This far apart, in seconds, they are the same,
/// if they have the same size.
const SAME: u64 = 4;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Place {
    File(PathBuf),
    /// Encrypted, until boomrust quits. Its number in the list.
    Kept(u64),
}

/// A capture. One that was saved again under the same name is another one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Item {
    pub place: Place,
    /// In seconds since 1970.
    pub time: u64,
}

impl Item {
    pub fn is_video(&self) -> bool {
        matches!(&self.place, Place::File(path) if files::is_video(path))
    }
}

/// What is in the file.
pub struct Facts {
    pub image: Arc<RenderImage>,
    pub size: (u32, u32),
    /// Of a video.
    pub length: Option<Time>,
}

#[derive(Default)]
pub struct Shelf {
    /// `None` until they were read.
    files: Option<Vec<Saved>>,
    is_reading: bool,
    /// Something changed while they were being read.
    is_stale: bool,
    /// `None` if it can't be shown.
    facts: HashMap<Item, Option<Facts>>,
    wanted: Vec<Item>,
    is_loading: bool,
}

impl Shelf {
    pub fn is_known(&self) -> bool {
        self.files.is_some()
    }

    /// `None` until it was read. Inside is `None` if it can't be shown.
    pub fn facts(&self, item: &Item) -> Option<Option<&Facts>> {
        self.facts.get(item).map(Option::as_ref)
    }
}

/// A small picture, its real size, and how long a video is.
type Look = (Picture, (u32, u32), Option<Time>);

fn look(path: &PathBuf, video: OpenVideo) -> Result<Look, String> {
    if !files::is_video(path) {
        let picture = files::open(path)?;
        return Ok((picture.smaller(PREVIEW), picture.size(), None));
    }
    let mut file = File::open(path).map_err(|error| files::reason(&error))?;
    let movie = Movie::read(&mut file)?;
    let first = video(path, PREVIEW)?(0)?;
    let size = movie.size().unwrap_or(first.size());
    Ok((first, size, Some(movie.length())))
}

impl Hub {
    /// All captures, the newest first.
    pub fn items(&self) -> Vec<Item> {
        let saved = self.shelf.files.iter().flatten().map(|saved| Item {
            place: Place::File(saved.path.clone()),
            time: saved.time,
        });
        let mut all: Vec<Item> = saved.collect();
        let (_, kept) = self
            .recent
            .as_ref()
            .map_or((None, &[][..]), |(key, all)| (Some(key), all));
        let is_saved = |entry: &Entry| {
            let Content::Picture(kept) = &entry.content else {
                return false;
            };
            let mut pictures = all.iter().filter(|item| !item.is_video());
            pictures.any(|item| {
                let is_same = match self.shelf.facts(item) {
                    Some(Some(facts)) => facts.size == (kept.width, kept.height),
                    Some(None) => false,
                    // Until the file was read, nobody knows.
                    None => true,
                };
                is_same && item.time.abs_diff(entry.time) <= SAME
            })
        };
        let kept: Vec<Item> = kept
            .iter()
            .filter(|entry| !is_saved(entry))
            .map(|entry| Item {
                place: Place::Kept(entry.id),
                time: entry.time,
            })
            .collect();
        all.extend(kept);
        all.sort_by_key(|item| std::cmp::Reverse(item.time));
        all
    }

    /// What it is called in the window.
    pub fn name(&self, item: &Item) -> String {
        match &item.place {
            Place::File(path) => name(path, self.outside.local_time()),
            Place::Kept(_) => "Not saved".into(),
        }
    }

    /// Files can have been moved or deleted, so this looks at all of them.
    pub fn read_files(&mut self, cx: &mut Context<Self>) {
        if !self.settings.tools().list_captures {
            self.shelf.files = Some(Vec::new());
            return cx.notify();
        }
        if self.shelf.is_reading {
            self.shelf.is_stale = true;
            return;
        }
        self.shelf.is_reading = true;
        let read = self.outside.saved_files();
        let reading = cx.background_executor().spawn(async move { read() });
        cx.spawn(async move |this, cx| {
            let files = reading.await;
            let _ = this.update(cx, |hub, cx| {
                hub.shelf.is_reading = false;
                hub.shelf.files = Some(files);
                cx.notify();
                if std::mem::take(&mut hub.shelf.is_stale) {
                    hub.read_files(cx);
                }
            });
        })
        .detach();
    }

    /// Loads how these look, and forgets others if there are too many.
    pub fn want(&mut self, items: Vec<Item>, window: &mut Window, cx: &mut Context<Self>) {
        if self.shelf.facts.len() > MOST_PREVIEWS {
            let others = self.shelf.facts.extract_if(|item, _| !items.contains(item));
            for (_, old) in others {
                if let Some(old) = old {
                    let _ = window.drop_image(old.image);
                }
            }
        }
        self.shelf.wanted = items;
        self.load_next(cx);
    }

    fn load_next(&mut self, cx: &mut Context<Self>) {
        if self.shelf.is_loading {
            return;
        }
        let mut missing = self.shelf.wanted.iter();
        let Some(item) = missing.find(|item| !self.shelf.facts.contains_key(*item)) else {
            return;
        };
        let item = item.clone();
        let executor = cx.background_executor();
        let loading = match &item.place {
            Place::File(path) => {
                let (path, video) = (path.clone(), self.outside.video());
                executor.spawn(async move { look(&path, video).ok() })
            }
            Place::Kept(id) => {
                let id = *id;
                let (key, entries) = match &self.recent {
                    Some((key, entries)) => (Some(key.clone()), entries.as_slice()),
                    None => (None, &[][..]),
                };
                let size = entries.iter().find(|entry| entry.id == id);
                let size = size.and_then(|entry| match &entry.content {
                    Content::Picture(kept) => Some((kept.width, kept.height)),
                    Content::Text(..) => None,
                });
                let load = self.outside.preview();
                executor.spawn(async move {
                    let picture = load(Source::Recent, &key?, id)?;
                    let size = size.unwrap_or(picture.size());
                    Some((picture, size, None))
                })
            }
        };
        self.shelf.is_loading = true;
        cx.spawn(async move |this, cx| {
            let facts = loading.await.map(|(picture, size, length)| {
                let (width, height) = picture.size();
                Facts {
                    image: to_texture(width, height, picture.rgba()),
                    size,
                    length,
                }
            });
            let _ = this.update(cx, |hub, cx| {
                hub.shelf.is_loading = false;
                hub.shelf.facts.insert(item, facts);
                hub.load_next(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The whole picture, as something to do in the background.
    pub fn open_picture(&self, item: &Item) -> Box<dyn FnOnce() -> Result<Picture, String> + Send> {
        match &item.place {
            Place::File(path) => {
                let path = path.clone();
                Box::new(move || files::open(&path))
            }
            Place::Kept(id) => {
                let key = self.recent.as_ref().map(|(key, _)| key);
                let picture =
                    key.and_then(|key| self.outside.kept_picture(Source::Recent, key, *id));
                Box::new(move || picture.ok_or_else(|| GONE.into()))
            }
        }
    }
}
