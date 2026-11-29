//! What the user is looking for. The search bar fills only `text`; the
//! advanced search fills the rest. Every field narrows the search: words go
//! into the text sent to the network, the rest become [`Filters`] on what
//! comes back.

use serde::{Deserialize, Serialize};

use super::filter::Filters;
use crate::state::AudioFormat;
use crate::text::tokens;

/// Lossy files below this bitrate (kbps) aren't offered unless asked for.
pub const DEFAULT_MIN_LOSSY_KBPS: u32 = 192;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Query {
    /// Free text, as typed.
    pub text: String,
    pub artist: Option<String>,
    pub title: Option<String>,
    /// "Chris Lake Bootleg", "VIP", "Extended Mix".
    pub version: Option<String>,
    pub album: Option<String>,
    pub label: Option<String>,
    pub year: Option<u32>,
    /// Words no result's path may contain.
    pub exclude: Vec<String>,
    /// Formats to keep; empty keeps every format.
    pub formats: Vec<AudioFormat>,
    pub lossless_only: bool,
    /// Lossy files below this bitrate are dropped. Files that don't say
    /// their bitrate are kept.
    pub min_lossy_kbps: Option<u32>,
    pub min_length_secs: Option<u32>,
    pub max_length_secs: Option<u32>,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            text: String::new(),
            artist: None,
            title: None,
            version: None,
            album: None,
            label: None,
            year: None,
            exclude: Vec::new(),
            formats: Vec::new(),
            lossless_only: false,
            min_lossy_kbps: Some(DEFAULT_MIN_LOSSY_KBPS),
            min_length_secs: None,
            max_length_secs: None,
        }
    }
}

impl Query {
    /// A search for typed text, with the usual quality floor.
    #[cfg(test)]
    pub fn text(text: impl Into<String>) -> Self {
        Self { text: text.into(), ..Self::default() }
    }

    /// Every word a result's path must contain, normalized, each once, in
    /// the order given.
    pub fn words(&self) -> Vec<String> {
        let fields = [
            Some(self.text.as_str()),
            self.artist.as_deref(),
            self.title.as_deref(),
            self.version.as_deref(),
            self.album.as_deref(),
            self.label.as_deref(),
        ];
        let year = self.year.map(|y| y.to_string());
        let mut words: Vec<String> = Vec::new();
        for field in fields.into_iter().flatten().chain(year.as_deref()) {
            for word in tokens(field) {
                if !words.contains(&word) {
                    words.push(word);
                }
            }
        }
        words
    }

    fn excluded(&self) -> Vec<String> {
        let mut words: Vec<String> = Vec::new();
        for word in self.exclude.iter().flat_map(|w| tokens(w)) {
            if !words.contains(&word) {
                words.push(word);
            }
        }
        words
    }

    /// Nothing to search for.
    pub fn is_empty(&self) -> bool {
        self.words().is_empty()
    }

    /// The text sent to Soulseek: every word, then each excluded word with
    /// a leading "-", which Soulseek understands.
    pub fn soulseek_text(&self) -> String {
        let excluded = self.excluded().into_iter().map(|w| format!("-{w}"));
        self.words().into_iter().chain(excluded).collect::<Vec<_>>().join(" ")
    }

    /// The text sent to YouTube Music, which has no exclusions.
    pub fn youtube_text(&self) -> String {
        self.words().join(" ")
    }

    /// The checks every result must pass.
    pub fn filters(&self) -> Filters {
        Filters {
            words: self.words(),
            exclude: self.excluded(),
            formats: self.formats.clone(),
            lossless_only: self.lossless_only,
            min_lossy_kbps: self.min_lossy_kbps,
            min_length_secs: self.min_length_secs,
            max_length_secs: self.max_length_secs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_fields_into_one_search() {
        let query = Query {
            text: "losing it".into(),
            artist: Some("FISHER".into()),
            version: Some("Chris Lake Bootleg".into()),
            year: Some(2018),
            exclude: vec!["Radio Edit".into()],
            ..Query::default()
        };
        assert_eq!(query.soulseek_text(), "losing it fisher chris lake bootleg 2018 -radio -edit");
        assert_eq!(query.youtube_text(), "losing it fisher chris lake bootleg 2018");
    }

    #[test]
    fn is_empty_without_words() {
        assert!(Query::text("  ...  ").is_empty());
        assert!(!Query { artist: Some("Fisher".into()), ..Query::default() }.is_empty());
    }
}
