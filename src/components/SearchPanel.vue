<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { storeToRefs } from 'pinia';
import JobStatusBadge from '@/components/JobStatusBadge.vue';
import { endDrag, startDrag } from '@/composables/useDrag';
import { basename, formatBytes, formatDuration, formatQuality, formatSpeed } from '@/composables/useFormat';
import { useBrowseStore } from '@/stores/browse';
import { useCollectionStore } from '@/stores/collection';
import { useSoulseekStore } from '@/stores/soulseek';
import { useJobsStore } from '@/stores/jobs';
import { useSearchStore, type Sources } from '@/stores/search';
import { useUiStore } from '@/stores/ui';
import type { Candidate, Job } from '@/types/job';
import type { FoundTrack, Pick } from '@/types/search';
import { isLossless } from '@/types/settings';
import { trackKey, type TrackRequest } from '@/types/track';

/**
 * What a search found, above the search bar, one line a result: Soulseek's
 * tracks, each with every copy peers share, and YouTube Music's songs, as
 * the toggles in the header choose. One you have can go into the open
 * playlist; one you don't is downloaded as found, then matched to a
 * catalogue. Either can be dragged onto any playlist.
 */
const searchStore = useSearchStore();
const {
  open,
  sources,
  tracks,
  owned,
  peers,
  loading,
  done,
  error,
  asked,
  youtube,
  youtubeOwned,
  youtubeLoading,
  youtubeError,
} = storeToRefs(searchStore);
const browse = useBrowseStore();
const { targetPlaylist } = storeToRefs(browse);
const collection = useCollectionStore();
const jobs = useJobsStore();
const { isOnline } = storeToRefs(useSoulseekStore());
const ui = useUiStore();

// What's in the collection changes as tracks land and are removed.
watch(
  () => collection.generation,
  () => open.value && searchStore.refreshOwned(),
);

/** The download to show for a result: one on its way, or one that stopped short. */
function jobOf(track: TrackRequest): Job | null {
  const job = jobs.jobFor(track);
  return job && job.status !== 'cancelled' ? job : null;
}

/** Results put in a playlist from here, as "result key > playlist id". */
const added = ref(new Set<string>());
const rowError = ref<{ key: string; message: string } | null>(null);
/** The tracks whose copies are showing. */
const expanded = ref(new Set<string>());
watch(asked, () => {
  added.value = new Set();
  rowError.value = null;
  expanded.value = new Set();
});

const addedKey = (track: TrackRequest) => `${trackKey(track)}>${targetPlaylist.value?.id}`;

async function addOwned(track: TrackRequest, trackId: string) {
  const playlist = targetPlaylist.value;
  if (!playlist) return;
  const done = await collection.edit({ kind: 'addTracks', playlistId: playlist.id, trackIds: [trackId] });
  if (done !== undefined) added.value = new Set(added.value).add(addedKey(track));
}

async function download(pick: Pick) {
  rowError.value = null;
  try {
    await jobs.fetchPick(pick, targetPlaylist.value?.id);
  } catch (e) {
    rowError.value = { key: pick.found.key, message: String(e) };
  }
}

/** Downloads one particular copy of a track, the others after it if it fails. */
function downloadCopy(found: FoundTrack, copy: Candidate) {
  const others = found.sources.filter((c) => c !== copy);
  return download({ source: 'soulseek', found: { ...found, sources: [copy, ...others] } });
}

function toggle(key: string) {
  const next = new Set(expanded.value);
  if (!next.delete(key)) next.add(key);
  expanded.value = next;
}

/** Shows an owned result in the list's detail panel. */
function showOwned(trackId: string) {
  browse.selectTracks([trackId]);
}

const best = (found: FoundTrack) => found.sources[0];
const quality = (c: Candidate) => formatQuality(c.format, c.bitDepth, c.sampleRate, c.bitRate);

/** Nobody answered at all: Soulseek peers ignore searches naming some artists. */
const ignored = computed(() => done.value && !error.value && peers.value === 0);
const nothing = computed(() => done.value && !error.value && peers.value > 0 && !tracks.value.length);

