import type { AudioFormat } from './settings';
import type { Candidate, YoutubeMatch } from './job';
import type { TrackRequest } from './track';

/**
 * What to look for. The search bar fills `text`; the advanced search fills
 * the rest. Mirrors `search::Query` in Rust; every field is optional there.
 */
export interface Query {
  text: string;
  artist?: string | null;
  title?: string | null;
  /** "Chris Lake Bootleg", "VIP", "Extended Mix". */
  version?: string | null;
  album?: string | null;
  label?: string | null;
  year?: number | null;
  /** Words no result may contain. */
  exclude?: string[];
  /** Formats to keep; empty keeps every format. */
  formats?: AudioFormat[];
  losslessOnly?: boolean;
  /** Lossy files below this are dropped; the backend's default is 192. */
  minLossyKbps?: number | null;
  minLengthSecs?: number | null;
  maxLengthSecs?: number | null;
}

/** One track found on Soulseek, and every copy of it, best first. */
export interface FoundTrack {
  key: string;
  artist: string;
  /** With its version: "Losing It (Chris Lake Bootleg)". */
  title: string;
  album: string;
  lengthSecs: number | null;
  /** Peers sharing it. */
  peers: number;
  sources: Candidate[];
  /** What a download of it starts from. */
  request: TrackRequest;
}

/** A song found on YouTube Music. */
export interface YoutubeFound {
  key: string;
  artist: string;
  title: string;
  album: string;
  lengthSecs: number | null;
  video: YoutubeMatch;
  request: TrackRequest;
}

/** A `search-update` event: everything a Soulseek search has found so far. */
export interface SearchUpdate {
  id: number;
  /** Peers that answered. None at the end: the search was likely dropped. */
  peers: number;
  files: number;
  tracks: FoundTrack[];
  done: boolean;
  error: string | null;
}

/** A search result to download: a track from Soulseek, or a song from YouTube Music. */
export type Pick = { source: 'soulseek'; found: FoundTrack } | { source: 'youtube'; found: YoutubeFound };
