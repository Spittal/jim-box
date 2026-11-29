//! Checks a search result must pass to be offered, each saying why it
//! turned a file down. Peers don't always honour every word of a search, so
//! the words are checked again here.

use std::collections::HashSet;

use crate::soulseek::types::SearchFile;
use crate::state::AudioFormat;
use crate::text::tokens;

/// Lossy Opus is transparent at lower rates than MP3 or AAC.
const MIN_OPUS_KBPS: u32 = 128;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filters {
    /// Words the file's path must contain.
    pub words: Vec<String>,
    /// Words its path mustn't contain.
    pub exclude: Vec<String>,
    /// Formats to keep; empty keeps every format.
    pub formats: Vec<AudioFormat>,
    pub lossless_only: bool,
    pub min_lossy_kbps: Option<u32>,
    pub min_length_secs: Option<u32>,
    pub max_length_secs: Option<u32>,
}

impl Filters {
    /// `Ok` if the file passes every check, else why it doesn't.
    pub fn check(&self, file: &SearchFile, format: AudioFormat) -> Result<(), String> {
        let lossless = format.is_lossless();
        if !self.formats.is_empty() && !self.formats.contains(&format) {
            return Err(format!("{format:?} files weren't asked for"));
        }
        if self.lossless_only && !lossless {
            return Err("Not lossless".into());
        }
        if let (false, Some(min), Some(kbps)) = (lossless, self.min_lossy_kbps, file.bit_rate) {
            let min = if format == AudioFormat::Opus { min.min(MIN_OPUS_KBPS) } else { min };
            if kbps < min {
                return Err(format!("{kbps} kbps"));
            }
        }
        if let Some(len) = file.length {
            if self.min_length_secs.is_some_and(|min| len < min) || self.max_length_secs.is_some_and(|max| len > max) {
                return Err(format!("{}:{:02} long", len / 60, len % 60));
            }
        }
        if !self.words.is_empty() || !self.exclude.is_empty() {
            let path: HashSet<String> = tokens(&file.filename).into_iter().collect();
            // "rerub" for "re-rub": words also match run together.
            let compact = tokens(&file.filename).concat();
            if let Some(missing) = self.words.iter().find(|w| !path.contains(*w) && !compact.contains(w.as_str())) {
                return Err(format!("Doesn't say “{missing}”"));
            }
            if let Some(found) = self.exclude.iter().find(|w| path.contains(*w)) {
                return Err(format!("Says “{found}”"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, bit_rate: Option<u32>, length: Option<u32>) -> SearchFile {
        SearchFile { filename: name.into(), size: 1, bit_depth: None, bit_rate, sample_rate: None, length }
    }

    #[test]
    fn checks_quality_length_and_words() {
        let filters = Filters {
            words: vec!["losing".into(), "bootleg".into()],
            exclude: vec!["radio".into()],
            min_lossy_kbps: Some(192),
            max_length_secs: Some(600),
            ..Filters::default()
        };
        let ok = file(r"x\Fisher - Losing It (Bootleg).mp3", Some(320), Some(300));
        assert_eq!(filters.check(&ok, AudioFormat::Mp3), Ok(()));
        let low = file(r"x\Fisher - Losing It (Bootleg).mp3", Some(128), Some(300));
        assert!(filters.check(&low, AudioFormat::Mp3).is_err());
        let radio = file(r"x\Fisher - Losing It (Bootleg Radio Edit).mp3", Some(320), Some(200));
        assert_eq!(filters.check(&radio, AudioFormat::Mp3), Err("Says “radio”".into()));
        let long = file(r"x\Fisher - Losing It (Bootleg).flac", None, Some(900));
        assert!(filters.check(&long, AudioFormat::Flac).is_err());
        let other = file(r"x\Fisher - Losing It.flac", None, Some(300));
        assert_eq!(filters.check(&other, AudioFormat::Flac), Err("Doesn't say “bootleg”".into()));
    }
}
