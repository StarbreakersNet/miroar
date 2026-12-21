<script setup lang="ts">
import HostScene from "@/components/scene/HostScene.vue";
import type { SceneState } from "@/types/Scene";

const { label, title, state, progress } = defineProps<{
  label: string;
  title: string;
  state: SceneState;
  /** 0 to 1: see `HostScene` */
  progress?: number;
}>();

const SCREENS = [{ id: "one", name: "", ratio: 16 / 9, canStream: true }];
</script>

<template>
  <section class="scene-tile">
    <div class="scene-tile-scene">
      <host-scene :progress="progress" :screens="SCREENS" selected="one" :state="state" />
    </div>
    <div class="scene-tile-body">
      <div class="scene-tile-text">
        <p class="scene-tile-label">{{ label }}</p>
        <p class="scene-tile-title">{{ title }}</p>
        <slot />
      </div>
      <div v-if="$slots.actions" class="scene-tile-actions"><slot name="actions" /></div>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.scene-tile {
  display: grid;
  grid-template-columns: variables.$scene-width-compact minmax(0, 1fr);
  min-height: 144px;
}

.scene-tile-scene {
  position: relative;
}

.scene-tile-body {
  display: flex;
  flex-wrap: wrap;
  gap: 12px 20px;
  align-items: center;
  padding: 16px 16px 16px 18px;
}

.scene-tile-text {
  flex: 1 1 260px;
  min-width: 0;
}

.scene-tile-label,
.scene-tile-title {
  margin: 0;
}

.scene-tile-label {
  font-size: variables.$font-size-help;
  color: var(--mr-text-2);
}

.scene-tile-title {
  overflow: hidden;
  font-size: 26px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  line-height: 1.25;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.scene-tile-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
