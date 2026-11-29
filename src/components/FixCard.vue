<script setup lang="ts">
import { computed, ref, watch } from 'vue';
import { storeToRefs } from 'pinia';
import { formatDuration } from '@/composables/useFormat';
import { useLibraryStore } from '@/stores/library';
import { useSettingsStore } from '@/stores/settings';
import type { LibraryItem, MatchCandidate } from '@/types/library';
import type { TrackMetadata } from '@/types/track';

/**
 * What identifying found for one track: the tags and file name it should
 * have, set against the ones it has, to apply or dismiss. When it could be
 * one of several catalogue entries they're listed to choose between; when
 * no catalogue has it (a bootleg, an unreleased edit) its own tags can be
 * corrected by hand instead.
 */
const props = defineProps<{ item: LibraryItem }>();

const library = useLibraryStore();
const { settings } = storeToRefs(useSettingsStore());

const error = ref<string | null>(null);
const working = ref(false);
const proposal = computed(() => props.item.proposal);
const candidates = computed(() => proposal.value?.candidates ?? []);
const fromCatalogue = computed(() => proposal.value?.catalogue ?? false);
const busy = computed(() => working.value || library.busy || props.item.status === 'applying');

/** The tags that would change: [label, now, proposed]. */
const changes = computed(() => {
  const meta = proposal.value?.metadata;
  if (!meta) return [];
  const tags = props.item.tags;
  const text = (value: string | number | null | undefined) => (value === null || value === undefined ? '' : String(value));
  const rows: [string, string, string][] = [
    ['Title', text(tags.title), meta.title],
    ['Artist', text(tags.artist), meta.artist],
    ['Album', text(tags.album), meta.album],
    ['Album artist', text(tags.albumArtist), meta.albumArtist],
    ['Track', text(tags.trackNumber), text(meta.trackNumber)],
    ['Disc', text(tags.discNumber), text(meta.discNumber)],
    ['Date', text(tags.date), text(meta.date)],
  ];
  return rows.filter(([, now, proposed]) => proposed && now !== proposed);
});

/** Where the file would move, relative to its library folder; null when it stays. */
const newPath = computed(() => {
  const target = proposal.value?.targetPath;
  if (!target || target === props.item.path) return null;
  const roots = settings.value ? [settings.value.musicDir, ...settings.value.libraryDirs] : [];
  const root = roots.find((dir) => target.startsWith(dir) && '/\\'.includes(target[dir.length] ?? ''));
  return root ? target.slice(root.length + 1) : target;
});

async function run(action: () => Promise<unknown>) {
  error.value = null;
  working.value = true;
  try {
    await action();
  } catch (e) {
    error.value = String(e);
  } finally {
    working.value = false;
  }
}

const choose = (index: number | null) => run(() => library.chooseMatch(props.item.id, index));

/** "Deezer · Discovery · 5:20", and how far its length is from the file's. */
function describe(c: MatchCandidate): string {
  const r = c.request;
  const parts = [r.deezerId !== null ? 'Deezer' : 'MusicBrainz', r.album, r.durationSecs ? formatDuration(r.durationSecs) : ''];
  if (c.lengthDiffSecs) parts.push(`${c.lengthDiffSecs}s off`);
  return parts.filter(Boolean).join(' · ');
}

// --- Correcting the tags by hand ----------------------------------------------

type Draft = Pick<TrackMetadata, 'title' | 'artist' | 'album' | 'albumArtist'> & {
  trackNumber: string;
  discNumber: string;
  date: string;
};
const editing = ref(false);
const draft = ref<Draft | null>(null);

function startEditing() {
  const meta = proposal.value?.metadata;
  if (!meta) return;
  draft.value = {
    title: meta.title,
    artist: meta.artist,
    album: meta.album,
    albumArtist: meta.albumArtist,
    trackNumber: meta.trackNumber?.toString() ?? '',
    discNumber: meta.discNumber?.toString() ?? '',
    date: meta.date ?? '',
  };
  editing.value = true;
}

