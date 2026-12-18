use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

const MAX_RECENT: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RecentKind {
    File,
    Directory,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecentEntry {
    pub path: PathBuf,
    pub kind: RecentKind,
    pub opened_at: u64,
}

impl RecentEntry {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }

    pub fn matches(&self, query: &str) -> bool {
        query.is_empty()
            || self.name().to_lowercase().contains(query)
            || self.path.to_string_lossy().to_lowercase().contains(query)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SavedScroll {
    pub offset: f32,
    pub row: Option<usize>,
    pub row_offset: f32,
}

impl SavedScroll {
    fn is_scrolled(self) -> bool {
        self.offset > 0.0 || self.row.unwrap_or(0) > 0 || self.row_offset > 0.0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ScrollEntry {
    path: PathBuf,
    offset: f32,
    #[serde(default)]
    row: Option<usize>,
    #[serde(default)]
    row_offset: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct NoteScrollEntry {
    id: u64,
    offset: f32,
    #[serde(default)]
    row: Option<usize>,
    #[serde(default)]
    row_offset: f32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SessionState {
    last_file: Option<PathBuf>,
    last_directory: Option<PathBuf>,
    recent: Vec<RecentEntry>,
    scroll: Vec<ScrollEntry>,
    note_scroll: Vec<NoteScrollEntry>,
}

pub struct SessionStore {
    path: PathBuf,
    state: SessionState,
}

impl SessionStore {
    pub fn load() -> Self {
        let path = session_path();
        let state = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
                eprintln!("无法读取上次会话 {}：{error}", path.display());
                SessionState::default()
            }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => SessionState::default(),
            Err(error) => {
                eprintln!("无法读取上次会话 {}：{error}", path.display());
                SessionState::default()
            }
        };
        let mut store = Self { path, state };
        store.state.recent.truncate(MAX_RECENT);
        store
    }

    pub fn last_file(&self) -> Option<&Path> {
        self.state.last_file.as_deref()
    }

    pub fn last_directory(&self) -> Option<&Path> {
        self.state.last_directory.as_deref()
    }

    pub fn recent(&self) -> &[RecentEntry] {
        &self.state.recent
    }

    pub fn file_scrolls(&self) -> impl Iterator<Item = (&Path, SavedScroll)> {
        self.state.scroll.iter().map(|entry| {
            (
                entry.path.as_path(),
                SavedScroll {
                    offset: entry.offset,
                    row: entry.row,
                    row_offset: entry.row_offset,
                },
            )
        })
    }

    pub fn note_scrolls(&self) -> impl Iterator<Item = (u64, SavedScroll)> {
        self.state.note_scroll.iter().map(|entry| {
            (
                entry.id,
                SavedScroll {
                    offset: entry.offset,
                    row: entry.row,
                    row_offset: entry.row_offset,
                },
            )
        })
    }

    pub fn set_scrolls(&mut self, files: &[(PathBuf, SavedScroll)], notes: &[(u64, SavedScroll)]) {
        let recent_files = self
            .state
            .recent
            .iter()
            .filter(|entry| entry.kind == RecentKind::File)
            .map(|entry| entry.path.as_path())
            .collect::<HashSet<_>>();
        let mut merged = self
            .state
            .scroll
            .iter()
            .map(|entry| {
                (
                    entry.path.clone(),
                    SavedScroll {
                        offset: entry.offset,
                        row: entry.row,
                        row_offset: entry.row_offset,
                    },
                )
            })
            .collect::<HashMap<_, _>>();
        for (path, scroll) in files {
            if recent_files.contains(path.as_path()) {
                merged.insert(path.clone(), *scroll);
            }
        }
        merged.retain(|path, scroll| recent_files.contains(path.as_path()) && scroll.is_scrolled());
        self.state.scroll = merged
            .into_iter()
            .map(|(path, scroll)| ScrollEntry {
                path,
                offset: scroll.offset,
                row: scroll.row,
                row_offset: scroll.row_offset,
            })
            .collect();
        self.state.scroll.sort_by(|a, b| a.path.cmp(&b.path));

        let mut merged_notes = self
            .state
            .note_scroll
            .iter()
            .map(|entry| {
                (
                    entry.id,
                    SavedScroll {
                        offset: entry.offset,
                        row: entry.row,
                        row_offset: entry.row_offset,
                    },
                )
            })
            .collect::<HashMap<_, _>>();
        for (id, scroll) in notes {
            merged_notes.insert(*id, *scroll);
        }
        merged_notes.retain(|_, scroll| scroll.is_scrolled());
        self.state.note_scroll = merged_notes
            .into_iter()
            .map(|(id, scroll)| NoteScrollEntry {
                id,
                offset: scroll.offset,
                row: scroll.row,
                row_offset: scroll.row_offset,
            })
            .collect();
        self.state.note_scroll.sort_by_key(|entry| entry.id);
        self.save();
    }

    pub fn record_file(&mut self, path: PathBuf) {
        self.state.last_file = Some(path.clone());
        self.record(path, RecentKind::File);
    }

    pub fn record_directory(&mut self, path: PathBuf) {
        self.state.last_directory = Some(path.clone());
        self.record(path, RecentKind::Directory);
    }

    pub fn close_file(&mut self) {
        self.state.last_file = None;
        self.save();
    }

    pub fn close_directory(&mut self) {
        self.state.last_directory = None;
        self.save();
    }

    pub fn remove_recent(&mut self, path: &Path, kind: RecentKind) {
        self.state
            .recent
            .retain(|entry| entry.path != path || entry.kind != kind);
        match kind {
            RecentKind::File => {
                if self.state.last_file.as_deref() == Some(path) {
                    self.state.last_file = None;
                }
            }
            RecentKind::Directory => {
                if self.state.last_directory.as_deref() == Some(path) {
                    self.state.last_directory = None;
                }
            }
        }
        self.save();
    }

    fn record(&mut self, path: PathBuf, kind: RecentKind) {
        self.state.recent.retain(|entry| entry.path != path);
        self.state.recent.insert(
            0,
            RecentEntry {
                path,
                kind,
                opened_at: now_millis(),
            },
        );
        self.state.recent.truncate(MAX_RECENT);
        self.save();
    }

    fn save(&self) {
        let Some(parent) = self.path.parent() else {
            return;
        };
        let result = (|| -> io::Result<()> {
            fs::create_dir_all(parent)?;
            let bytes = serde_json::to_vec_pretty(&self.state)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
            let temporary = self.path.with_extension("json.tmp");
            fs::write(&temporary, bytes)?;
            fs::rename(temporary, &self.path)
        })();
        if let Err(error) = result {
            eprintln!("无法保存会话 {}：{error}", self.path.display());
        }
    }
}

fn session_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from(".config"))
        .join("moji-notes")
        .join("session.json")
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
