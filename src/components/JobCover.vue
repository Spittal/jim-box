<script setup lang="ts">
import { computed } from 'vue';
import CoverArt from '@/components/CoverArt.vue';
import LibraryCover from '@/components/LibraryCover.vue';
import type { Job } from '@/types/job';

/**
 * A download's artwork: its search result's, if it had any; once it's in
 * the library, the file's own (a track found on Soulseek or YouTube Music
 * has no other, and a sure match's artwork is written into the file); until
 * then, the artwork of what it was identified as.
 */
const props = defineProps<{ job: Job; large?: boolean }>();

const requested = computed(() => (props.large ? props.job.request.coverXlUrl : null) ?? props.job.request.coverUrl);
const file = computed(() => (props.job.status === 'completed' ? props.job.outputPath : null));
const identified = computed(() => props.job.metadata?.coverArtUrls[0] ?? null);
</script>

<template>
  <CoverArt v-if="requested" :src="requested" />
  <LibraryCover v-else-if="file" :path="file" :thumb="!large" />
  <CoverArt v-else :src="identified" />
</template>
