<script setup lang="ts">
const { title, note, showNote } = defineProps<{
  title: string;
  note: string;
  showNote: boolean;
}>();

defineSlots<{
  action?: () => unknown;
  /** The rows: keyed `<finder-row>` */
  default?: () => unknown;
  footer?: () => unknown;
}>();
</script>

<template>
  <section class="finder-section">
    <header class="finder-section-head">
      <h2>{{ title }}</h2>
      <slot name="action" />
    </header>
    <transition name="fade">
      <p v-if="showNote" class="finder-section-note">{{ note }}</p>
    </transition>
    <transition-group class="finder-section-list" name="finder-section-row" tag="ul">
      <slot />
    </transition-group>
    <slot name="footer" />
  </section>
</template>

<style lang="scss" scoped>
.finder-section {
  margin-top: 8px;
}

.finder-section-head {
  display: flex;
  gap: 6px;
  align-items: center;

  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
}

.finder-section-note {
  margin: 8px 0;
  font-size: 13px;
  color: var(--mr-text-2);
}

.finder-section-list {
  position: relative;
  margin: 6px 0;
  padding: 0;
  list-style: none;
}

.finder-section-row-leave-active {
  transition: opacity 0.2s ease;
}

.finder-section-row-leave-to {
  opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
  .finder-section-row-leave-active {
    transition: none;
  }
}
</style>
