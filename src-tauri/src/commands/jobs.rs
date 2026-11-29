use std::path::PathBuf;
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::jobs::{self, JobStore};
use crate::sources::youtube::{YtDlp, YtDlpInfo};
use crate::state::{Candidate, Job, JobStatus, TrackRequest, YoutubeMatch};

#[tauri::command]
pub fn list_jobs(store: State<'_, JobStore>) -> Vec<Job> {
    store.list()
}

/// `playlist_id` is a rekordbox playlist the track joins once it's downloaded.
#[tauri::command]
pub fn start_job(
    app: AppHandle,
    store: State<'_, JobStore>,
    track: TrackRequest,
    replaces: Option<PathBuf>,
    playlist_id: Option<String>,
) -> AppResult<Job> {
    let mut job = Job::new(track, replaces);
    job.playlist_id = playlist_id;
    store.insert(&app, job.clone());
    jobs::start(&app, job.id)?;
    Ok(job)
}

/// Downloads a track found on Soulseek, from its copies best first, into
/// the library and, once it's in the collection, `playlist_id`.
#[tauri::command]
pub fn start_found_job(
    app: AppHandle,
    store: State<'_, JobStore>,
    request: TrackRequest,
    sources: Vec<Candidate>,
    playlist_id: Option<String>,
) -> AppResult<Job> {
    if sources.is_empty() {
        return Err(AppError::Validation("That track has no copies to download".into()));
    }
    let mut job = Job::from_soulseek(request, sources);
    job.playlist_id = playlist_id;
    store.insert(&app, job.clone());
    jobs::start(&app, job.id)?;
    Ok(job)
}

/// Downloads a song found on YouTube Music.
#[tauri::command]
pub fn start_youtube_found_job(
    app: AppHandle,
    store: State<'_, JobStore>,
    request: TrackRequest,
    video: YoutubeMatch,
    playlist_id: Option<String>,
) -> AppResult<Job> {
    YtDlp::locate(None)?;
    let mut job = Job::from_youtube(request, video);
    job.playlist_id = playlist_id;
    store.insert(&app, job.clone());
    jobs::start(&app, job.id)?;
    Ok(job)
}

/// Re-runs a finished job from the start.
#[tauri::command]
pub fn retry_job(app: AppHandle, store: State<'_, JobStore>, id: Uuid) -> AppResult<()> {
    ensure_idle(&store, id)?;
    store.update(&app, id, |j| j.reset())?;
    jobs::start(&app, id)
}

/// Retries every job that found no source.
#[tauri::command]
pub fn retry_not_found_jobs(app: AppHandle, store: State<'_, JobStore>) -> AppResult<()> {
    let ids: Vec<Uuid> =
        store.read(|jobs| jobs.iter().filter(|j| j.status == JobStatus::NotFound).map(|j| j.id).collect());
    let ids: Vec<Uuid> = ids.into_iter().filter(|&id| !store.is_running(id)).collect();
    for id in ids {
        store.update(&app, id, |j| j.reset())?;
        jobs::start(&app, id)?;
    }
    Ok(())
}

/// Downloads a finished job's track again, replacing the file it points to.
/// For tracks skipped as already in the library, or a wrong file.
#[tauri::command]
pub fn redownload_job(app: AppHandle, store: State<'_, JobStore>, id: Uuid) -> AppResult<()> {
    ensure_idle(&store, id)?;
    store.update(&app, id, |j| {
        j.replaces = j.output_path.clone().or(j.replaces.take());
        j.reset();
    })?;
    jobs::start(&app, id)
}

#[tauri::command]
pub async fn cancel_job(app: AppHandle, id: Uuid) -> AppResult<()> {
    jobs::cancel(&app, id).await
}

/// Downloads a specific source the user picked from the job's candidates,
/// stopping the job's download if it's still under way.
#[tauri::command]
pub async fn download_candidate(app: AppHandle, id: Uuid, index: usize) -> AppResult<()> {
    jobs::start_candidate(&app, id, index).await
}

/// Downloads the track from YouTube Music: the match at `index`, or the best
/// ones a search finds. Stops the Soulseek download if it's still under way.
#[tauri::command]
pub async fn download_from_youtube(app: AppHandle, id: Uuid, index: Option<usize>) -> AppResult<()> {
    jobs::start_youtube(&app, id, index).await
}

/// The installed yt-dlp, or why it can't be used.
#[tauri::command]
pub async fn youtube_tool() -> AppResult<YtDlpInfo> {
    YtDlp::locate(None)?.info().await
}

#[tauri::command]
pub fn remove_job(app: AppHandle, store: State<'_, JobStore>, id: Uuid) -> AppResult<()> {
    store.remove(&app, id)
}

fn ensure_idle(store: &JobStore, id: Uuid) -> AppResult<()> {
    if store.is_running(id) {
        return Err(AppError::Validation("This download is already running".into()));
    }
    Ok(())
}
