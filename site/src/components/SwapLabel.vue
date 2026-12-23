<script setup lang="ts">
const { labels, current } = defineProps<{
  /** Every label the button can show: it keeps the width of the longest */
  labels: string[];
  current: number;
}>();
</script>

<template>
  <span class="swap-label">
    <span
      v-for="(label, index) in labels"
      :key="label"
      class="swap-label__text"
      :class="{
        'swap-label__text--set': index < current,
        'swap-label__text--below': index > current,
      }">
      {{ label }}
    </span>
  </span>
</template>

<style lang="scss" scoped>
.swap-label {
  display: inline-grid;
  overflow: hidden;
  text-align: center;
}

.swap-label__text {
  grid-area: 1 / 1;
  transition:
    transform 0.45s cubic-bezier(0.3, 0.9, 0.3, 1),
    opacity 0.3s,
    visibility 0.45s;
}

.swap-label__text--set,
.swap-label__text--below {
  visibility: hidden;
  opacity: 0;
}

.swap-label__text--set {
  transform: translateY(-100%);
}

.swap-label__text--below {
  transform: translateY(100%);
}
</style>
