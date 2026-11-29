//! Many peers share the same track: their files are put together as one
//! result, the copies best first. Files are the same track when their paths
//! name the same artist, title and version and their lengths agree, so an
//! original and its bootleg stay apart.

use serde::Serialize;
use std::collections::HashMap;

use super::parse::{parse, ParsedFile};
use crate::state::{Candidate, TrackRequest};
use crate::text::{lead_artist, normalize, tokens, version_words};

/// Lengths within this many seconds are the same cut of a track.
const SAME_LENGTH_SECS: u32 = 4;
/// Results shown, and copies kept for each.
pub const MAX_TRACKS: usize = 100;
pub const MAX_SOURCES: usize = 40;

/// One track found on Soulseek, and every copy of it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundTrack {
    /// Identifies it across updates of the same search, and its download.
    pub key: String,
    pub artist: String,
    /// With its version: "Losing It (Chris Lake Bootleg)".
    pub title: String,
    pub album: String,
    pub length_secs: Option<u32>,
    /// Peers sharing it.
    pub peers: usize,
    /// Best first.
    pub sources: Vec<Candidate>,
    /// What a download of it starts from, before it's identified.
    pub request: TrackRequest,
}

/// A file that passed the search's filters, as a copy of a track.
pub struct Found {
    pub parsed: ParsedFile,
    pub candidate: Candidate,
}

impl Found {
    pub fn new(candidate: Candidate) -> Self {
        Self { parsed: parse(&candidate.filename), candidate }
    }
}

/// Puts files together by track, the tracks most relevant to `words`
/// first, then the most shared, then the best copy.
pub fn group(files: Vec<Found>, words: &[String]) -> Vec<FoundTrack> {
    let mut by_name: HashMap<String, Vec<Found>> = HashMap::new();
    for file in files {
        by_name.entry(name_key(&file.parsed)).or_default().push(file);
    }
    let mut tracks: Vec<(usize, FoundTrack)> = by_name
        .into_iter()
        .flat_map(|(name, files)| by_length(files).into_iter().map(move |cut| (name.clone(), cut)))
        .map(|(name, cut)| {
            let track = track(&name, cut);
            (relevance(&track, words), track)
        })
        .collect();
    tracks.sort_by(|(ra, a), (rb, b)| {
        rb.cmp(ra).then(b.peers.cmp(&a.peers)).then(b.sources[0].score.cmp(&a.sources[0].score)).then(a.key.cmp(&b.key))
    });
    tracks.truncate(MAX_TRACKS);
    tracks.into_iter().map(|(_, t)| t).collect()
}

/// Same artist, title and version, however each file spells them.
fn name_key(parsed: &ParsedFile) -> String {
    let (name, _) = parsed.split_title();
    format!(
        "{}|{}|{}",
        normalize(lead_artist(&parsed.artist)).replace(' ', ""),
        tokens(&name).concat(),
        version_words(&parsed.title).concat()
    )
}

/// Splits files of one name into cuts of different lengths. Files that
/// don't say their length go with the most shared cut.
fn by_length(files: Vec<Found>) -> Vec<Vec<Found>> {
    let (mut timed, untimed): (Vec<Found>, Vec<Found>) =
        files.into_iter().partition(|f| f.candidate.length_secs.is_some());
    timed.sort_by_key(|f| f.candidate.length_secs);
    let mut cuts: Vec<Vec<Found>> = Vec::new();
    for file in timed {
        let len = file.candidate.length_secs.unwrap_or_default();
        match cuts.last_mut() {
            Some(cut) if cut[0].candidate.length_secs.unwrap_or_default().abs_diff(len) <= SAME_LENGTH_SECS => {
                cut.push(file)
            }
            _ => cuts.push(vec![file]),
        }
    }
    match cuts.iter_mut().max_by_key(|cut| cut.len()) {
        Some(cut) => cut.extend(untimed),
        None if !untimed.is_empty() => cuts.push(untimed),
        None => {}
    }
    cuts
}

