use tauri::{AppHandle, State};

use crate::error::{AppError, AppResult};
use crate::search::youtube::{self, YoutubeFound};
use crate::search::{Query, Searches};
use crate::sources::Sources;
use crate::state::TrackRequest;

/// Starts searching Soulseek, stopping the last search. What's found
/// arrives as `search-update` events carrying the returned id.
#[tauri::command]
pub fn search_start(app: AppHandle, searches: State<'_, Searches>, query: Query) -> AppResult<u64> {
    searches.start(&app, query)
}

/// Stops a search; what it found so far stays.
#[tauri::command]
pub fn search_stop(searches: State<'_, Searches>, id: u64) {
    searches.stop(id);
}

/// YouTube Music's songs for the query: for tracks Soulseek doesn't have.
#[tauri::command]
pub async fn search_youtube(query: Query) -> AppResult<Vec<YoutubeFound>> {
    youtube::search(&query).await
}

/// Deezer's and MusicBrainz's entries for typed text, for choosing which
/// catalogue track a playlist entry is.
#[tauri::command]
pub async fn search_catalogue(sources: State<'_, Sources>, query: String) -> AppResult<Vec<TrackRequest>> {
    let query = query.trim();
    if query.is_empty() {
        return Err(AppError::Validation("Type an artist and track name".into()));
    }
    crate::autotag::search_catalogue(&sources, query).await
}

/// A fresh link to a Deezer track's 30-second clip, for when the one that
/// came with the track has expired. `None` if it has no clip.
#[tauri::command]
pub async fn track_preview(sources: State<'_, Sources>, deezer_id: u64) -> AppResult<Option<String>> {
    Ok(sources.deezer.track(deezer_id).await?.preview_url)
}