// A file no catalogue has is corrected by hand: the form is the card.
watch(
  () => [props.item.id, props.item.status, fromCatalogue.value] as const,
  ([, status, catalogue]) => {
    if (status === 'unmatched' && !catalogue && proposal.value) startEditing();
    else editing.value = false;
  },
  { immediate: true },
);

function save() {
  const meta = proposal.value?.metadata;
  const d = draft.value;
  if (!meta || !d) return;
  const number = (s: string) => (s.trim() && Number.isFinite(+s) ? Math.trunc(+s) : null);
  const edited: TrackMetadata = {
    ...meta,
    title: d.title.trim(),
    artist: d.artist.trim(),
    album: d.album.trim(),
    albumArtist: d.albumArtist.trim(),
    trackNumber: number(d.trackNumber),
    discNumber: number(d.discNumber),
    date: d.date.trim() || null,
  };
  return run(async () => {
    await library.editProposal(props.item.id, edited);
    editing.value = false;
  });
}

const fields: [keyof Draft, string][] = [
  ['title', 'Title'],
  ['artist', 'Artist'],
  ['album', 'Album'],
  ['albumArtist', 'Album artist'],
  ['trackNumber', 'Track'],
  ['discNumber', 'Disc'],
  ['date', 'Date'],
];

const buttonClass = 'rounded px-2 py-0.5 text-[11px] transition-colors disabled:opacity-50';
const inputClass = 'w-full rounded border border-border bg-surface-0 px-1.5 py-0.5 text-[11px] outline-none focus:border-accent';
</script>

