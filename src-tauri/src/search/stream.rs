//! A Soulseek search under way. Peers take up to a minute to answer, so
//! what's found is sent to the frontend as it arrives, as `search-update`
//! events, the latest each time holding everything found so far.

use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::async_runtime::JoinHandle;
use tauri::{AppHandle, Emitter, Manager};
use tracing::info;

use super::group::{group, Found, FoundTrack};
use super::query::Query;
use super::score;
use crate::error::{AppError, AppResult};
use crate::soulseek::types::SearchResponse;
use crate::soulseek::{can_save, Soulseek};
use crate::state::{Settings, SettingsState};

/// How long a search waits for Soulseek to connect.
const ONLINE_WAIT: Duration = Duration::from_secs(20);

/// What a search has found so far.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchUpdate {
    pub id: u64,
    /// Peers that answered. None at the end means the search was likely
    /// dropped: peers ignore searches naming some artists.
    pub peers: usize,
    /// Files that passed the search's filters.
    pub files: usize,
    pub tracks: Vec<FoundTrack>,
    /// Nothing more will arrive.
    pub done: bool,
    pub error: Option<String>,
}

/// The searches running, one at a time: a new one stops the last.
#[derive(Default)]
pub struct Searches {
    next: AtomicU64,
    running: Mutex<HashMap<u64, JoinHandle<()>>>,
}

impl Searches {
    /// Starts searching Soulseek for `query`, stopping any search already
    /// running. Returns the id its updates carry.
    pub fn start(&self, app: &AppHandle, query: Query) -> AppResult<u64> {
        if query.is_empty() {
            return Err(AppError::Validation("Type what you're looking for".into()));
        }
        self.stop_all();
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let task_app = app.clone();
        let task = tauri::async_runtime::spawn(async move {
            let update = match run(&task_app, id, &query).await {
                Ok(update) => update,
                Err(e) => {
                    SearchUpdate { id, peers: 0, files: 0, tracks: Vec::new(), done: true, error: Some(e.to_string()) }
                }
            };
            let _ = task_app.emit("search-update", &update);
            task_app.state::<Searches>().running.lock().expect("searches lock poisoned").remove(&id);
        });
        self.running.lock().expect("searches lock poisoned").insert(id, task);
        Ok(id)
    }

    /// Stops a search; what it found stays with the frontend.
    pub fn stop(&self, id: u64) {
        if let Some(task) = self.running.lock().expect("searches lock poisoned").remove(&id) {
            task.abort();
        }
    }

    fn stop_all(&self) {
        for (_, task) in self.running.lock().expect("searches lock poisoned").drain() {
            task.abort();
        }
    }
}

async fn run(app: &AppHandle, id: u64, query: &Query) -> AppResult<SearchUpdate> {
    let client = app.state::<Soulseek>().wait_until_online(ONLINE_WAIT).await?;
    let settings = app.state::<SettingsState>().snapshot();
    let text = query.soulseek_text();
    let emitter = app.clone();
    let (q, s) = (query.clone(), settings.clone());
    let responses = client
        .search_with_updates(&text, move |responses| {
            let _ = emitter.emit("search-update", &results(id, &responses, &q, &s, false));
        })
        .await?;
    let update = results(id, &responses, query, &settings, true);
    info!("Search '{text}': {} peers, {} files, {} tracks", update.peers, update.files, update.tracks.len());
    Ok(update)
}

/// The files peers have answered with that pass `query`'s filters, by track.
pub fn results(id: u64, responses: &[SearchResponse], query: &Query, settings: &Settings, done: bool) -> SearchUpdate {
    let filters = query.filters();
    let mut found = Vec::new();
    for response in responses {
        for file in &response.files {
            let Some(format) = score::detect_format(file) else { continue };
            // Lossless formats the user turned off aren't wanted in the library.
            if format.is_lossless() && !settings.formats.contains(&format) {
                continue;
            }
            if filters.check(file, format).is_err() || !can_save(&file.filename) {
                continue;
            }
            let quality = score::quality(response, file, format, settings);
            found.push(Found::new(score::candidate(response, file, format, quality)));
        }
    }
    let files = found.len();
    SearchUpdate { id, peers: responses.len(), files, tracks: group(found, &filters.words), done, error: None }
}
