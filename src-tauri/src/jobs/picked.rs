//! Downloading a track picked from search results: the file the user chose
//! is what they get, bootleg or not. While it downloads, it's looked up in
//! the catalogues; a sure match tags it, anything less leaves it tagged as
//! the file says, with the catalogue entries it might be kept on the job
//! for the user to choose between later.

use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};
use tracing::{info, warn};
use uuid::Uuid;

use super::pipeline::{complete, fetch};
use super::{youtube, JobStore};
use crate::autotag::{self, TrackHint};
use crate::error::{AppError, AppResult};
use crate::library::{self, TagMode};
use crate::soulseek::can_save;
use crate::sources::Sources;
use crate::state::{Identification, JobOrigin, JobStatus, TrackMetadata, TrackRequest, Verdict};

/// Copies of a Soulseek track tried in turn before giving up.
const MAX_AUTO_ATTEMPTS: usize = 5;

/// Downloads a picked track: the copy at `only` if given, else its copies
/// best first until one works. Then identifies, tags and files it.
pub async fn run(app: &AppHandle, id: Uuid, only: Option<usize>) -> AppResult<()> {
    let store = app.state::<JobStore>();
    let job = store.get(id)?;
    let sources = app.state::<Sources>();

    // What the file's name says it is, looked up while it downloads.
    let known = job.identification.clone();
    let hint = TrackHint::from(&job.request);
    let identifying = async {
        match known {
            Some(found) => found,
            None => autotag::identify(&sources, &hint).await.unwrap_or_else(|e| {
                warn!("Job {id}: identifying “{}” failed: {e}", job.request.title);
                Identification::default()
            }),
        }
    };
    let fetching = async {
        match job.origin {
            JobOrigin::Youtube => youtube::fetch(app, id, only.unwrap_or(0)).await,
            _ => fetch_soulseek(app, id, only).await,
        }
    };
    let (mut found, fetched) = tokio::join!(identifying, fetching);
    let path = fetched?;

    let result = file(app, id, &job.request, &path, &mut found).await;
    if job.origin == JobOrigin::Youtube {
        youtube::clear_staging(app, id);
    }
    result
}

/// Tries the job's Soulseek copies in turn, or just the one at `only`.
async fn fetch_soulseek(app: &AppHandle, id: Uuid, only: Option<usize>) -> AppResult<PathBuf> {
    let candidates = app.state::<JobStore>().get(id)?.candidates;
    let order: Vec<usize> = match only {
        Some(index) => vec![index],
        None => (0..candidates.len())
            .filter(|&i| !candidates[i].failed && can_save(&candidates[i].filename))
            .take(MAX_AUTO_ATTEMPTS)
            .collect(),
    };
    let mut last_error = None;
    let tried = order.len();
    for index in order {
        match fetch(app, id, index).await {
            Ok(path) => return Ok(path),
            // Soulseek is gone, which says nothing of the other copies.
            Err(e @ (AppError::SoulseekNotReady | AppError::SoulseekFailed(_))) => return Err(e),
            Err(e) => {
                warn!("Job {id}: copy {index} failed: {e}");
                last_error = Some(e);
            }
        }
    }
    Err(match last_error {
        Some(e) if tried > 1 => AppError::Validation(format!("Tried {tried} copies without success. Last error: {e}")),
        Some(e) => e,
        None => AppError::Validation("No copies left to try: pick one from the list".into()),
    })
}

/// Identifies the downloaded file, then tags and files it.
async fn file(
    app: &AppHandle,
    id: Uuid,
    request: &TrackRequest,
    path: &Path,
    found: &mut Identification,
) -> AppResult<()> {
    let store = app.state::<JobStore>();
    let sources = app.state::<Sources>();
    let own = own_metadata(path, request).await;
    // Its tags may say more than its name did.
    if found.verdict != Verdict::Sure {
        let from_tags = TrackHint::from(&own);
        if from_tags.title != request.title || from_tags.artist != request.artist {
            store.update(app, id, |j| j.status = JobStatus::Identifying)?;
            match autotag::identify(&sources, &from_tags).await {
                Ok(again) if again.verdict == Verdict::Sure || found.candidates.is_empty() => *found = again,
                Ok(_) => {}
                Err(e) => warn!("Job {id}: identifying by its tags failed: {e}"),
            }
        }
    }
    let meta = match found.sure() {
        Some(candidate) => autotag::metadata_with_file(&sources, &candidate.request, &own).await,
        None => own,
    };
    info!("Job {id}: identified as {:?} with {} candidates", found.verdict, found.candidates.len());
    store.update(app, id, |j| {
        j.identification = Some(found.clone());
        j.metadata = Some(meta.clone());
    })?;
    // Picking another copy of a finished download, or downloading it again,
    // replaces its file.
    let replaces = store.get(id)?.replaces;
    // Its own tags are kept: what's there is all there is for a bootleg,
    // and a DJ's copy may carry its key and tempo.
    complete(app, id, path.to_path_buf(), meta, replaces, TagMode::Merge, |_| {}).await
}

/// What the file says it is: its tags, or what its name said where it has
/// none. Its length is read from the audio.
async fn own_metadata(path: &Path, request: &TrackRequest) -> TrackMetadata {
    let reading = path.to_path_buf();
    let scanned = library::blocking(move || library::read_file(&reading)).await;
    let mut meta = TrackMetadata::from_request(request);
    // The folder a peer keeps a file in isn't an album.
    meta.album = String::new();
    let Ok(scanned) = scanned else { return meta };
    let tags = scanned.tags;
    let pick = |tag: Option<String>, fallback: String| tag.filter(|t| !t.trim().is_empty()).unwrap_or(fallback);
    meta.title = pick(tags.title, meta.title);
    meta.artist = pick(tags.artist, meta.artist);
    meta.album = pick(tags.album, meta.album);
    meta.album_artist = pick(tags.album_artist, meta.artist.clone());
    meta.track_number = tags.track_number;
    meta.disc_number = tags.disc_number;
    meta.date = tags.date;
    meta.isrc = tags.isrc;
    meta.duration_ms = scanned.duration_secs.map(|s| s * 1000).or(meta.duration_ms.filter(|ms| *ms > 0));
    meta
}