const soulseekStatus = computed(() => {
  if (loading.value) return peers.value ? `${peers.value} peers so far, still searching…` : 'waiting for peers…';
  if (done.value && peers.value) return `${peers.value} peers answered`;
  return '';
});

const toggles: { key: keyof Sources; label: string; title: string }[] = [
  { key: 'soulseek', label: 'Soulseek', title: 'Search Soulseek: lossless and lossy files shared by peers' },
  { key: 'youtube', label: 'YouTube Music', title: 'Search YouTube Music too: lossy AAC, 128–256 kbps' },
];
const toggleTitle = (t: (typeof toggles)[number]) => {
  const on = sources.value[t.key];
  const other = t.key === 'soulseek' ? sources.value.youtube : sources.value.soulseek;
  if (on && !other) return `${t.title}. Turn the other one on to stop searching here.`;
  return on ? `${t.title}. Click to stop searching here.` : t.title;
};

const destinationTitle = computed(() =>
  targetPlaylist.value
    ? `Download it into the collection and “${targetPlaylist.value.name}”. It's matched to Deezer or MusicBrainz afterwards, if they have it.`
    : "Download it into the collection. It's matched to Deezer or MusicBrainz afterwards, if they have it.",
);

/** Every row's columns: expand, action, quality, length, peers or size, then the name. */
const grid = 'grid grid-cols-[1rem_5.25rem_5.5rem_2.75rem_3.25rem_minmax(0,1fr)] items-center gap-x-2';
const actionClass =
  'w-full truncate rounded px-2 py-0.5 text-center text-[11px] font-medium transition-colors disabled:opacity-50';
const sectionClass = 'section-label flex items-center gap-2 bg-surface-1 px-3 pt-2 pb-1 text-[10px]';
</script>

