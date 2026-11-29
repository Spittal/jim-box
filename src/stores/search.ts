import { acceptHMRUpdate, defineStore } from 'pinia';
import { computed, ref, watch } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import type { FoundTrack, Query, SearchUpdate, YoutubeFound } from '@/types/search';
import type { TrackRequest } from '@/types/track';
import { useSoulseekStore } from '@/stores/soulseek';
import { useUiStore } from '@/stores/ui';

/** Which sources a search looks in, kept between runs. */
const SOURCES_KEY = 'search.sources';

export interface Sources {
  soulseek: boolean;
  youtube: boolean;
}

function loadSources(): Sources {
  try {
    const saved = JSON.parse(localStorage.getItem(SOURCES_KEY) ?? '{}');
    const sources = { soulseek: saved.soulseek !== false, youtube: saved.youtube === true };
    return sources.soulseek || sources.youtube ? sources : { soulseek: true, youtube: false };
  } catch {
    return { soulseek: true, youtube: false };
  }
}

/**
 * Looking for tracks to download, on Soulseek (its results arriving as
 * peers answer), YouTube Music, or both, as toggled. What's picked is
 * downloaded as found and identified afterwards.
 */
export const useSearchStore = defineStore('search', () => {
  /** Where searches look; never neither. */
  const sources = ref<Sources>(loadSources());
  watch(sources, (s) => localStorage.setItem(SOURCES_KEY, JSON.stringify(s)), { deep: true });
  /** The text in the online search field. */
  const text = ref('');
  /** Whether the results panel is showing. */
  const open = ref(false);
  /** The search the results are for. */
  const query = ref<Query | null>(null);
  /** What was last looked for, as text, from the moment it's asked. */
  const asked = ref('');

  // Soulseek.
  const tracks = ref<FoundTrack[]>([]);
  /** For each track, the collection track it already is, if any. */
  const owned = ref<(string | null)[]>([]);
  /** Peers that have answered. */
  const peers = ref(0);
  /** Peers are still answering. */
  const loading = ref(false);
  /** The search is over: everything that will arrive has. */
  const done = ref(false);
  const error = ref<string | null>(null);

  // YouTube Music, searched only when asked.
  const youtube = ref<YoutubeFound[] | null>(null);
  const youtubeOwned = ref<(string | null)[]>([]);
  const youtubeLoading = ref(false);
  const youtubeError = ref<string | null>(null);

  /** The Soulseek search the results belong to. */
  let searchId: number | null = null;
  /** Identifies the latest search, so an earlier one's late answer is dropped. */
  let latest = 0;
  /** Updates that arrived before their search's id did. */
  const early = new Map<number, SearchUpdate>();
  /** The query Soulseek was last searched for; it's searched once a query. */
  let soulseekFor: Query | null = null;

  /** Either source is still looking. */
  const busy = computed(() => loading.value || youtubeLoading.value);

  async function run(input: string | Query) {
    const q: Query = typeof input === 'string' ? { text: input.trim() } : input;
    const label = describe(q);
    if (!label) return;
    // Soulseek needs an account: with none, the sign-in comes first.
    if (sources.value.soulseek && useSoulseekStore().needsCredentials) {
      useUiStore().promptSoulseek();
      return;
    }
    ++latest;
    stopRunning();
    soulseekFor = null;
    query.value = q;
    asked.value = label;
    open.value = true;
    reset();
    if (sources.value.soulseek) void searchSoulseek();
    if (sources.value.youtube) void searchYoutube();
  }

  /** Searches Soulseek for the current query. */
  async function searchSoulseek() {
    const q = query.value;
    if (!q || soulseekFor === q) return;
    if (useSoulseekStore().needsCredentials) {
      useUiStore().promptSoulseek();
      return;
    }
    soulseekFor = q;
    const mine = latest;
    tracks.value = [];
    owned.value = [];
    peers.value = 0;
    done.value = false;
    error.value = null;
    loading.value = true;
    try {
      const id = await invoke<number>('search_start', { query: q });
      if (mine !== latest) {
        void invoke('search_stop', { id });
        return;
      }
      searchId = id;
      const arrived = early.get(id);
      early.clear();
      if (arrived) applyUpdate(arrived);
    } catch (e) {
      if (mine === latest) {
        error.value = String(e);
        loading.value = false;
        done.value = true;
      }
    }
  }

  function reset() {
    tracks.value = [];
    owned.value = [];
    peers.value = 0;
    done.value = false;
    error.value = null;
    youtube.value = null;
    youtubeOwned.value = [];
    youtubeLoading.value = false;
    youtubeError.value = null;
  }

  /** Applies a `search-update` event. */
  function applyUpdate(update: SearchUpdate) {
    if (searchId === null) {
      // Its search's id hasn't come back yet.
      if (loading.value) early.set(update.id, update);
      return;
    }
    if (update.id !== searchId) return;
    tracks.value = update.tracks;
    peers.value = update.peers;
    if (update.error) error.value = update.error;
    if (update.done) {
      loading.value = false;
      done.value = true;
      searchId = null;
    }
    void refreshOwned();
  }

  /** Searches YouTube Music for the current query, once a query. */
  async function searchYoutube() {
    const q = query.value;
    if (!q || youtubeLoading.value || youtube.value !== null) return;
    const mine = latest;
    youtubeLoading.value = true;
    youtubeError.value = null;
    try {
      const found = await invoke<YoutubeFound[]>('search_youtube', { query: q });
      if (mine !== latest) return;
      youtube.value = found;
      youtubeOwned.value = await ownedOf(found.map((f) => f.request));
    } catch (e) {
      if (mine === latest) youtubeError.value = String(e);
    } finally {
      if (mine === latest) youtubeLoading.value = false;
    }
  }

  /** The collection track each of `requests` already is, if any. */
  async function ownedOf(requests: TrackRequest[]): Promise<(string | null)[]> {
    if (!requests.length) return [];
    try {
      return await invoke<(string | null)[]>('find_in_collection', {
        tracks: requests.map((t) => ({ title: t.title, artist: t.artist })),
      });
    } catch {
      // The collection isn't open: nothing is marked as owned.
      return [];
    }
  }

  /** Looks the results up in the collection again, as after it changes. */
  async function refreshOwned() {
    const asked = tracks.value;
    const ids = await ownedOf(asked.map((t) => t.request));
    if (tracks.value === asked) owned.value = ids;
    const videos = youtube.value;
    if (videos?.length) {
      const found = await ownedOf(videos.map((v) => v.request));
      if (youtube.value === videos) youtubeOwned.value = found;
    }
  }

  function stopRunning() {
    if (searchId !== null) void invoke('search_stop', { id: searchId });
    searchId = null;
    early.clear();
  }

  /**
   * Turns a source on or off; never both off. Turned on with a search
   * showing, it's searched for the same thing.
   */
  function toggle(source: keyof Sources) {
    const next = { ...sources.value, [source]: !sources.value[source] };
    if (!next.soulseek && !next.youtube) return;
    sources.value = next;
    if (!next[source]) {
      // Off: a search it's running stops, and its results are hidden.
      if (source === 'soulseek' && loading.value) {
        stopRunning();
        // Cut short, so it's searched afresh if turned back on.
        soulseekFor = null;
        loading.value = false;
        done.value = true;
      }
      return;
    }
    if (!open.value || !query.value) return;
    if (source === 'soulseek') void searchSoulseek();
    else void searchYoutube();
  }

  /** Stops the searches under way. What they found stays; with nothing found, the panel goes. */
  function cancel() {
    if (!busy.value) return;
    latest++;
    stopRunning();
    loading.value = false;
    youtubeLoading.value = false;
    done.value = true;
    if (!tracks.value.length && !youtube.value?.length) {
      asked.value = '';
      query.value = null;
      close();
    }
  }

  function close() {
    if (busy.value) return cancel();
    open.value = false;
    error.value = null;
  }

  return {
    sources,
    busy,
    toggle,
    searchSoulseek,
    text,
    open,
    query,
    asked,
    tracks,
    owned,
    peers,
    loading,
    done,
    error,
    youtube,
    youtubeOwned,
    youtubeLoading,
    youtubeError,
    run,
    applyUpdate,
    searchYoutube,
    refreshOwned,
    cancel,
    close,
  };
});

/** A query in a few words, for the results' header. */
export function describe(q: Query): string {
  const parts = [q.text, q.artist, q.title, q.version, q.album, q.label, q.year?.toString()];
  return parts
    .map((p) => p?.trim())
    .filter(Boolean)
    .join(' ');
}

// Swap in new actions on hot reload instead of keeping the old store.
if (import.meta.hot) import.meta.hot.accept(acceptHMRUpdate(useSearchStore, import.meta.hot));
