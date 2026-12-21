<script setup lang="ts">
const { open } = defineProps<{ open: boolean }>();
</script>

<template>
  <div class="expand-block" :class="{ 'expand-block--open': open }" :inert="!open">
    <div class="expand-block-inner"><slot /></div>
  </div>
</template>

<style lang="scss" scoped>
.expand-block {
  display: grid;
  grid-template-rows: 0fr;
  opacity: 0;
  transition:
    grid-template-rows 0.35s cubic-bezier(0.22, 0.9, 0.3, 1),
    opacity 0.25s ease;
}

.expand-block--open {
  grid-template-rows: 1fr;
  opacity: 1;
}

.expand-block-inner {
  min-height: 0;
  overflow: hidden;
}

@media (prefers-reduced-motion: reduce) {
  .expand-block {
    transition: none;
  }
}
</style>
