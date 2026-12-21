<script setup lang="ts">
import { computed, useId } from "vue";

const { ratio } = defineProps<{
  /** Width over height */
  ratio: number;
}>();

const id = useId();

const width = computed(() => ratio * 100);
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
    </defs>
    <rect :fill="`url(#${id}-sky)`" height="70" :width="width" />
    <circle :cx="width / 2" cy="44" :fill="`url(#${id}-sun)`" r="25" />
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
</style>
