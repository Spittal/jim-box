//! How good a copy of a file is to download, whatever track it is: its
//! format and quality, and how soon its peer is likely to send it. Searches
//! by metadata add how well the file matches on top (see `jobs::ranking`).

use crate::soulseek::types::{SearchFile, SearchResponse};
use crate::state::{AudioFormat, Candidate, Settings};

/// The format a file is in, from its extension, or `None` if it isn't audio
/// we can file.
pub fn detect_format(file: &SearchFile) -> Option<AudioFormat> {
    let ext = file.filename.rsplit('.').next()?.to_ascii_lowercase();
    match ext.as_str() {
        "flac" => Some(AudioFormat::Flac),
        "aif" | "aiff" | "aifc" => Some(AudioFormat::Aiff),
        "wav" => Some(AudioFormat::Wav),
        // .m4a is usually lossy AAC; only lossless ALAC reports a bit depth or a
        // bitrate far above AAC's range.
        "m4a" | "alac" if file.bit_depth.is_some() || file.bit_rate.is_some_and(|b| b >= 500) => {
            Some(AudioFormat::Alac)
        }
        "m4a" => Some(AudioFormat::Aac),
        "mp3" => Some(AudioFormat::Mp3),
        "ogg" => Some(AudioFormat::Vorbis),
        "opus" => Some(AudioFormat::Opus),
        _ => None,
    }
}

/// Splits a Soulseek path (usually Windows-style) into its directory and file name.
pub fn split_path(filename: &str) -> (&str, &str) {
    match filename.rfind(['\\', '/']) {
        Some(i) => (&filename[..i], &filename[i + 1..]),
        None => ("", filename),
    }
}

/// The score for a copy's quality and its peer's availability: lossless
/// before lossy, higher bitrates, hi-res if preferred, free slots, short
/// queues and fast peers.
pub fn quality(response: &SearchResponse, file: &SearchFile, format: AudioFormat, settings: &Settings) -> i64 {
    let mut score = format.preference();
    if !format.is_lossless() {
        score += match file.bit_rate {
            Some(kbps) => (kbps.min(320) / 8) as i64,
            None => -20,
        };
    }
    let hi_res = file.bit_depth.is_some_and(|b| b > 16) || file.sample_rate.is_some_and(|r| r > 48_000);
    if settings.prefer_hi_res && hi_res {
        score += 30;
    }
    if response.has_free_upload_slot {
        score += 40;
    }
    score -= response.queue_length.min(50) as i64;
    score += (response.upload_speed / 100_000).min(30) as i64;
    score
}

/// A file as a source to download, with its score.
pub fn candidate(response: &SearchResponse, file: &SearchFile, format: AudioFormat, score: i64) -> Candidate {
    Candidate {
        username: response.username.clone(),
        filename: file.filename.clone(),
        size: file.size,
        format,
        bit_depth: file.bit_depth,
        sample_rate: file.sample_rate,
        bit_rate: file.bit_rate,
        length_secs: file.length,
        has_free_upload_slot: response.has_free_upload_slot,
        queue_length: response.queue_length,
        upload_speed: response.upload_speed,
        score,
        failed: false,
        rejected: None,
    }
}

/// Best first, keeping at most `max`.
pub fn sort_and_cap(candidates: &mut Vec<Candidate>, max: usize) {
    candidates.sort_by(|a, b| b.score.cmp(&a.score));
    candidates.truncate(max);
}
