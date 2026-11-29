//! The rekordbox collection: rekordbox's own `master.db`, read through
//! rbxport's `rbl-db` (the encrypted database) and `rbl-index` (the library
//! in memory as columns, where sorting and searching happen).
//!
//! The database is opened, indexed and closed again, and opened for each
//! change in turn (see [`edit`]), so nothing here holds it open while
//! rekordbox runs.

pub(crate) mod analyse;
mod edit;
mod export;
mod grid;
mod history;
mod ingest;
mod prepare;
pub mod stick;
mod transfer;

pub use edit::{Edit, EditOutcome, UndoOutcome};
pub use export::Selection as ExportSelection;
pub use grid::{Hint as GridHint, Source as GridSource};
pub use ingest::{Arrival, ImportReport};
pub use prepare::{Audio, Cue, GridChange, Preparation, Preview};
pub use stick::{Change, PlaylistRef, Stick, TrackRef};
pub use transfer::{placements, Destination, Incoming, TransferProgress, TransferReport};

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use rbl_db::{LibraryLocation, OpenMode};
use rbl_index::{SortColumn, TrackSource, View, ViewSpec, NO_ID};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

/// rekordbox's `FileType` codes.
fn file_type_name(code: u8) -> &'static str {
    match code {
        1 => "mp3",
        4 => "m4a",
        5 => "flac",
        11 => "wav",
        12 => "aiff",
        _ => "",
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionStatus {
    pub master_db: PathBuf,
    pub tracks: usize,
    pub playlists: usize,
    /// Changes are refused while rekordbox (or its agent) is running.
    pub rekordbox_running: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlaylistKind {
    Playlist,
    Folder,
    /// An intelligent playlist: its tracks are whatever its rule matches.
    Smart,
}

/// A row of the playlist tree, in display order.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistNode {
    /// `djmdPlaylist.ID`, as text: ids don't fit a JavaScript number safely.
    pub id: String,
    pub name: String,
    pub parent_id: Option<String>,
    pub depth: usize,
    pub kind: PlaylistKind,
    /// Tracks in a playlist; None for folders and intelligent playlists.
    pub count: Option<usize>,
    /// Made or changed on a USB stick, and not written to it yet.
    pub pending: bool,
}

/// Which tracks to list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Source {
    Collection,
    Playlist {
        id: String,
    },
    /// Several playlists or folders as one list: each one's tracks after the
    /// last's, a track in more than one listed once.
    Playlists {
        ids: Vec<String>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sort {
    /// A playlist's own order; the collection's stored order.
    TrackNo,
    Title,
    Artist,
    Album,
    Genre,
    Bpm,
    /// The key by its musical name, however the library spells it.
    Key,
    /// The key, round the Camelot wheel.
    KeyCamelot,
    Duration,
    Rating,
    DateAdded,
    /// Where the file is.
    Path,
    /// The names of the playlists a track is in; tracks in none sort as
    /// lowest, first going up and last coming down.
    Playlists,
    /// How sure the beat grid is, reviewed ones the surest; tracks nothing
    /// is known of come last.
    Confidence,
}

impl From<Sort> for SortColumn {
    fn from(sort: Sort) -> Self {
        match sort {
            Sort::TrackNo => Self::TrackNo,
            Sort::Title => Self::Title,
            Sort::Artist => Self::Artist,
            Sort::Album => Self::Album,
            Sort::Genre => Self::Genre,
            Sort::Bpm => Self::Bpm,
            Sort::Duration => Self::Duration,
            Sort::Rating => Self::Rating,
            Sort::DateAdded => Self::DateAdded,
            Sort::Path => Self::Location,
            // Sorted here, from the list's own order: see `open_view`.
            Sort::Key | Sort::KeyCamelot | Sort::Playlists | Sort::Confidence => Self::TrackNo,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackQuery {
    pub source: Source,
    pub sort: Sort,
    pub descending: bool,
    #[serde(default)]
    pub query: String,
    /// Only tracks whose grid has been reviewed, or only those whose hasn't.
    #[serde(default)]
    pub reviewed: Option<bool>,
    /// Only tracks of one of these genres, named as the library names them;
    /// the empty name is tracks with no genre. Empty for every genre.
    #[serde(default)]
    pub genres: Vec<String>,
    /// Only tracks with one of these ratings, in stars; 0 is tracks with
    /// none. Empty for every rating.
    #[serde(default)]
    pub ratings: Vec<u8>,
    /// Only tracks in a playlist, or only those in none.
    #[serde(default)]
    pub playlisted: Option<bool>,
    /// The library to list, when it isn't the one Jim Box manages: see `others`.
    #[serde(default)]
    pub library: Option<String>,
}

/// A list as it's shown: its rows in order, filtered.
struct Listing {
    view: View,
    /// Each row's place in its playlist, where filtering took rows out from
    /// between them; None where the view's own numbering still holds.
    numbers: Option<Vec<u32>>,
    /// How long its tracks are, played one after another.
    duration_secs: u64,
}

impl Listing {
    fn track_no_at(&self, position: usize) -> u32 {
        match &self.numbers {
            Some(numbers) => numbers.get(position).copied().unwrap_or(0),
            None => self.view.track_no_at(position),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackRow {
    /// `djmdContent.ID`, as text.
    pub id: String,
    /// Position in the playlist (its `TrackNo`), or in the list.
    pub position: u32,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub genre: String,
    pub key: String,
    pub bpm: Option<f64>,
    pub duration_secs: u32,
    /// Stars, 0 to 5.
    pub rating: u8,
    /// rekordbox's colour, 1 to 8; 0 for none.
    pub color: u8,
    pub date_added: String,
    pub format: &'static str,
    /// kbps
    pub bitrate: u32,
    pub path: String,
    pub comment: String,
    /// The playlists the track is in, by name. Intelligent playlists aren't counted.
    pub playlists: Vec<String>,
    /// Those playlists' ids, in the same order: names can repeat.
    pub playlist_ids: Vec<String>,
    /// Whether the track has a beat grid and waveforms.
    pub analysed: bool,
    /// What is known of its grid: how this app decided it, and whether
    /// it has been looked over.
    pub grid: Option<grid::State>,
    /// On its way to a USB stick, not written to it yet.
    pub pending: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackPage {
    /// Tracks in the whole list, not just this page.
    pub total: usize,
    /// How long the whole list's tracks are together.
    pub duration_secs: u64,
    pub offset: usize,
    pub rows: Vec<TrackRow>,
}

/// A file's path as this system writes it, from rekordbox's record of it.
/// rekordbox on Windows stores `C:/Music/a.flac`, where everything else here
/// (settings, jobs, the file dialogs) has `C:\Music\a.flac`; paths are
/// compared as text in places, so they have to agree.
pub(crate) fn local_path(stored: &str) -> String {
    if cfg!(windows) {
        stored.replace('/', "\\")
    } else {
        stored.to_owned()
    }
}

struct Loaded {
    index: rbl_index::Library,
    location: LibraryLocation,
    /// Track ids by the path of their file.
    by_path: HashMap<String, String>,
    /// For each track's row, the playlists it's in, as indices into the index's playlists.
    memberships: Vec<Vec<u32>>,
}

impl Loaded {
    /// Whether the track at `row` is in any playlist.
    fn in_a_playlist(&self, row: usize) -> bool {
        self.memberships.get(row).is_some_and(|lists| !lists.is_empty())
    }

    /// The names of the playlists the track at `row` is in, in the tree's stored order.
    fn playlist_names(&self, row: usize) -> Vec<String> {
        let playlists = self.index.playlists();
        self.memberships
            .get(row)
            .map(|lists| lists.iter().map(|&i| playlists.name(i as usize).to_owned()).collect())
            .unwrap_or_default()
    }

    /// The ids of the playlists the track at `row` is in, in the order of `playlist_names`.
    fn playlist_ids(&self, row: usize) -> Vec<String> {
        let playlists = self.index.playlists();
        self.memberships
            .get(row)
            .map(|lists| lists.iter().map(|&i| playlists.ids[i as usize].to_string()).collect())
            .unwrap_or_default()
    }
}

/// Whether rekordbox, or its agent, is running. Finding out lists every
/// process on the machine, and it's asked before most things here: the
/// answer is kept for a second.
pub fn is_running() -> bool {
    static LAST: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    match *last {
        Some((at, running)) if at.elapsed() < std::time::Duration::from_secs(1) => running,
        _ => {
            let running = rbl_db::is_rekordbox_running();
            *last = Some((std::time::Instant::now(), running));
            running
        }
    }
}

/// The collection as last read from `master.db`, and the list being browsed.
pub struct Collection {
    loaded: RwLock<Option<Arc<Loaded>>>,
    /// The last list opened, so scrolling it doesn't sort it again per page.
    /// With it, which reading of the library it was made from (the address
    /// of its `Loaded`): a list made from an earlier one names other rows.
    view: Mutex<Option<(usize, TrackQuery, Arc<Listing>)>>,
    /// The library on disk is ahead of what was read: changes were made
    /// without reading it again after each (see `write_deferred`).
    stale: AtomicBool,
    /// The small waveforms made for the track list, by analysis path and form.
    wave_previews: Mutex<HashMap<(String, u8), prepare::WavePreview>>,
    /// The `master.db` to read; None for the one rekordbox is set to use.
    master_db: Option<PathBuf>,
    /// Where `master.db` is copied before the first change of a session.
    backup_dir: PathBuf,
    backed_up: AtomicBool,
    /// Held for the length of a change: one at a time.
    editing: Mutex<()>,
    /// The changes made this session, to undo.
    history: Mutex<history::History>,
    /// How each grid this app made was decided, and which are reviewed.
    grids: grid::States,
}

fn rekordbox_err(e: impl std::fmt::Display) -> AppError {
    AppError::Rekordbox(e.to_string())
}

impl Collection {
    pub fn new(backup_dir: PathBuf) -> Self {
        Self {
            loaded: RwLock::new(None),
            view: Mutex::new(None),
            stale: AtomicBool::new(false),
            wave_previews: Mutex::default(),
            master_db: None,
            backup_dir,
            backed_up: AtomicBool::new(false),
            editing: Mutex::new(()),
            history: Mutex::default(),
            grids: grid::States::default(),
        }
    }

    /// Keeps what is known of the grids in `file`, and reads what is there.
    #[must_use]
    pub fn with_grid_states(self, file: PathBuf) -> Self {
        Self { grids: grid::States::open(file), ..self }
    }

    /// Marks tracks' grids as looked over and right, or takes that back.
    /// Nothing of rekordbox's changes.
    pub fn review_grids(&self, track_ids: &[String], reviewed: bool) {
        self.grids.review(track_ids, reviewed);
        self.forget_view();
    }

    /// Drops the list held: one filtered or sorted by the grids' states is
    /// out of date once they change.
    pub(self) fn forget_view(&self) {
        *self.view.lock().expect("view lock poisoned") = None;
    }

    /// Reads the library again if changes were made to it without that
    /// (see `write_deferred`). Returns whether it was read. Blocking.
    pub fn refresh(&self) -> AppResult<bool> {
        if !self.stale.swap(false, std::sync::atomic::Ordering::AcqRel) {
            return Ok(false);
        }
        let location = self.loaded()?.location.clone();
        self.load_from(location)?;
        Ok(true)
    }

    /// Of `track_ids`, those whose grid has been reviewed.
    pub fn reviewed(&self, track_ids: &[String]) -> Vec<String> {
        track_ids.iter().filter(|id| self.grids.get(id).is_some_and(|state| state.reviewed)).cloned().collect()
    }

    /// The collection in the library at `master_db`.
    pub fn at(backup_dir: PathBuf, master_db: PathBuf) -> Self {
        Self { master_db: Some(master_db), ..Self::new(backup_dir) }
    }

    /// Reads the library afresh. Blocking.
    pub fn reload(&self) -> AppResult<CollectionStatus> {
        let location = match &self.master_db {
            Some(master_db) => rbl_db::locate::Sources::installed()
                .and_then(|rekordbox| rekordbox.location_of(master_db))
                .map_err(rekordbox_err)?,
            None => rbl_db::detect().map_err(rekordbox_err)?,
        };
        self.load_from(location)
    }

    /// Reads the library at `location`. Blocking.
    pub fn load_from(&self, location: LibraryLocation) -> AppResult<CollectionStatus> {
        self.stale.store(false, std::sync::atomic::Ordering::Release);
        let db = rbl_db::Library::open(location.clone(), OpenMode::ReadOnly).map_err(rekordbox_err)?;
        let (index, _) = rbl_index::load(&db).map_err(rekordbox_err)?;
        drop(db);
        let by_path =
            (0..index.len()).map(|row| (local_path(index.folder_path.get(row)), index.ids[row].to_string())).collect();
        let mut memberships = vec![Vec::new(); index.len()];
        {
            let playlists = index.playlists();
            for (list, members) in playlists.members.iter().enumerate() {
                if playlists.is_folder(list) || playlists.is_smart(list) {
                    continue;
                }
                for &row in members {
                    if let Some(lists) = memberships.get_mut(row as usize) {
                        // A track twice in a playlist is named once.
                        if lists.last() != Some(&(list as u32)) {
                            lists.push(list as u32);
                        }
                    }
                }
            }
        }
        *self.view.lock().expect("view lock poisoned") = None;
        *self.loaded.write().expect("collection lock poisoned") =
            Some(Arc::new(Loaded { index, location, by_path, memberships }));
        self.status()
    }

    /// The library as last read, reading it now if it hasn't been. Blocking.
    fn loaded_or_read(&self) -> AppResult<Arc<Loaded>> {
        if self.loaded.read().expect("collection lock poisoned").is_none() {
            self.reload()?;
        }
        self.loaded()
    }

    /// The track whose file is at `path`, if it's in the collection.
    pub fn track_at(&self, path: &Path) -> Option<String> {
        self.loaded().ok()?.by_path.get(path.to_string_lossy().as_ref()).cloned()
    }

    /// Where a track's file is.
    pub fn path_of(&self, track_id: &str) -> Option<PathBuf> {
        let loaded = self.loaded().ok()?;
        let row = loaded.index.row_of(track_id)?;
        Some(PathBuf::from(local_path(loaded.index.folder_path.get(row as usize))))
    }

    /// Every track whose file is under `dir`, with its path. Reads the
    /// library if it hasn't been; empty when there is none. Blocking.
    pub fn tracks_under(&self, dir: &Path) -> Vec<(String, PathBuf)> {
        let Ok(loaded) = self.loaded_or_read() else { return Vec::new() };
        loaded
            .by_path
            .iter()
            .filter(|(path, _)| Path::new(path).starts_with(dir))
            .map(|(path, id)| (id.clone(), PathBuf::from(path)))
            .collect()
    }

    /// The file of every track that has one of its own (streamed tracks
    /// don't). Reads the library if it hasn't been; empty when there is
    /// none. Blocking.
    pub fn track_files(&self) -> Vec<PathBuf> {
        let Ok(loaded) = self.loaded_or_read() else { return Vec::new() };
        loaded.by_path.keys().map(PathBuf::from).filter(|path| path.is_absolute()).collect()
    }

    /// The tracks in a playlist, in its order.
    pub fn playlist_members(&self, playlist_id: &str) -> AppResult<Vec<String>> {
        let loaded = self.loaded()?;
        let playlists = loaded.index.playlists();
        let at = playlist_id
            .parse()
            .ok()
            .and_then(|id| playlists.index_of(id))
            .ok_or_else(|| AppError::Rekordbox("That playlist no longer exists".into()))?;
        Ok(playlists.members[at].iter().map(|&row| loaded.index.ids[row as usize].to_string()).collect())
    }

    fn loaded(&self) -> AppResult<Arc<Loaded>> {
        self.loaded
            .read()
            .expect("collection lock poisoned")
            .clone()
            .ok_or_else(|| AppError::Rekordbox("The rekordbox library isn't open".into()))
    }

    pub fn status(&self) -> AppResult<CollectionStatus> {
        let loaded = self.loaded()?;
        let playlists = loaded.index.playlists();
        Ok(CollectionStatus {
            master_db: loaded.location.master_db.clone(),
            tracks: loaded.index.len(),
            playlists: (0..playlists.len()).filter(|&i| !playlists.is_folder(i)).count(),
            rekordbox_running: crate::rekordbox::is_running(),
        })
    }

    /// The playlist tree, flattened depth first in rekordbox's order.
    pub fn playlists(&self) -> AppResult<Vec<PlaylistNode>> {
        let loaded = self.loaded()?;
        let playlists = loaded.index.playlists();
        let mut children: Vec<Vec<usize>> = vec![Vec::new(); playlists.len()];
        let mut roots = Vec::new();
        for (i, &parent) in playlists.parent.iter().enumerate() {
            match children.get_mut(parent as usize) {
                Some(siblings) if parent != NO_ID => siblings.push(i),
                _ => roots.push(i),
            }
        }
        let by_seq = |list: &mut Vec<usize>| list.sort_by_key(|&i| playlists.seq[i]);
        by_seq(&mut roots);
        children.iter_mut().for_each(by_seq);

        let mut nodes = Vec::with_capacity(playlists.len());
        // Depth first, without recursion: a stack of (index, depth).
        let mut stack: Vec<(usize, usize)> = roots.into_iter().rev().map(|i| (i, 0)).collect();
        while let Some((i, depth)) = stack.pop() {
            let kind = if playlists.is_folder(i) {
                PlaylistKind::Folder
            } else if playlists.is_smart(i) {
                PlaylistKind::Smart
            } else {
                PlaylistKind::Playlist
            };
            let parent = playlists.parent[i];
            nodes.push(PlaylistNode {
                id: playlists.ids[i].to_string(),
                name: playlists.name(i).to_owned(),
                parent_id: (parent != NO_ID).then(|| playlists.ids[parent as usize].to_string()),
                depth,
                kind,
                count: (kind == PlaylistKind::Playlist).then(|| playlists.members[i].len()),
                pending: false,
            });
            stack.extend(children[i].iter().rev().map(|&child| (child, depth + 1)));
        }
        Ok(nodes)
    }

    fn open_view(&self, loaded: &Loaded, query: &TrackQuery) -> AppResult<Arc<Listing>> {
        let reading = std::ptr::from_ref(loaded) as usize;
        let mut cached = self.view.lock().expect("view lock poisoned");
        if let Some((of, key, view)) = cached.as_ref() {
            if *of == reading && key == query {
                return Ok(view.clone());
            }
        }
        let playlists = loaded.index.playlists();
        let source_of = |id: &str| -> AppResult<TrackSource> {
            let index = id
                .parse()
                .ok()
                .and_then(|id| playlists.index_of(id))
                .ok_or_else(|| AppError::Rekordbox("That playlist no longer exists".into()))?;
            Ok(if playlists.is_folder(index) {
                TrackSource::PlaylistFolder(index)
            } else if playlists.is_smart(index) {
                TrackSource::SmartPlaylist(index)
            } else {
                TrackSource::Playlist(index)
            })
        };
        // Several lists are shown as the collection, narrowed to their tracks.
        let (source, joined) = match &query.source {
            Source::Collection => (TrackSource::Collection, None),
            Source::Playlist { id } => (source_of(id)?, None),
            Source::Playlists { ids } => match ids.as_slice() {
                [] => (TrackSource::Collection, None),
                [id] => (source_of(id)?, None),
                ids => {
                    // Each list's tracks in its own order, after the last's.
                    let mut seen = HashSet::new();
                    let mut rows = Vec::new();
                    for id in ids {
                        let part = loaded.index.open_view(&ViewSpec {
                            source: source_of(id)?,
                            sort: SortColumn::TrackNo,
                            descending: false,
                            query: query.query.trim().to_owned(),
                            filter: Default::default(),
                        });
                        rows.extend(part.rows.into_iter().filter(|&row| seen.insert(row)));
                    }
                    (TrackSource::Collection, Some((rows, seen)))
                }
            },
        };
        let numbered = matches!(source, TrackSource::Playlist(_));
        let by_playlists = query.sort == Sort::Playlists;
        let by_key = matches!(query.sort, Sort::Key | Sort::KeyCamelot);
        let by_confidence = query.sort == Sort::Confidence;
        let sorted_here = by_playlists || by_key || by_confidence;
        let mut view = loaded.index.open_view(&ViewSpec {
            source,
            sort: query.sort.into(),
            // The sorts below start from the list's own order.
            descending: query.descending && !sorted_here,
            query: query.query.trim().to_owned(),
            filter: Default::default(),
        });
        if let Some((mut rows, members)) = joined {
            if matches!(SortColumn::from(query.sort), SortColumn::TrackNo) {
                if query.descending && !sorted_here {
                    rows.reverse();
                }
                view.rows = rows;
            } else {
                view.rows.retain(|row| members.contains(row));
            }
        }
        let mut numbers: Option<Vec<u32>> = None;
        if query.reviewed.is_some()
            || query.playlisted.is_some()
            || !query.genres.is_empty()
            || !query.ratings.is_empty()
        {
            let index = &loaded.index;
            let genres: HashSet<&str> = query.genres.iter().map(|genre| genre.trim()).collect();
            let keep: Vec<bool> = view
                .rows
                .iter()
                .map(|&row| {
                    (genres.is_empty() || genres.contains(index.genre_name(row).trim()))
                        && (query.ratings.is_empty() || query.ratings.contains(&index.rating[row as usize].min(5)))
                        && query.playlisted.is_none_or(|wanted| loaded.in_a_playlist(row as usize) == wanted)
                        && query.reviewed.is_none_or(|wanted| {
                            let reviewed = self
                                .grids
                                .get(&index.ids[row as usize].to_string())
                                .is_some_and(|state| state.reviewed);
                            reviewed == wanted
                        })
                })
                .collect();
            if numbered {
                numbers = Some((0..keep.len()).filter(|&at| keep[at]).map(|at| view.track_no_at(at)).collect());
            }
            let mut kept = keep.iter();
            view.rows.retain(|_| *kept.next().expect("one for each row"));
        }
        // Sorted here with each row's place in its playlist beside it, so the
        // number goes where the row does.
        let mut order: Vec<(u32, u32)> = if sorted_here {
            let number = |at: usize| numbers.as_ref().map_or_else(|| view.track_no_at(at), |numbers| numbers[at]);
            view.rows.iter().enumerate().map(|(at, &row)| (row, number(at))).collect()
        } else {
            Vec::new()
        };
        if by_playlists {
            let keys: HashMap<u32, String> = view
                .rows
                .iter()
                .map(|&row| (row, loaded.playlist_names(row as usize).join(", ").to_lowercase()))
                .collect();
            // Stable, so tracks in the same playlists keep the list's order.
            order.sort_by(|(a, _), (b, _)| {
                let (a, b) = (&keys[a], &keys[b]);
                // In none is an empty key: lowest, as for any other column.
                if query.descending {
                    b.cmp(a)
                } else {
                    a.cmp(b)
                }
            });
        }
        if by_confidence {
            let by_id = self.grids.ranks();
            let ranks: HashMap<u32, u8> = view
                .rows
                .iter()
                .filter_map(|&row| Some((row, *by_id.get(&loaded.index.ids[row as usize].to_string())?)))
                .collect();
            let of = |row: &u32| ranks.get(row).copied();
            // Stable, so tracks as sure as each other keep the list's order.
            order.sort_by(|(a, _), (b, _)| {
                let (a, b) = (of(a), of(b));
                let ordered = if query.descending { b.cmp(&a) } else { a.cmp(&b) };
                a.is_none().cmp(&b.is_none()).then(ordered)
            });
        }
        if by_key {
            // Keys sort as they're shown, not as they're stored: a library
            // holds `Am`, `G#m` and `8A` side by side. One that isn't a key
            // comes after the ones that are; a blank comes last.
            let keys: HashMap<u32, (u32, String)> = view
                .rows
                .iter()
                .map(|&row| {
                    let stored = loaded.index.key_name(row).trim();
                    let name = rbl_core::musickey::parse(stored).map_or_else(|| stored.to_owned(), |key| key.name());
                    (row, (rbl_index::key::camelot_rank(&name), name))
                })
                .collect();
            let camelot = query.sort == Sort::KeyCamelot;
            // Stable, so tracks in the same key keep the list's order.
            order.sort_by(|(a, _), (b, _)| {
                let ((a_rank, a), (b_rank, b)) = (&keys[a], &keys[b]);
                let known = (*a_rank == u32::MAX).cmp(&(*b_rank == u32::MAX));
                let ordered = if camelot { a_rank.cmp(b_rank) } else { Ordering::Equal }
                    .then_with(|| rbl_index::key::cmp_names(a, b));
                let ordered = if query.descending { ordered.reverse() } else { ordered };
                a.is_empty().cmp(&b.is_empty()).then(known).then(ordered)
            });
        }
        if sorted_here {
            view.rows = order.iter().map(|&(row, _)| row).collect();
            if numbered {
                numbers = Some(order.iter().map(|&(_, number)| number).collect());
            }
        }
        let duration_secs = view.rows.iter().map(|&row| u64::from(loaded.index.length_sec[row as usize])).sum();
        let listing = Arc::new(Listing { view, numbers, duration_secs });
        *cached = Some((reading, query.clone(), listing.clone()));
        Ok(listing)
    }

    /// The id of every track in a list, in its order: for selecting them all.
    pub fn track_ids(&self, query: &TrackQuery) -> AppResult<Vec<String>> {
        let loaded = self.loaded()?;
        let view = &self.open_view(&loaded, query)?.view;
        Ok(view.window(0, view.len()).iter().map(|&row| loaded.index.ids[row as usize].to_string()).collect())
    }

    /// How long these tracks are together, in seconds: the selection's length.
    pub fn duration_of(&self, track_ids: &[String]) -> AppResult<u64> {
        let loaded = self.loaded()?;
        let index = &loaded.index;
        Ok(track_ids
            .iter()
            .filter_map(|id| index.row_of(id))
            .map(|row| u64::from(index.length_sec[row as usize]))
            .sum())
    }

    /// Every artist, album or genre the collection's tracks have, the most
    /// used first: what to offer as one is typed.
    pub fn field_values(&self, field: &str) -> AppResult<Vec<String>> {
        let loaded = self.loaded()?;
        let index = &loaded.index;
        let name: fn(&rbl_index::Library, u32) -> &str = match field {
            "artist" => |index, row| index.artist_name(row),
            "album" => |index, row| index.album_name(row),
            "genre" => |index, row| index.genre_name(row),
            _ => return Err(AppError::Validation(format!("{field} has no names to offer"))),
        };
        let mut uses: HashMap<&str, usize> = HashMap::new();
        for row in 0..index.ids.len() as u32 {
            let name = name(index, row).trim();
            if !name.is_empty() {
                *uses.entry(name).or_default() += 1;
            }
        }
        let mut names: Vec<(&str, usize)> = uses.into_iter().collect();
        names.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        Ok(names.into_iter().map(|(name, _)| name.to_owned()).collect())
    }

    /// `limit` rows of a list from `offset`.
    pub fn tracks(&self, query: &TrackQuery, offset: usize, limit: usize) -> AppResult<TrackPage> {
        let loaded = self.loaded()?;
        let listing = self.open_view(&loaded, query)?;
        let view = &listing.view;
        let rows = view
            .window(offset, limit)
            .iter()
            .enumerate()
            .map(|(i, &row)| self.track_row(&loaded, row, listing.track_no_at(offset + i)))
            .collect();
        Ok(TrackPage { total: view.len(), duration_secs: listing.duration_secs, offset, rows })
    }

    /// Every track's id, in the collection's stored order.
    pub fn all_track_ids(&self) -> Vec<String> {
        let Ok(loaded) = self.loaded_or_read() else { return Vec::new() };
        loaded.index.ids.iter().map(ToString::to_string).collect()
    }

    /// The rows of these tracks, as a list shows them, numbered from 1 in
    /// the order given. Tracks no longer in the collection are left out.
    pub fn rows_of(&self, track_ids: &[String]) -> AppResult<Vec<TrackRow>> {
        let loaded = self.loaded()?;
        Ok(track_ids
            .iter()
            .filter_map(|id| loaded.index.row_of(id))
            .enumerate()
            .map(|(at, row)| self.track_row(&loaded, row, at as u32 + 1))
            .collect())
    }

    fn track_row(&self, loaded: &Loaded, row: u32, position: u32) -> TrackRow {
        let index = &loaded.index;
        let r = row as usize;
        let bpm = index.bpm_x100[r];
        TrackRow {
            id: index.ids[r].to_string(),
            position,
            title: index.title.get(r).to_owned(),
            artist: index.artist_name(row).to_owned(),
            album: index.album_name(row).to_owned(),
            genre: index.genre_name(row).to_owned(),
            key: index.key_name(row).to_owned(),
            bpm: (bpm > 0).then(|| f64::from(bpm) / 100.0),
            duration_secs: index.length_sec[r],
            rating: index.rating[r],
            color: index.color[r],
            date_added: index.date_added.get(r).to_owned(),
            format: file_type_name(index.file_type[r]),
            bitrate: index.bitrate[r],
            path: local_path(index.folder_path.get(r)),
            comment: index.comment.get(r).to_owned(),
            playlists: loaded.playlist_names(r),
            playlist_ids: loaded.playlist_ids(r),
            analysed: analyse::is_analysed(index.analysed[r]),
            grid: self.grids.get(&index.ids[r].to_string()),
            pending: false,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rbl_db::fixture::Shape;

    pub(crate) fn query(source: Source, sort: Sort) -> TrackQuery {
        TrackQuery {
            source,
            sort,
            descending: false,
            query: String::new(),
            reviewed: None,
            genres: Vec::new(),
            ratings: Vec::new(),
            playlisted: None,
            library: None,
        }
    }

    /// A fixture library with rekordbox's real schema, in a temp folder.
    pub(crate) fn fixture() -> (tempfile::TempDir, Collection) {
        let dir = tempfile::tempdir().unwrap();
        let location = rbl_db::fixture::build(dir.path(), Shape { tracks: 50, ..Shape::default() }).unwrap();
        let collection = Collection::new(dir.path().join("backups"));
        collection.load_from(location).unwrap();
        (dir, collection)
    }

    #[test]
    fn lists_every_id_of_a_list_in_its_order() {
        let (_dir, collection) = fixture();
        let q = query(Source::Collection, Sort::Title);
        let ids = collection.track_ids(&q).unwrap();
        let rows: Vec<String> = collection.tracks(&q, 0, 1000).unwrap().rows.into_iter().map(|r| r.id).collect();
        assert_eq!(ids.len(), collection.status().unwrap().tracks);
        assert_eq!(ids, rows);
    }

    #[test]
    fn lists_the_names_in_use_most_used_first() {
        let (_dir, collection) = fixture();
        let rows = collection.tracks(&query(Source::Collection, Sort::Title), 0, 1000).unwrap().rows;
        for field in ["artist", "album", "genre"] {
            let of = |r: &TrackRow| match field {
                "artist" => r.artist.trim().to_owned(),
                "album" => r.album.trim().to_owned(),
                _ => r.genre.trim().to_owned(),
            };
            let names = collection.field_values(field).unwrap();
            let uses = |name: &str| rows.iter().filter(|r| of(r) == name).count();
            let expected: std::collections::HashSet<String> = rows.iter().map(of).filter(|n| !n.is_empty()).collect();
            assert_eq!(names.iter().cloned().collect::<std::collections::HashSet<_>>(), expected);
            assert_eq!(names.len(), expected.len());
            assert!(names.windows(2).all(|pair| uses(&pair[0]) >= uses(&pair[1])));
        }
        assert!(collection.field_values("title").is_err());
    }

    #[test]
    fn lists_the_collection_in_pages() {
        let (_dir, collection) = fixture();
        let status = collection.status().unwrap();
        assert_eq!(status.tracks, 50);

        let q = query(Source::Collection, Sort::Title);
        let first = collection.tracks(&q, 0, 20).unwrap();
        assert_eq!(first.total, 50);
        assert_eq!(first.rows.len(), 20);
        let rest = collection.tracks(&q, 40, 20).unwrap();
        assert_eq!(rest.rows.len(), 10);

        let titles: Vec<_> = first.rows.iter().map(|r| r.title.to_lowercase()).collect();
        let mut sorted = titles.clone();
        sorted.sort();
        assert_eq!(titles, sorted);
    }

    #[test]
    fn search_narrows_the_list() {
        let (_dir, collection) = fixture();
        let all = collection.tracks(&query(Source::Collection, Sort::Title), 0, 1).unwrap();
        let title = all.rows[0].title.clone();
        let mut q = query(Source::Collection, Sort::Title);
        q.query = title.clone();
        let found = collection.tracks(&q, 0, 100).unwrap();
        assert!(found.total >= 1 && found.total <= all.total);
        assert!(found.rows.iter().any(|r| r.title == title));
    }

    #[test]
    fn filters_by_review_and_genre() {
        let (_dir, collection) = fixture();
        let all = collection.tracks(&query(Source::Collection, Sort::Title), 0, 100).unwrap();
        let picked: Vec<String> = all.rows.iter().take(3).map(|r| r.id.clone()).collect();
        collection.review_grids(&picked, true);

        let mut q = query(Source::Collection, Sort::Title);
        q.reviewed = Some(true);
        let reviewed = collection.tracks(&q, 0, 100).unwrap();
        assert_eq!(reviewed.rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>(), picked);
        q.reviewed = Some(false);
        assert_eq!(collection.tracks(&q, 0, 100).unwrap().total, all.total - 3);
        // Taking a review back shows at once, in a list already open.
        collection.review_grids(&picked[..1], false);
        assert_eq!(collection.tracks(&q, 0, 100).unwrap().total, all.total - 2);

        let genre = all.rows[0].genre.trim().to_owned();
        let mut q = query(Source::Collection, Sort::Title);
        q.genres = vec![genre.clone()];
        let found = collection.tracks(&q, 0, 100).unwrap();
        assert_eq!(found.total, all.rows.iter().filter(|r| r.genre.trim() == genre).count());
        assert!(found.total > 0 && found.rows.iter().all(|r| r.genre.trim() == genre));
        assert_eq!(collection.track_ids(&q).unwrap().len(), found.total);
    }

    #[test]
    fn filters_by_rating_and_adds_up_the_lengths() {
        let (_dir, collection) = fixture();
        let all = collection.tracks(&query(Source::Collection, Sort::Title), 0, 100).unwrap();
        assert_eq!(all.duration_secs, all.rows.iter().map(|r| u64::from(r.duration_secs)).sum::<u64>());
        let id = all.rows[0].id.clone();
        collection.edit(Edit::SetRating { track_id: id.clone(), stars: 4 }).unwrap();
        let all = collection.tracks(&query(Source::Collection, Sort::Title), 0, 100).unwrap();

        let mut q = query(Source::Collection, Sort::Title);
        q.ratings = vec![4];
        let found = collection.tracks(&q, 0, 100).unwrap();
        assert!(found.rows.iter().any(|r| r.id == id) && found.rows.iter().all(|r| r.rating == 4));
        assert_eq!(found.duration_secs, found.rows.iter().map(|r| u64::from(r.duration_secs)).sum::<u64>());
        q.ratings = vec![0, 4];
        let count = all.rows.iter().filter(|r| r.rating == 0 || r.rating == 4).count();
        assert_eq!(collection.tracks(&q, 0, 100).unwrap().total, count);
    }

    #[test]
    fn several_playlists_are_listed_as_one() {
        let (_dir, collection) = fixture();
        let nodes = collection.playlists().unwrap();
        let lists: Vec<&PlaylistNode> =
            nodes.iter().filter(|n| n.kind == PlaylistKind::Playlist && n.count.unwrap_or(0) > 0).take(2).collect();
        assert_eq!(lists.len(), 2, "two playlists with tracks");
        let of = |id: &str, sort| {
            let q = query(Source::Playlist { id: id.to_owned() }, sort);
            collection.tracks(&q, 0, 1000).unwrap().rows.into_iter().map(|r| r.id).collect::<Vec<_>>()
        };
        // One after the other, a track in both listed once.
        let mut expected = of(&lists[0].id, Sort::TrackNo);
        for id in of(&lists[1].id, Sort::TrackNo) {
            if !expected.contains(&id) {
                expected.push(id);
            }
        }
        let ids = lists.iter().map(|n| n.id.clone()).collect::<Vec<_>>();
        let both = collection.tracks(&query(Source::Playlists { ids: ids.clone() }, Sort::TrackNo), 0, 1000).unwrap();
        assert_eq!(both.rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>(), expected);
        assert_eq!(
            both.rows.iter().map(|r| r.position).collect::<Vec<_>>(),
            (1..=expected.len() as u32).collect::<Vec<_>>()
        );

        let by_title = collection.tracks(&query(Source::Playlists { ids }, Sort::Title), 0, 1000).unwrap();
        assert_eq!(by_title.total, expected.len());
        let titles: Vec<String> = by_title.rows.iter().map(|r| r.title.to_lowercase()).collect();
        assert!(titles.windows(2).all(|pair| pair[0] <= pair[1]));
        assert!(by_title.rows.iter().all(|r| expected.contains(&r.id)));
    }

    #[test]
    fn a_filtered_playlist_keeps_its_track_numbers() {
        let (_dir, collection) = fixture();
        let nodes = collection.playlists().unwrap();
        let node = nodes
            .iter()
            .find(|n| n.kind == PlaylistKind::Playlist && n.count.unwrap_or(0) > 1)
            .expect("a playlist with tracks");
        let mut q = query(Source::Playlist { id: node.id.clone() }, Sort::TrackNo);
        let all = collection.tracks(&q, 0, 1000).unwrap().rows;
        let last = all.last().unwrap();
        collection.review_grids(std::slice::from_ref(&last.id), true);
        q.reviewed = Some(true);
        let found = collection.tracks(&q, 0, 1000).unwrap().rows;
        assert!(found.iter().any(|r| r.id == last.id && r.position == last.position));
        assert!(found.iter().all(|r| r.id == last.id));
    }

    #[test]
    fn tracks_name_their_playlists_and_sort_by_them() {
        let (_dir, collection) = fixture();
        let nodes = collection.playlists().unwrap();
        let node = nodes
            .iter()
            .find(|n| n.kind == PlaylistKind::Playlist && n.count.unwrap_or(0) > 0)
            .expect("a playlist with tracks");
        let q = query(Source::Playlist { id: node.id.clone() }, Sort::TrackNo);
        for row in collection.tracks(&q, 0, 1000).unwrap().rows {
            assert!(row.playlists.contains(&node.name), "{} names {}", row.title, node.name);
            assert!(row.playlist_ids.contains(&node.id), "{} is in {}", row.title, node.name);
            assert_eq!(row.playlist_ids.len(), row.playlists.len());
        }

        let all = collection.tracks(&query(Source::Collection, Sort::Playlists), 0, 1000).unwrap();
        assert_eq!(all.total, 50);
        let keys: Vec<String> = all.rows.iter().map(|r| r.playlists.join(", ").to_lowercase()).collect();
        // Tracks in no playlist sort lowest: first going up...
        let none = keys.iter().take_while(|k| k.is_empty()).count();
        assert!(none > 0 && none < keys.len());
        assert!(keys.windows(2).all(|pair| pair[0] <= pair[1]));
        // ...and last coming down.
        let mut down = query(Source::Collection, Sort::Playlists);
        down.descending = true;
        let down: Vec<String> = collection
            .tracks(&down, 0, 1000)
            .unwrap()
            .rows
            .iter()
            .map(|r| r.playlists.join(", ").to_lowercase())
            .collect();
        assert!(down.windows(2).all(|pair| pair[0] >= pair[1]));
        assert!(down[down.len() - none..].iter().all(String::is_empty));

        // Filtered to tracks in a playlist, or in none.
        let mut q = query(Source::Collection, Sort::TrackNo);
        q.playlisted = Some(false);
        let loose = collection.tracks(&q, 0, 1000).unwrap();
        assert_eq!(loose.total, none);
        assert!(loose.rows.iter().all(|r| r.playlists.is_empty()));
        q.playlisted = Some(true);
        let listed = collection.tracks(&q, 0, 1000).unwrap();
        assert_eq!(listed.total, 50 - none);
        assert!(listed.rows.iter().all(|r| !r.playlists.is_empty()));

        let by_path = collection.tracks(&query(Source::Collection, Sort::Path), 0, 1000).unwrap();
        assert_eq!(by_path.total, 50);
    }

    #[test]
    fn playlists_list_their_tracks() {
        let (_dir, collection) = fixture();
        let nodes = collection.playlists().unwrap();
        for node in nodes.iter().filter(|n| n.kind == PlaylistKind::Playlist) {
            let q = query(Source::Playlist { id: node.id.clone() }, Sort::TrackNo);
            let page = collection.tracks(&q, 0, 1000).unwrap();
            assert_eq!(Some(page.total), node.count, "playlist {}", node.name);
        }
        // Children follow their parent, one level deeper.
        for (i, node) in nodes.iter().enumerate() {
            if let Some(parent) = &node.parent_id {
                let at = nodes.iter().position(|n| &n.id == parent).expect("parent listed");
                assert!(at < i);
                assert_eq!(nodes[at].depth + 1, node.depth);
            }
        }
    }

    #[test]
    fn unknown_playlist_is_an_error() {
        let (_dir, collection) = fixture();
        let q = query(Source::Playlist { id: "999999999".into() }, Sort::TrackNo);
        assert!(collection.tracks(&q, 0, 10).is_err());
    }

    /// Reads a copy of the installed rekordbox library; the original is only
    /// copied, never opened. Run with `cargo test live_collection -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_collection() {
        let installed = rbl_db::detect().expect("rekordbox library");
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("master.db");
        std::fs::copy(&installed.master_db, &copy).unwrap();
        let collection = Collection::new(dir.path().join("backups"));
        let status =
            collection.load_from(LibraryLocation { master_db: copy, is_real_install: false, ..installed }).unwrap();
        println!("{} tracks, {} playlists", status.tracks, status.playlists);

        let page = collection.tracks(&query(Source::Collection, Sort::Title), 0, 5).unwrap();
        assert_eq!(page.total, status.tracks);
        let analysed = collection
            .tracks(&query(Source::Collection, Sort::Bpm), 0, 100_000)
            .unwrap()
            .rows
            .iter()
            .filter(|r| r.bpm.is_some() && !r.key.is_empty())
            .count();
        println!("{analysed} with BPM and key");
        for node in collection.playlists().unwrap() {
            let q = query(Source::Playlist { id: node.id.clone() }, Sort::TrackNo);
            let total = collection.tracks(&q, 0, 1).unwrap().total;
            println!("{}{:?} ({total} tracks)", "  ".repeat(node.depth), node.kind);
        }
    }
}
