import type { TrackMetadata, TrackRequest } from './track';

export interface ExistingTags {
  title: string | null;
  artist: string | null;
  album: string | null;
  albumArtist: string | null;
  trackNumber: number | null;
  discNumber: number | null;
  date: string | null;
  isrc: string | null;
  mbRecordingId: string | null;
  mbReleaseId: string | null;
}

export type Confidence = 'high' | 'medium';

/** A catalogue entry a file might be: one of the choices identifying offers. */
export interface MatchCandidate {
  /** The Deezer or MusicBrainz search result. */
  request: TrackRequest;
  confidence: Confidence;
  /** How far its length is from the file's, when both are known. */
  lengthDiffSecs: number | null;
}

/** `sure`: the first candidate is the file. `ambiguous`: the user picks. `unknown`: no catalogue has it. */
export type Verdict = 'sure' | 'ambiguous' | 'unknown';

/** The catalogue entries a file might be, best first. */
export interface Identification {
  verdict: Verdict;
  candidates: MatchCandidate[];
}

export type ItemStatus =
  | 'pending'
  | 'organized'
  | 'matched'
  | 'unmatched'
  | 'applying'
  | 'applied'
  | 'failed';

/** The release a folder was matched to as a whole. */
export interface AlbumProposal {
  releaseId: string;
  title: string;
  artist: string;
  date: string | null;
  /** Files from the folder matched to the release's tracks. */
  matched: number;
  /** Tracks on the release. */
  tracks: number;
  /** 0 is a perfect match. */
  distance: number;
}

export interface Proposal {
  metadata: TrackMetadata;
  confidence: Confidence;
  targetPath: string;
  request: TrackRequest | null;
  /** Set when the file was matched as part of its album. */
  album: AlbumProposal | null;
  /** Catalogue entries the file might be, best first. Empty when matched by its IDs or album. */
  candidates: MatchCandidate[];
  /** Which candidate `metadata` comes from. */
  chosen: number | null;
  /** Whether `metadata` comes from a catalogue; when not, it's the file's own tags, kept as they are. */
  catalogue: boolean;
}

export interface LibraryItem {
  id: string;
  /** The collection track this file belongs to. */
  trackId: string;
  path: string;
  relativePath: string;
  format: string;
  lossless: boolean;
  durationSecs: number | null;
  bitDepth: number | null;
  sampleRate: number | null;
  /** kbps */
  bitrate: number | null;
  /** Bytes. */
  size: number;
  /** Last modified, in ms since the epoch. */
  modified: number | null;
  tags: ExistingTags;
  proposal: Proposal | null;
  status: ItemStatus;
  error: string | null;
}

export type LibraryPhase = 'idle' | 'scanning' | 'matching' | 'applying' | 'moving';

export interface LibraryProgress {
  phase: LibraryPhase;
  done: number;
  total: number;
}

export interface LibrarySnapshot {
  items: LibraryItem[];
  progress: LibraryProgress;
}

/** Somewhere collection tracks are kept. */
export interface Place {
  path: string;
  /** Tracks whose files are here and could be moved. */
  tracks: number;
  bytes: number;
  /** One of the library folders, rather than somewhere else rekordbox has tracks. */
  library: boolean;
}

/** Where the collection's files are; see `ConsolidatePlan` in the backend. */
export interface ConsolidatePlan {
  /** The library folders, primary first, then the other places, most tracks first. */
  places: Place[];
  /** Tracks whose file can't be found. Left alone. */
  missing: number;
  /** Tracks on an exported rekordbox drive. Left alone. */
  exported: number;
  rekordboxRunning: boolean;
}

export interface RelocateReport {
  moved: number;
  failed: string[];
}
