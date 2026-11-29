use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

use super::{now_ms, AudioFormat, Identification, TrackMetadata, TrackRequest};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobStatus {
    Queued,
    Identifying,
    Searching,
    /// No peer answered any search; searching again at `retry_at`.
    Waiting,
    Downloading,
    Tagging,
    Completed,
    /// Nothing usable was found: no lossless or lossy file on Soulseek,
    /// nor a match on YouTube Music.
    NotFound,
    Failed,
    Cancelled,
}

impl JobStatus {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Completed | Self::NotFound | Self::Failed | Self::Cancelled)
    }
}

/// A Soulseek file that could satisfy a job, with its ranking score.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub username: String,
    pub filename: String,
    pub size: u64,
    pub format: AudioFormat,
    pub bit_depth: Option<u32>,
    pub sample_rate: Option<u32>,
    /// Kilobits per second, as the peer reports it.
    #[serde(default)]
    pub bit_rate: Option<u32>,
    pub length_secs: Option<u32>,
    pub has_free_upload_slot: bool,
    pub queue_length: u64,
    pub upload_speed: u64,
    pub score: i64,
    /// Set once a download attempt from this candidate has failed.
    #[serde(default)]
    pub failed: bool,
    /// Why the file failed a check, for files offered only for manual picking.
    #[serde(default)]
    pub rejected: Option<String>,
}

/// Where a job looks for the track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobSource {
    #[default]
    Soulseek,
    /// YouTube Music, when no Soulseek file works, or picked by hand. Lossy.
    Youtube,
}

/// How a job came to be, which decides how it finds its file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobOrigin {
    /// A catalogue track (a playlist entry, an upgrade): Soulseek is
    /// searched for it by its metadata, then YouTube Music.
    #[default]
    Catalogue,
    /// A track found by searching Soulseek: its copies are the candidates,
    /// tried in turn, and it's identified once downloaded.
    Soulseek,
    /// A song found by searching YouTube Music: its one match, identified
    /// once downloaded.
    Youtube,
}

impl JobOrigin {
    /// Picked from search results, rather than searched for.
    pub fn is_picked(self) -> bool {
        self != Self::Catalogue
    }
}

/// The YouTube Music upload a job downloaded, or is downloading.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeSource {
    pub video_id: String,
    pub title: String,
    pub channel: Option<String>,
    pub url: String,
    pub length_secs: Option<u32>,
    /// kbps once downloaded: about 256 with Premium cookies, else 128.
    pub bit_rate: Option<u32>,
    /// Why it was downloaded signed out though a browser is chosen to sign
    /// in with: yt-dlp couldn't read that browser's cookies.
    #[serde(default)]
    pub cookies_error: Option<String>,
}

/// A YouTube Music upload that matched the job's track, to download
/// automatically or pick by hand.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YoutubeMatch {
    pub video_id: String,
    pub title: String,
    pub channel: Option<String>,
    pub url: String,
    pub length_secs: Option<u32>,
    /// Set once downloading it has failed.
    #[serde(default)]
    pub failed: bool,
}

impl YoutubeMatch {
    pub fn source(&self) -> YoutubeSource {
        YoutubeSource {
            video_id: self.video_id.clone(),
            title: self.title.clone(),
            channel: self.channel.clone(),
            url: self.url.clone(),
            length_secs: self.length_secs,
            bit_rate: None,
            cookies_error: None,
        }
    }
}