<template>
  <section v-if="open" class="flex max-h-[50%] shrink-0 flex-col border-t border-border-active bg-surface-1">
    <header class="flex shrink-0 items-center gap-2 border-b border-border px-3 py-1 text-xs text-text-muted">
      <span class="min-w-0 flex-1 truncate">
        “{{ asked }}”
        <span v-if="tracks.length || youtube?.length" class="text-text-muted/80"> · drag a result onto a playlist</span>
      </span>
      <span v-if="sources.soulseek && !isOnline" class="shrink-0 text-status-busy">Soulseek isn't connected yet</span>
      <div class="flex shrink-0 items-center gap-1" role="group" aria-label="Where to search">
        <button
          v-for="t in toggles"
          :key="t.key"
          class="flex items-center gap-1.5 rounded border px-2 py-0.5 text-[11px] transition-colors"
          :class="sources[t.key]
            ? 'border-accent/50 bg-accent/15 text-text-primary'
            : 'border-border text-text-muted hover:border-border-active hover:text-text-secondary'"
          :aria-pressed="sources[t.key]"
          :title="toggleTitle(t)"
          @click="searchStore.toggle(t.key)"
        >
          <span class="size-1.5 rounded-full" :class="sources[t.key] ? 'bg-accent' : 'bg-status-idle'" />
          {{ t.label }}
        </button>
      </div>
      <button
        class="shrink-0 rounded px-1.5 text-sm text-text-muted transition-colors hover:bg-surface-2 hover:text-text-primary"
        title="Close (Esc)"
        @click="searchStore.close()"
      >
        ✕
      </button>
    </header>

    <div class="min-h-0 flex-1 overflow-y-auto pb-1 text-xs">
      <!-- Soulseek -->
      <template v-if="sources.soulseek">
        <div v-if="sources.youtube || soulseekStatus" :class="sectionClass">
          <span>Soulseek</span>
          <span class="font-normal tracking-normal normal-case">{{ soulseekStatus }}</span>
        </div>
        <p v-if="error" class="error-box mx-3 my-1">{{ error }}</p>

        <ul v-if="tracks.length">
          <li v-for="(found, index) in tracks" :key="found.key">
            <div
              :class="grid"
              class="cursor-default px-3 py-[3px] transition-colors hover:bg-surface-2"
              draggable="true"
              @dragstart="startDrag($event, { kind: 'result', pick: { source: 'soulseek', found }, ownedId: owned[index] ?? null })"
              @dragend="endDrag"
            >
              <button
                class="text-[10px] text-text-muted hover:text-text-primary"
                :title="expanded.has(found.key) ? 'Hide the copies' : `Show all ${found.sources.length} copies, to pick one`"
                :aria-expanded="expanded.has(found.key)"
                @click="toggle(found.key)"
              >
                {{ expanded.has(found.key) ? '▾' : '▸' }}
              </button>

              <!-- What can be done with it, beside its name. -->
              <div class="min-w-0">
                <template v-if="owned[index]">
                  <span v-if="targetPlaylist && added.has(addedKey(found.request))" class="block truncate text-center text-[11px] text-text-muted">
                    Added
                  </span>
                  <button
                    v-else-if="targetPlaylist"
                    :class="actionClass"
                    class="bg-surface-2 text-text-primary hover:bg-surface-3"
                    :title="`You have a track by this name. Add it to “${targetPlaylist.name}”.`"
                    @click="addOwned(found.request, owned[index]!)"
                  >
                    Add
                  </button>
                  <button
                    v-else
                    :class="actionClass"
                    class="text-status-ok hover:bg-surface-3"
                    title="You have a track by this name. Click to select it."
                    @click="showOwned(owned[index]!)"
                  >
                    ✓ Have it
                  </button>
                </template>
                <button
                  v-else-if="jobOf(found.request)"
                  :class="actionClass"
                  class="border border-border font-normal text-text-secondary hover:border-border-active"
                  title="Show how its download is going"
                  @click="ui.openDownloads(jobOf(found.request)!.id)"
                >
                  <JobStatusBadge :job="jobOf(found.request)!" class="justify-center" />
                </button>
                <button
                  v-else
                  :class="actionClass"
                  class="bg-accent text-white hover:bg-accent-hover"
                  :title="destinationTitle"
                  @click="download({ source: 'soulseek', found })"
                >
                  Download
                </button>
              </div>

              <span
                class="truncate font-mono text-[11px]"
                :class="isLossless(best(found).format) ? 'text-accent-hover' : 'text-text-secondary'"
                :title="`Best copy: ${quality(best(found))}, from ${best(found).username}`"
              >
                {{ quality(best(found)) }}
              </span>
              <span class="font-mono text-[11px] text-text-muted">{{ found.lengthSecs ? formatDuration(found.lengthSecs) : '' }}</span>
              <span class="truncate text-[11px] text-text-muted" :title="`${found.peers} peers share ${found.sources.length} copies`">
                {{ found.peers }} {{ found.peers === 1 ? 'peer' : 'peers' }}
              </span>
              <span class="min-w-0 truncate" :title="`${found.artist} – ${found.title}${found.album ? ` (${found.album})` : ''}`">
                <span class="text-[13px] text-text-primary">{{ found.title || basename(best(found).filename) }}</span>
                <span class="text-text-muted"> – {{ found.artist || 'Unknown artist' }}</span>
                <span v-if="owned[index] && targetPlaylist" class="text-status-ok"> · in your collection</span>
                <span v-if="rowError?.key === found.key" class="text-status-error" :title="rowError.message"> · {{ rowError.message }}</span>
              </span>
            </div>

            <!-- Every copy, best first, in the same columns: to pick a particular one. -->
            <ul v-if="expanded.has(found.key)" class="bg-surface-0/60 py-0.5">
              <li v-for="copy in found.sources" :key="`${copy.username}:${copy.filename}`" :class="grid" class="px-3 py-[2px]">
                <span />
                <div class="min-w-0">
                  <button
                    v-if="!owned[index] && !jobOf(found.request)"
                    :class="actionClass"
                    class="bg-surface-2 font-normal text-text-primary hover:bg-surface-3"
                    title="Download this copy; the others are tried if it fails"
                    @click="downloadCopy(found, copy)"
                  >
                    This copy
                  </button>
                </div>
                <span class="truncate font-mono text-[11px] text-text-secondary">{{ quality(copy) }}</span>
                <span class="font-mono text-[11px] text-text-muted">{{ copy.lengthSecs ? formatDuration(copy.lengthSecs) : '' }}</span>
                <span class="truncate font-mono text-[11px] text-text-muted">{{ formatBytes(copy.size) }}</span>
                <span class="min-w-0 truncate text-[11px] text-text-muted" :title="`${copy.filename}\n${copy.username} · ${formatSpeed(copy.uploadSpeed)}`">
                  <span
                    class="mr-1 inline-block size-1.5 rounded-full align-middle"
                    :class="copy.hasFreeUploadSlot ? 'bg-status-ok' : 'bg-status-busy'"
                  />
                  <span class="text-text-secondary">{{ copy.username }}</span> · {{ copy.filename }}
                </span>
              </li>
            </ul>
          </li>
        </ul>

        <div v-if="ignored" class="mx-3 my-1.5 rounded border border-border bg-surface-0 px-3 py-2 text-text-secondary">
          <span class="font-medium text-text-primary">Nobody answered.</span>
          Soulseek peers ignore searches naming some major-label artists. If it's a popular track, try the album name and
          the title instead (e.g. “to pimp a butterfly alright”), or the title alone.
        </div>
        <p v-else-if="nothing" class="px-3 py-1.5 text-text-muted">
          Nothing on Soulseek matched.
          <button v-if="!sources.youtube" class="text-accent hover:text-accent-hover" @click="searchStore.toggle('youtube')">
            Search YouTube Music too
          </button>
        </p>
      </template>

      <!-- YouTube Music -->
      <template v-if="sources.youtube">
        <div :class="sectionClass">
          <span>YouTube Music</span>
          <span class="font-normal tracking-normal normal-case">
            {{ youtubeLoading ? 'searching…' : 'lossy AAC, 128–256 kbps' }}
          </span>
        </div>
        <p v-if="youtubeError" class="error-box mx-3 my-1">{{ youtubeError }}</p>
        <ul v-if="youtube?.length">
          <li
            v-for="(found, index) in youtube"
            :key="found.key"
            :class="grid"
            class="cursor-default px-3 py-[3px] transition-colors hover:bg-surface-2"
            draggable="true"
            @dragstart="startDrag($event, { kind: 'result', pick: { source: 'youtube', found }, ownedId: youtubeOwned[index] ?? null })"
            @dragend="endDrag"
          >
            <span />
            <div class="min-w-0">
              <button
                v-if="youtubeOwned[index]"
                :class="actionClass"
                class="text-status-ok hover:bg-surface-3"
                title="You have a track by this name. Click to select it."
                @click="showOwned(youtubeOwned[index]!)"
              >
                ✓ Have it
              </button>
              <button
                v-else-if="jobOf(found.request)"
                :class="actionClass"
                class="border border-border font-normal text-text-secondary hover:border-border-active"
                title="Show how its download is going"
                @click="ui.openDownloads(jobOf(found.request)!.id)"
              >
                <JobStatusBadge :job="jobOf(found.request)!" class="justify-center" />
              </button>
              <button
                v-else
                :class="actionClass"
                class="bg-accent text-white hover:bg-accent-hover"
                :title="destinationTitle"
                @click="download({ source: 'youtube', found })"
              >
                Download
              </button>
            </div>
            <span class="font-mono text-[11px] text-text-secondary">AAC</span>
            <span class="font-mono text-[11px] text-text-muted">{{ found.lengthSecs ? formatDuration(found.lengthSecs) : '' }}</span>
            <span />
            <span class="min-w-0 truncate" :title="`${found.artist} – ${found.title}${found.album ? ` (${found.album})` : ''}`">
              <span class="text-[13px] text-text-primary">{{ found.title }}</span>
              <span class="text-text-muted"> – {{ found.artist || 'Unknown artist' }}</span>
              <span v-if="found.album" class="text-text-muted/70"> · {{ found.album }}</span>
              <span v-if="rowError?.key === found.key" class="text-status-error" :title="rowError.message"> · {{ rowError.message }}</span>
            </span>
          </li>
        </ul>
        <p v-else-if="youtube && !youtubeLoading" class="px-3 py-1.5 text-text-muted">Nothing on YouTube Music matched.</p>
      </template>
    </div>
  </section>
</template>
