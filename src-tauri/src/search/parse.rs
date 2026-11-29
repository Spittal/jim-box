//! What a Soulseek file is, read from its path: peers' files are named in a
//! handful of ways ("01 - Artist - Title (Version).flac", "Artist - Album
//! (2019)\03 Title.flac", "Artist\Album\03. Title.mp3"), and their tags
//! can't be read until the file is downloaded.

use super::score::split_path;
use crate::text::{split_version, strip_track_number, tokens};

/// A file's artist, title and album as its path names them. Any of them
/// may be empty when the path doesn't say.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ParsedFile {
    pub artist: String,
    /// The full title, version included: "Losing It (Chris Lake Bootleg)".
    pub title: String,
    pub album: String,
}

impl ParsedFile {
    /// The title without its version, and the version.
    pub fn split_title(&self) -> (String, Option<String>) {
        split_version(&self.title)
    }
}

/// Annotation words that describe the file rather than the track: "[320]",
/// "(FLAC 24bit)", "[WEB]".
const QUALITY_WORDS: [&str; 16] = [
    "flac", "mp3", "wav", "aiff", "alac", "kbps", "kbit", "cbr", "vbr", "web", "lossless", "hq", "bit", "khz", "24bit",
    "16bit",
];

/// Reads a file's artist, title and album from its path.
pub fn parse(filename: &str) -> ParsedFile {
    let (dirs, basename) = split_path(filename);
    let stem = basename.rsplit_once('.').map_or(basename, |(stem, _)| stem);
    let name = tidy(stem);
    let name = strip_track_number(&name).to_string();

    let mut folders = dirs.rsplit(['\\', '/']).filter(|d| !d.is_empty()).map(tidy);
    let parent = folders.next().unwrap_or_default();
    let grandparent = folders.next().unwrap_or_default();
    // "Artist - Album (2019) [FLAC]", or just "Album" inside "Artist".
    let (folder_artist, folder_album) = match parent.split_once(" - ") {
        Some((artist, album)) if !is_disc_folder(&parent) => (artist.trim().to_string(), strip_year(album)),
        _ if is_disc_folder(&parent) => (String::new(), grandparent.clone()),
        _ => (grandparent.clone(), strip_year(&parent)),
    };

    let parts: Vec<String> =
        name.split(" - ").map(|p| p.trim().to_string()).filter(|p| !p.is_empty() && !is_number(p)).collect();
    let (artist, title, album) = match parts.as_slice() {
        [] => (folder_artist, String::new(), folder_album),
        [title] => (folder_artist, title.clone(), folder_album),
        [artist, rest @ ..] => {
            let joined = rest.join(" - ");
            // "Title - Chris Lake Remix" is one title; "Album - Title" isn't.
            let (title, album) = match rest {
                [album, title] if split_version(&joined).1.is_none() => (title.clone(), album.clone()),
                _ => (joined, folder_album),
            };
            (artist.clone(), title, album)
        }
    };
    ParsedFile { artist, title: strip_track_number(&title).to_string(), album }
}

/// Underscores to spaces, quality annotations and doubled spaces dropped.
fn tidy(s: &str) -> String {
    let spaced = s.replace('_', " ");
    let mut out = spaced.trim().to_string();
    // Drop trailing "[320]" or "(FLAC)" groups, however many.
    while let Some(close) = out.chars().last().filter(|c| *c == ']' || *c == ')') {
        let open = if close == ']' { '[' } else { '(' };
        let Some(start) = out.rfind(open) else { break };
        let inner = &out[start + 1..out.len() - 1];
        if !is_quality(inner) {
            break;
        }
        out = out[..start].trim_end().to_string();
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_quality(annotation: &str) -> bool {
    let words = tokens(annotation);
    !words.is_empty()
        && words.iter().all(|w| {
            QUALITY_WORDS.contains(&w.as_str())
                || w.chars().all(|c| c.is_ascii_digit())
                || w.trim_end_matches(|c: char| c.is_ascii_alphabetic()).chars().all(|c| c.is_ascii_digit())
                    && QUALITY_WORDS.iter().any(|q| w.ends_with(q))
        })
}

fn is_number(s: &str) -> bool {
    s.chars().all(|c| c.is_ascii_digit())
}

/// "CD1", "Disc 2", "CD 01".
fn is_disc_folder(name: &str) -> bool {
    let words = tokens(name);
    match words.as_slice() {
        [w] => ["cd", "disc", "disk"].iter().any(|p| w.strip_prefix(p).is_some_and(|n| !n.is_empty() && is_number(n))),
        [w, n] => ["cd", "disc", "disk"].contains(&w.as_str()) && is_number(n),
        _ => false,
    }
}

/// "Album (2019)" → "Album"; "2019 - Album" is handled by the caller's split.
fn strip_year(album: &str) -> String {
    let trimmed = album.trim();
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(inner) = trimmed.strip_suffix(close).and_then(|s| s.rsplit_once(open)) {
            if inner.1.len() == 4 && is_number(inner.1) {
                return inner.0.trim().to_string();
            }
        }
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(filename: &str) -> (String, String, String) {
        let p = parse(filename);
        (p.artist, p.title, p.album)
    }

    fn t(artist: &str, title: &str, album: &str) -> (String, String, String) {
        (artist.into(), title.into(), album.into())
    }

    #[test]
    fn reads_artist_dash_title() {
        assert_eq!(
            parsed(r"@@abc\Music\Bootlegs\Fisher - Losing It (Chris Lake Bootleg).mp3"),
            t("Fisher", "Losing It (Chris Lake Bootleg)", "Bootlegs")
        );
        assert_eq!(parsed(r"x\01 - Daft Punk - One More Time.flac"), t("Daft Punk", "One More Time", "x"));
        assert_eq!(parsed(r"x\Daft_Punk_-_One_More_Time.flac"), t("Daft Punk", "One More Time", "x"));
    }

    #[test]
    fn keeps_dashed_versions_in_the_title() {
        assert_eq!(
            parsed(r"x\Fisher - Losing It - Chris Lake Remix.flac").1,
            "Losing It - Chris Lake Remix".to_string()
        );
        assert_eq!(parsed(r"x\Artist - Album - 03 - Title.flac"), t("Artist", "Title", "Album"));
    }

    #[test]
    fn falls_back_to_folders() {
        assert_eq!(
            parsed(r"@@x\Music\Radiohead - In Rainbows (2007) [FLAC]\04. Weird Fishes.flac"),
            t("Radiohead", "Weird Fishes", "In Rainbows")
        );
        assert_eq!(
            parsed(r"@@x\Music\Radiohead\In Rainbows\04 Weird Fishes.flac"),
            t("Radiohead", "Weird Fishes", "In Rainbows")
        );
        assert_eq!(parsed(r"x\Kid A\CD1\01 Everything.flac"), t("", "Everything", "Kid A"));
    }

    #[test]
    fn drops_quality_annotations() {
        assert_eq!(parsed(r"x\Fisher - Losing It [320].mp3").1, "Losing It");
        assert_eq!(parsed(r"x\Fisher - Losing It (Extended Mix) [FLAC 24bit].flac").1, "Losing It (Extended Mix)");
        assert_eq!(parsed(r"x\Fisher - Losing It (320 kbps).mp3").1, "Losing It");
    }
}