<template>
  <div class="flex flex-col gap-1.5 rounded border border-border bg-surface-1 p-2 text-[11px]">
    <!-- The tags to write: from a match, or typed by hand. -->
    <template v-if="(item.status === 'matched' || item.status === 'applying') && !editing">
      <div class="flex items-center gap-1.5">
        <span class="section-label text-[10px]">{{ fromCatalogue ? 'Fix found' : 'Your tags' }}</span>
        <span
          v-if="fromCatalogue"
          class="rounded px-1.5 font-mono text-[10px] leading-4"
          :class="proposal?.confidence === 'high' ? 'bg-accent/15 text-accent-hover' : 'bg-status-busy/15 text-status-busy'"
          :title="proposal?.confidence === 'high'
            ? 'A close match: same title, artist and length'
            : 'A likely match, but not a close one. Check it is the right track, or pick another below.'"
        >{{ proposal?.confidence === 'high' ? 'sure' : 'check' }}</span>
      </div>
      <p v-if="proposal?.album" class="text-text-muted">
        Matched with its album: {{ proposal.album.title }} · {{ proposal.album.matched }} of
        {{ proposal.album.tracks }} tracks
      </p>
      <dl class="flex flex-col gap-1">
        <div v-for="[label, now, proposed] in changes" :key="label">
          <dt class="text-text-muted">{{ label }}</dt>
          <dd class="break-words">
            <span v-if="now" class="text-text-muted line-through">{{ now }}</span>
            <span v-if="now" class="text-text-muted"> → </span>{{ proposed }}
          </dd>
        </div>
        <div v-if="newPath">
          <dt class="text-text-muted">Moves to</dt>
          <dd class="font-mono text-[10px] break-all text-text-secondary">{{ newPath }}</dd>
        </div>
      </dl>
      <p v-if="!changes.length && !newPath" class="text-text-muted">Only its catalogue ids and artwork would change.</p>
      <div class="flex flex-wrap gap-1.5">
        <button
          :class="buttonClass"
          class="bg-accent font-medium text-white hover:bg-accent-hover"
          :disabled="busy"
          title="Write these tags to the file and move it. The track keeps its cues, grid and playlists. rekordbox must be closed."
          @click="run(() => library.apply([item.id]))"
        >
          {{ item.status === 'applying' ? 'Applying…' : 'Apply' }}
        </button>
        <button :class="buttonClass" class="bg-surface-2 hover:bg-surface-3" :disabled="busy" @click="startEditing">
          Edit
        </button>
        <button
          :class="buttonClass"
          class="bg-surface-2 hover:bg-surface-3"
          :disabled="item.status === 'applying'"
          title="Leave the file as it is"
          @click="run(() => library.dismiss([item.id]))"
        >
          Dismiss
        </button>
      </div>
    </template>

    <!-- No catalogue has it, or its tags are being corrected. -->
    <template v-else-if="editing && draft">
      <span class="section-label text-[10px]">{{ fromCatalogue ? 'Edit the tags' : 'Not in any catalogue' }}</span>
      <p v-if="!fromCatalogue" class="text-text-muted">
        Deezer and MusicBrainz don't have this one, as with most bootlegs and edits. These are the file's own tags:
        correct them, then save and apply.
      </p>
      <form class="grid grid-cols-[auto_1fr] items-center gap-x-2 gap-y-1" @submit.prevent="save">
        <template v-for="[key, label] in fields" :key="key">
          <label :for="`fix-${item.id}-${key}`" class="text-text-muted">{{ label }}</label>
          <input :id="`fix-${item.id}-${key}`" v-model="draft[key]" :class="inputClass" spellcheck="false" />
        </template>
        <div class="col-span-2 mt-1 flex gap-1.5">
          <button
            type="submit"
            :class="buttonClass"
            class="bg-accent font-medium text-white hover:bg-accent-hover"
            :disabled="busy || !draft.title.trim()"
          >
            Save
          </button>
          <button
            v-if="item.status !== 'unmatched'"
            type="button"
            :class="buttonClass"
            class="bg-surface-2 hover:bg-surface-3"
            @click="editing = false"
          >
            Cancel
          </button>
          <button
            v-else
            type="button"
            :class="buttonClass"
            class="bg-surface-2 hover:bg-surface-3"
            title="Leave the file as it is"
            @click="run(() => library.dismiss([item.id]))"
          >
            Dismiss
          </button>
        </div>
      </form>
    </template>

    <!-- What else it might be: the identify step's choices. -->
    <div v-if="candidates.length && item.status !== 'applying'" class="flex flex-col gap-1 border-t border-border/60 pt-1.5">
      <span class="section-label text-[10px]">
        {{ fromCatalogue ? (candidates.length > 1 ? 'Or it could be' : 'Matched to') : 'Could it be one of these?' }}
      </span>
      <ul class="flex flex-col">
        <li
          v-for="(c, index) in candidates"
          :key="index"
          class="flex items-center gap-1.5 rounded px-1 py-0.5"
          :class="{ 'bg-surface-2': fromCatalogue && proposal?.chosen === index }"
        >
          <div class="min-w-0 flex-1">
            <div class="truncate">{{ c.request.artist }} – {{ c.request.title }}</div>
            <div class="truncate text-[10px] text-text-muted">{{ describe(c) }}</div>
          </div>
          <span v-if="fromCatalogue && proposal?.chosen === index" class="shrink-0 text-[10px] text-text-muted">Using</span>
          <button
            v-else
            :class="buttonClass"
            class="shrink-0 bg-surface-2 hover:bg-surface-3"
            :disabled="busy"
            title="Tag the file as this catalogue track"
            @click="choose(index)"
          >
            Use
          </button>
        </li>
      </ul>
      <button
        v-if="fromCatalogue"
        :class="buttonClass"
        class="self-start bg-surface-2 hover:bg-surface-3"
        :disabled="busy"
        title="It's none of these, a bootleg or an edit, say: keep the file's own tags, to correct by hand"
        @click="choose(null)"
      >
        None of these
      </button>
    </div>

    <p v-if="item.status === 'pending'" class="text-text-muted">Identifying…</p>
    <p v-else-if="item.status === 'organized'" class="text-status-ok">Identified: its tags and file name are right.</p>
    <p v-else-if="item.status === 'applied'" class="text-status-ok">Tagged and filed.</p>
    <p v-else-if="item.status === 'unmatched' && !proposal" class="text-text-muted">No confident match on MusicBrainz.</p>
    <p v-if="item.error" class="break-words text-status-error">{{ item.error }}</p>
    <p v-if="error" class="break-words text-status-error">{{ error }}</p>
  </div>
</template>