fn track(name: &str, files: Vec<Found>) -> FoundTrack {
    // The spelling most files use, the best copy's on a tie.
    let mut files = files;
    files.sort_by(|a, b| b.candidate.score.cmp(&a.candidate.score));
    let artist = most_common(files.iter().map(|f| f.parsed.artist.as_str()));
    let title = most_common(files.iter().map(|f| f.parsed.title.as_str()));
    let album = most_common(files.iter().map(|f| f.parsed.album.as_str()));
    let mut lengths: Vec<u32> = files.iter().filter_map(|f| f.candidate.length_secs).collect();
    lengths.sort_unstable();
    let length_secs = lengths.get(lengths.len() / 2).copied();
    let key = format!("slsk:{name}|{}", length_secs.unwrap_or_default());

    let mut peers: Vec<&str> = files.iter().map(|f| f.candidate.username.as_str()).collect();
    peers.sort_unstable();
    peers.dedup();
    let peers = peers.len();

    let mut sources: Vec<Candidate> = files.into_iter().map(|f| f.candidate).collect();
    sources.truncate(MAX_SOURCES);
    let request = TrackRequest {
        deezer_id: None,
        mb_recording_id: None,
        title: title.clone(),
        artist: artist.clone(),
        album: album.clone(),
        isrc: None,
        duration_secs: length_secs.unwrap_or_default(),
        track_number: None,
        disc_number: None,
        release_date: None,
        cover_url: None,
        cover_xl_url: None,
        preview_url: None,
        source_key: Some(key.clone()),
    };
    FoundTrack { key, artist, title, album, length_secs, peers, sources, request }
}

/// The most frequent non-empty value, the first seen on a tie.
fn most_common<'a>(values: impl Iterator<Item = &'a str>) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for value in values.filter(|v| !v.is_empty()) {
        match counts.iter_mut().find(|(v, _)| *v == value) {
            Some((_, n)) => *n += 1,
            None => counts.push((value, 1)),
        }
    }
    // `max_by_key` keeps the last of equals; the first seen is the best copy's.
    counts.iter().rev().max_by_key(|(_, n)| *n).map(|(v, _)| v.to_string()).unwrap_or_default()
}

/// How many of the searched words the track's artist and title have, as
/// against only its folders.
fn relevance(track: &FoundTrack, words: &[String]) -> usize {
    let named = tokens(&format!("{} {}", track.artist, track.title));
    words.iter().filter(|w| named.contains(w)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AudioFormat;

    fn found(user: &str, filename: &str, length: u32, score: i64) -> Found {
        Found::new(Candidate {
            username: user.into(),
            filename: filename.into(),
            size: 1,
            format: AudioFormat::Flac,
            bit_depth: None,
            sample_rate: None,
            bit_rate: None,
            length_secs: Some(length),
            has_free_upload_slot: true,
            queue_length: 0,
            upload_speed: 0,
            score,
            failed: false,
            rejected: None,
        })
    }

    #[test]
    fn groups_copies_and_keeps_versions_apart() {
        let words = vec!["fisher".to_string(), "losing".to_string()];
        let tracks = group(
            vec![
                found("a", r"x\Fisher - Losing It.flac", 240, 10),
                found("b", r"y\FISHER - Losing It.flac", 241, 50),
                found("c", r"z\Fisher - Losing It (Chris Lake Bootleg).mp3", 362, 5),
                found("d", r"z\Fisher - Losing It (Extended Mix).flac", 360, 5),
                found("e", r"w\Fisher - Losing It.flac", 362, 5),
            ],
            &words,
        );
        let summary: Vec<(&str, Option<u32>, usize)> =
            tracks.iter().map(|t| (t.title.as_str(), t.length_secs, t.peers)).collect();
        assert_eq!(summary.len(), 4);
        assert_eq!(summary[0], ("Losing It", Some(241), 2));
        assert_eq!(tracks[0].sources[0].username, "b");
        assert!(summary.contains(&("Losing It (Chris Lake Bootleg)", Some(362), 1)));
        // Same name, but a different cut.
        assert!(summary.contains(&("Losing It", Some(362), 1)));
        assert_eq!(tracks[0].request.source_key.as_deref(), Some(tracks[0].key.as_str()));
    }

    #[test]
    fn ranks_tracks_naming_the_words_first() {
        let words = vec!["bootleg".to_string()];
        let tracks = group(
            vec![
                found("a", r"x\Bootleg Pack\Fisher - Losing It.flac", 240, 99),
                found("b", r"x\Fisher - Losing It (Bootleg).flac", 300, 1),
            ],
            &words,
        );
        assert_eq!(tracks[0].title, "Losing It (Bootleg)");
    }
}
