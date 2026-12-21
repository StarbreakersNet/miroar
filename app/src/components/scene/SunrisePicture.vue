<script setup lang="ts">
import { computed, useId } from "vue";

const {
  ratio,
  hdr = false,
  banded = false,
} = defineProps<{
  /** Width over height */
  ratio: number;
  /** Brighter highlights */
  hdr?: boolean;
  /** Visible steps in the sky, as with too few bits per color */
  banded?: boolean;
}>();

const BANDS = 9;

const id = useId();

const width = computed(() => ratio * 100);
const bands = computed(() =>
  Array.from({ length: BANDS }, (_, index) => ({
    y: (index * 70) / BANDS,
    share: `${Math.round((index / (BANDS - 1)) * 100)}%`,
  }))
);
</script>

<template>
  <svg class="sunrise-picture" preserveAspectRatio="none" :viewBox="`0 0 ${width} 100`">
    <defs>
      <linearGradient :id="`${id}-sky`" x1="0" x2="0" y1="0" y2="1">
        <stop offset="0" stop-color="#2c0f2a" />
        <stop offset="1" stop-color="#a0318f" />
      </linearGradient>
      <linearGradient :id="`${id}-sun`" x1="0" x2="0" y1="0" y2="1">
        <stop offset="0" stop-color="#f9a8d4" />
        <stop offset="1" stop-color="#c026d3" />
      </linearGradient>
      <radialGradient :id="`${id}-glow`">
        <stop offset="0" stop-color="#fff" />
        <stop offset="0.45" stop-color="#ffe3f3" stop-opacity="0.85" />
        <stop offset="1" stop-color="#f9a8d4" stop-opacity="0" />
      </radialGradient>
    </defs>
    <rect :fill="`url(#${id}-sky)`" height="70" :width="width" />
    <g class="sunrise-picture-bands" :class="{ 'sunrise-picture-shown': banded }">
      <rect
        v-for="band in bands"
        :key="band.y"
        :height="70 / BANDS + 0.3"
        :style="{ fill: `color-mix(in srgb, #a0318f ${band.share}, #2c0f2a)` }"
        :width="width"
        :y="band.y" />
    </g>
    <circle :cx="width / 2" cy="44" :fill="`url(#${id}-sun)`" r="25" />
    <circle
      class="sunrise-picture-glow"
      :class="{ 'sunrise-picture-shown': hdr }"
      :cx="width / 2"
      cy="42"
      :fill="`url(#${id}-glow)`"
      r="46" />
    <rect fill="#1e0c1b" height="30" :width="width" y="70" />
    <rect fill="#d946ef" height="1.6" :width="width" y="69.4" />
    <rect fill="#d946ef" height="4" opacity="0.6" width="42" :x="width / 2 - 21" y="75" />
    <rect fill="#d946ef" height="4" opacity="0.3" width="26" :x="width / 2 - 13" y="83" />
  </svg>
</template>

<style lang="scss" scoped>
.sunrise-picture {
  display: block;
  width: 100%;
  height: 100%;
}

.sunrise-picture-bands,
.sunrise-picture-glow {
  opacity: 0;
  transition: opacity 0.35s ease;
}

.sunrise-picture-shown {
  opacity: 1;
}

@media (prefers-reduced-motion: reduce) {
  .sunrise-picture-bands,
  .sunrise-picture-glow {
    transition: none;
  }
}
</style>
