//! Searching YouTube Music, for tracks Soulseek doesn't have. Its songs are
//! lossy (AAC), so it's only searched when asked.

use serde::Serialize;

use super::query::Query;
use crate::error::{AppError, AppResult};
use crate::sources::youtube::{YoutubeTrack, YtDlp};
use crate::state::{TrackRequest, YoutubeMatch};
use crate::text::tokens;

/// Songs looked at for a search.
const RESULTS: usize = 10;

/// A YouTube Music upload found for a search.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeFound {
    pub key: String,
    pub artist: String,
    pub title: String,
    pub album: String,
    pub length_secs: Option<u32>,
    pub video: YoutubeMatch,
    /// What a download of it starts from, before it's identified.
    pub request: TrackRequest,
}

/// YouTube Music's songs for `query` that pass its length filters, in
/// YouTube's order.
pub async fn search(query: &Query) -> AppResult<Vec<YoutubeFound>> {
    if query.is_empty() {
        return Err(AppError::Validation("Type what you're looking for".into()));
    }
    let ytdlp = YtDlp::locate(None)?;
    let ids = ytdlp.search(&query.youtube_text(), RESULTS).await?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut tracks = ytdlp.details(&ids).await?;
    // `details` answers in its own order; keep the search's.
    tracks.sort_by_key(|t| ids.iter().position(|id| *id == t.id));
    let excluded: Vec<String> = query.exclude.iter().flat_map(|w| tokens(w)).collect();
    Ok(tracks
        .into_iter()
        .filter(|t| {
            let len = t.duration_secs();
            let fits = |bound: Option<u32>, ok: fn(u32, u32) -> bool| match (bound, len) {
                (Some(b), Some(l)) => ok(l, b),
                _ => true,
            };
            fits(query.min_length_secs, |l, b| l >= b) && fits(query.max_length_secs, |l, b| l <= b)
        })
        .filter(|t| {
            let words = tokens(&format!("{} {}", t.title, t.track.as_deref().unwrap_or_default()));
            !excluded.iter().any(|w| words.contains(w))
        })
        .map(found)
        .collect())
}

fn found(track: YoutubeTrack) -> YoutubeFound {
    let title = track.track.clone().unwrap_or_else(|| track.title.clone());
    let artist = match &track.artists {
        Some(artists) if !artists.is_empty() => artists.join(", "),
        _ => track.channel.clone().unwrap_or_default(),
    };
    let album = track.album.clone().unwrap_or_default();
    let key = format!("yt:{}", track.id);
    let video = YoutubeMatch {
        video_id: track.id.clone(),
        title: title.clone(),
        channel: track.channel.clone(),
        url: track.url(),
        length_secs: track.duration_secs(),
        failed: false,
    };
    let request = TrackRequest {
        deezer_id: None,
        mb_recording_id: None,
        title: title.clone(),
        artist: artist.clone(),
        album: album.clone(),
        isrc: None,
        duration_secs: track.duration_secs().unwrap_or_default(),
        track_number: None,
        disc_number: None,
        release_date: None,
        cover_url: None,
        cover_xl_url: None,
        preview_url: None,
        source_key: Some(key.clone()),
    };
    YoutubeFound { key, artist, title, album, length_secs: track.duration_secs(), video, request }
}