/// One Soulseek search a job ran, so a "not found" can be told apart from
/// "nobody answered".
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchAttempt {
    pub query: String,
    /// Peers that responded.
    pub peers: usize,
    /// Files that passed format, title, version and length checks.
    pub usable: usize,
    /// Lossless files with the right title that failed a check.
    #[serde(default)]
    pub rejected: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransferProgress {
    pub bytes_transferred: u64,
    pub size: u64,
    /// Bytes per second.
    pub speed: f64,
    pub place_in_queue: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: Uuid,
    #[serde(default)]
    pub origin: JobOrigin,
    pub request: TrackRequest,
    /// For a picked track, what identifying its file found: the catalogue
    /// entries it might be. Set once it's downloaded.
    #[serde(default)]
    pub identification: Option<Identification>,
    pub metadata: Option<TrackMetadata>,
    pub status: JobStatus,
    pub candidates: Vec<Candidate>,
    #[serde(default)]
    pub searches: Vec<SearchAttempt>,
    pub active_candidate: Option<usize>,
    /// Set while a Soulseek transfer is in flight: the client's token for it.
    pub transfer_id: Option<String>,
    pub progress: Option<TransferProgress>,
    /// When a `Waiting` job searches again, in ms since the epoch.
    #[serde(default)]
    pub retry_at: Option<u64>,
    pub output_path: Option<PathBuf>,
    /// A lossy library file this download upgrades; moved to the Trash on success.
    #[serde(default)]
    pub replaces: Option<PathBuf>,
    /// Completed without downloading because `output_path` already had this track.
    #[serde(default)]
    pub already_in_library: bool,
    /// The rekordbox playlist (its id) the track joins once it's in the collection.
    #[serde(default)]
    pub playlist_id: Option<String>,
    pub error: Option<String>,
    #[serde(default)]
    pub source: JobSource,
    /// Set while and after downloading from YouTube Music.
    #[serde(default)]
    pub youtube: Option<YoutubeSource>,
    /// The YouTube Music uploads found for the track, best first. Searched
    /// once no Soulseek file works, or by hand.
    #[serde(default)]
    pub youtube_matches: Vec<YoutubeMatch>,
    pub created_at: u64,
    pub updated_at: u64,
}

impl Job {
    pub fn new(request: TrackRequest, replaces: Option<PathBuf>) -> Self {
        let now = now_ms();
        Self {
            id: Uuid::new_v4(),
            origin: JobOrigin::Catalogue,
            request,
            identification: None,
            metadata: None,
            status: JobStatus::Queued,
            candidates: Vec::new(),
            searches: Vec::new(),
            active_candidate: None,
            transfer_id: None,
            progress: None,
            retry_at: None,
            output_path: None,
            replaces,
            already_in_library: false,
            playlist_id: None,
            error: None,
            source: JobSource::Soulseek,
            youtube: None,
            youtube_matches: Vec::new(),
            created_at: now,
            updated_at: now,
        }
    }

    /// A download of a track found on Soulseek, from its copies, best first.
    pub fn from_soulseek(request: TrackRequest, sources: Vec<Candidate>) -> Self {
        Self { origin: JobOrigin::Soulseek, candidates: sources, ..Self::new(request, None) }
    }

    /// A download of a song found on YouTube Music.
    pub fn from_youtube(request: TrackRequest, video: YoutubeMatch) -> Self {
        Self {
            origin: JobOrigin::Youtube,
            source: JobSource::Youtube,
            youtube_matches: vec![video],
            ..Self::new(request, None)
        }
    }

    /// Clear per-attempt state so the job can be run again. Metadata is
    /// resolved afresh too, so matching fixes apply to retries. A picked
    /// track keeps the copies it was found with, to try again.
    pub fn reset(&mut self) {
        self.status = JobStatus::Queued;
        self.metadata = None;
        self.identification = None;
        if self.origin.is_picked() {
            self.candidates.iter_mut().for_each(|c| c.failed = false);
            self.youtube_matches.iter_mut().for_each(|m| m.failed = false);
        } else {
            self.candidates.clear();
            self.youtube_matches.clear();
        }
        self.searches.clear();
        self.already_in_library = false;
        self.active_candidate = None;
        self.transfer_id = None;
        self.progress = None;
        self.retry_at = None;
        self.output_path = None;
        self.error = None;
        self.source = if self.origin == JobOrigin::Youtube { JobSource::Youtube } else { JobSource::Soulseek };
        self.youtube = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> TrackRequest {
        serde_json::from_value(serde_json::json!({
            "title": "Losing It (Chris Lake Bootleg)",
            "artist": "Fisher",
            "album": "",
            "isrc": null,
            "durationSecs": 362,
            "trackNumber": null,
            "discNumber": null,
            "releaseDate": null,
            "coverUrl": null,
            "coverXlUrl": null
        }))
        .unwrap()
    }

    #[test]
    fn jobs_saved_before_origins_load_as_catalogue_jobs() {
        let mut saved = serde_json::to_value(Job::new(request(), None)).unwrap();
        let fields = saved.as_object_mut().unwrap();
        fields.remove("origin");
        fields.remove("identification");
        let job: Job = serde_json::from_value(saved).unwrap();
        assert_eq!(job.origin, JobOrigin::Catalogue);
        assert!(job.identification.is_none());
        assert!(job.request.source_key.is_none());
    }

    #[test]
    fn retrying_a_picked_track_keeps_its_copies() {
        let copy = Candidate {
            username: "peer".into(),
            filename: r"x\Fisher - Losing It (Chris Lake Bootleg).mp3".into(),
            size: 1,
            format: AudioFormat::Mp3,
            bit_depth: None,
            sample_rate: None,
            bit_rate: Some(320),
            length_secs: Some(362),
            has_free_upload_slot: true,
            queue_length: 0,
            upload_speed: 0,
            score: 1,
            failed: true,
            rejected: None,
        };
        let mut job = Job::from_soulseek(request(), vec![copy]);
        job.identification = Some(Identification::default());
        job.reset();
        assert_eq!(job.candidates.len(), 1);
        assert!(!job.candidates[0].failed);
        assert!(job.identification.is_none());

        let mut catalogue = Job::new(request(), None);
        catalogue.candidates = job.candidates.clone();
        catalogue.reset();
        assert!(catalogue.candidates.is_empty());
    }
}
