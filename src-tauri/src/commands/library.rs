use std::path::PathBuf;
use tauri::ipc::Response;
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::import::{self, ConsolidatePlan, LibrarySnapshot, LibraryStore, RelocateReport};
use crate::jobs::JobStore;
use crate::rekordbox::Collection;
use crate::state::{Job, TrackMetadata};

/// The tracks being tidied and what identifying them found.
#[tauri::command]
pub fn get_library(store: State<'_, LibraryStore>) -> LibrarySnapshot {
    store.snapshot()
}

/// Looks collection tracks up and proposes tags and a path for each.
#[tauri::command]
pub fn identify_tracks(app: AppHandle, track_ids: Vec<String>) -> AppResult<()> {
    import::identify(&app, track_ids)
}

/// Identifies the collection track a finished download became, to choose
/// its catalogue match. Returns the track's id, to show its proposal.
#[tauri::command]
pub fn identify_download(app: AppHandle, jobs: State<'_, JobStore>, id: Uuid) -> AppResult<String> {
    let job = jobs.get(id)?;
    let path = job.output_path.ok_or_else(|| AppError::Validation("It hasn't been downloaded yet".into()))?;
    let track_id = app.state::<Collection>().track_at(&path).ok_or_else(|| {
        AppError::Validation("It isn't in the collection yet: it goes in once rekordbox is closed".into())
    })?;
    import::identify(&app, vec![track_id.clone()])?;
    Ok(track_id)
}

/// The genres MusicBrainz has for a collection track, the likeliest first;
/// see [`import::genres`].
#[tauri::command]
pub async fn musicbrainz_genres(
    app: AppHandle,
    track_id: String,
    recording_id: Option<String>,
) -> AppResult<Vec<String>> {
    import::genres(&app, track_id, recording_id).await
}

/// Picks which catalogue entry a track is, or with no index, none of them.
#[tauri::command]
pub async fn choose_library_match(app: AppHandle, id: Uuid, index: Option<usize>) -> AppResult<()> {
    import::choose_match(&app, id, index).await
}

/// Sets the tags a track's proposal writes to ones typed by hand.
#[tauri::command]
pub fn edit_library_proposal(app: AppHandle, id: Uuid, metadata: TrackMetadata) -> AppResult<()> {
    import::edit_proposal(&app, id, metadata)
}

#[tauri::command]
pub fn apply_library_matches(app: AppHandle, ids: Vec<Uuid>) -> AppResult<()> {
    import::apply(&app, ids)
}

#[tauri::command]
pub fn cancel_library_task(app: AppHandle, store: State<'_, LibraryStore>) {
    store.cancel(&app);
}

/// Forgets what identifying found for these items.
#[tauri::command]
pub fn dismiss_library_items(app: AppHandle, store: State<'_, LibraryStore>, ids: Vec<Uuid>) {
    store.dismiss(&app, &ids);
}

#[tauri::command]
pub async fn change_music_dir(app: AppHandle, dir: PathBuf) -> AppResult<RelocateReport> {
    import::change_music_dir(&app, dir).await
}

/// Where the collection's files are: in each library folder, and elsewhere.
#[tauri::command]
pub async fn consolidate_plan(app: AppHandle) -> AppResult<ConsolidatePlan> {
    import::consolidate_plan(&app).await
}

/// Moves the collection's files in the `sources` places into the library
/// folder `target`; the tracks follow them.
#[tauri::command]
pub async fn consolidate_library(app: AppHandle, sources: Vec<PathBuf>, target: PathBuf) -> AppResult<RelocateReport> {
    import::consolidate(&app, sources, target).await
}

/// A file's artwork as raw image bytes; empty when it has none.
#[tauri::command]
pub async fn library_cover_art(app: AppHandle, path: PathBuf) -> AppResult<Response> {
    Ok(Response::new(import::cover_art(&app, path).await?))
}

/// A file's artwork as a small JPEG for the track list; empty when it has none.
#[tauri::command]
pub async fn library_cover_thumb(app: AppHandle, path: PathBuf) -> AppResult<Response> {
    Ok(Response::new(import::cover_thumb(&app, path).await?))
}

/// Downloads a collection track again; the track moves to the new file once
/// the download succeeds.
#[tauri::command]
pub async fn redownload_track(app: AppHandle, track_id: String) -> AppResult<Job> {
    import::redownload(&app, track_id).await
}
