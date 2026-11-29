//! Looking for tracks where they can be downloaded: Soulseek first, YouTube
//! Music when asked. What's found is a file, not a catalogue entry; it's
//! identified (matched to Deezer or MusicBrainz) after it's downloaded.
//!
//! Built from parts the advanced search reuses: a [`Query`] of many
//! fields, the [`filter::Filters`] it implies, reading a file's [`parse`]d name,
//! [`score`]s for each copy, and [`group`]ing copies by track ([`group::FoundTrack`]).

pub mod filter;
pub mod group;
pub mod parse;
pub mod query;
pub mod score;
mod stream;
pub mod youtube;

pub use query::Query;
pub use stream::Searches;
