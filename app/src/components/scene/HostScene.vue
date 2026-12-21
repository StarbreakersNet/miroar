<script setup lang="ts">
import type { SceneScreen, SceneState } from "@/types/Scene";

const {
  screens,
  selected = null,
  state,
  canChoose = false,
  progress,
} = defineProps<{
  screens: SceneScreen[];
  selected?: string | null;
  /** The sun: down, on the horizon, on its way up, up */
  state: SceneState;
  /** The screens are buttons that choose the one to watch */
  canChoose?: boolean;
  /** 0 to 1: how far the sun has come up, instead of the state's height */
  progress?: number;
}>();

const emit = defineEmits<{ chosen: [id: string] }>();

function choose(screen: SceneScreen) {
  if (canChoose && screen.canStream && screen.id !== selected) {
    emit("chosen", screen.id);
  }
}
</script>

<template>
  <div
    class="scene"
    :class="[`scene--${state}`, { 'scene--measured': progress !== undefined }]"
    :style="{ '--progress': progress }">
    <div class="scene-sky scene-sky--dawn" />
    <div class="scene-sky scene-sky--live" />
    <div class="scene-water" />
    <div class="scene-horizon" />
    <div class="scene-row">
      <component
        :is="canChoose ? 'button' : 'div'"
        v-for="screen in screens"
        :key="screen.id"
        :aria-label="canChoose ? screen.name : undefined"
        :aria-pressed="canChoose ? screen.id === selected : undefined"
        class="scene-screen"
        :class="{ 'scene-screen--on': screen.id === selected, 'scene-screen--free': canChoose }"
        :disabled="canChoose ? !screen.canStream : undefined"
        :style="{ '--ratio': screen.ratio }"
        :title="screen.note"
        :type="canChoose ? 'button' : undefined"
        @click="choose(screen)">
        <span class="scene-glass">
          <span class="scene-sun" />
        </span>
        <span v-if="screens.length > 1" class="scene-name">{{ screen.name }}</span>
        <span class="scene-reflection"><span class="scene-sun scene-sun--mirror" /></span>
      </component>
    </div>
  </div>
</template>

<style lang="scss" scoped>
// Every movement is a transform or an opacity, and nothing loops: the client may be decoding
.scene {
  --water: 74px;
  --height: 112px;
  --rise: 0.95s cubic-bezier(0.22, 0.9, 0.3, 1);

  position: absolute;
  inset: 0;
  overflow: hidden;
  background: var(--mr-night);
  container: scene / size;
}

// A small scene beside the text, then a thumbnail
@container scene (max-height: 240px) {
  .scene-row,
  .scene-sky,
  .scene-water,
  .scene-horizon {
    --water: 36px;
    --height: 62px;
  }

  .scene-reflection {
    height: 26px !important;
  }
}

@container scene (max-height: 60px) {
  .scene-row,
  .scene-sky,
  .scene-water,
  .scene-horizon {
    --water: 10px;
    --height: 20px;
  }

  .scene-row {
    right: 4px !important;
    left: 4px !important;
  }

  .scene-screen::before {
    padding: 2px 2px 0 !important;
    border-radius: 5px 5px 0 0 !important;
  }
}

.scene-sky {
  position: absolute;
  inset: 0 0 var(--water);
  opacity: 0;
  transition: opacity var(--rise);
}

.scene-sky--dawn {
  background:
    radial-gradient(70% 90% at 50% 100%, var(--mr-dawn-glow), transparent 72%), var(--mr-dawn-sky);
}

.scene-sky--live {
  background:
    radial-gradient(80% 130% at 50% 100%, var(--mr-live-glow), transparent 74%), var(--mr-live-sky);
}

.scene--dawn .scene-sky--dawn,
.scene--rising .scene-sky--dawn,
.scene--live .scene-sky--live {
  opacity: 1;
}

.scene-water {
  position: absolute;
  inset: auto 0 0;
  height: var(--water);
  background: var(--mr-water);
}

.scene-horizon {
  position: absolute;
  right: 0;
  bottom: calc(var(--water) - 1px);
  left: 0;
  height: 2px;
  background: linear-gradient(
    90deg,
    transparent,
    #c026d3 22%,
    #e879d9 50%,
    #c026d3 78%,
    transparent
  );
  opacity: 0.9;
  transition: opacity var(--rise);
}

.scene--night .scene-horizon {
  opacity: 0.3;
}

.scene-row {
  position: absolute;
  right: 24px;
  bottom: var(--water);
  left: 24px;
  display: flex;
  gap: 28px;
  align-items: flex-end;
  justify-content: center;
}

.scene-screen {
  position: relative;
  flex: var(--ratio) var(--ratio) 0;
  max-width: calc(var(--height) * var(--ratio));
  aspect-ratio: var(--ratio);
  margin: 0;
  padding: 0;
  font: inherit;
  color: var(--mr-text-2);
  background: none;
  border: 0;
  container-type: size;

  // The logo's frame: open at the bottom, standing on the horizon
  &::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: 1;
    padding: 3px 3px 0;
    border-radius: 12px 12px 0 0;
    background: linear-gradient(135deg, #f9a8d4, #c026d3);
    mask:
      linear-gradient(#000 0 0) content-box exclude,
      linear-gradient(#000 0 0);
    opacity: 0.28;
    transition: opacity 0.25s ease;
    pointer-events: none;
  }
}

.scene-screen--on::before {
  opacity: 1;
}

.scene--night .scene-screen--on::before {
  opacity: 0.45;
}

.scene-screen--free {
  cursor: pointer;

  &:hover:not(:disabled)::before {
    opacity: 1;
  }

  &:focus-visible {
    outline: 2px solid var(--mr-primary);
    outline-offset: 4px;
    border-radius: 12px 12px 0 0;
  }

  &:disabled {
    cursor: not-allowed;

    &::before {
      opacity: 0.14;
    }
  }
}

.scene-glass {
  position: absolute;
  inset: 2px 2px 0;
  overflow: hidden;
  border-radius: 10px 10px 0 0;
  background: var(--mr-glass);
}

// The chosen screen lights up with the stream
.scene-glass::before {
  content: "";
  position: absolute;
  inset: 0;
  background: var(--mr-screen-lit);
  opacity: 0;
  transition: opacity var(--rise);
}

.scene--live .scene-screen--on .scene-glass::before {
  opacity: 1;
}

.scene-sun {
  position: absolute;
  bottom: 0;
  left: 50%;
  width: 64cqh;
  height: 64cqh;
  margin-left: -32cqh;
  border-radius: 50%;
  background: linear-gradient(180deg, #f9a8d4, #c026d3);
  transform: translateY(104%);
  transition: transform var(--rise);
}

.scene--dawn .scene-screen--on .scene-sun {
  transform: translateY(50%);
}

// As long as the connection may take: it slows down and never stops on a wrong step
.scene--rising .scene-screen--on .scene-sun {
  transform: translateY(4%);
  transition: transform 3s cubic-bezier(0.15, 0.7, 0.2, 1);
}

.scene--live .scene-screen--on .scene-sun {
  transform: translateY(-26%);
}

.scene--measured .scene-screen--on .scene-sun:not(.scene-sun--mirror) {
  transform: translateY(calc(100% - 126% * var(--progress)));
  transition: transform 0.4s ease;
}

.scene-reflection {
  position: absolute;
  top: calc(100% + 3px);
  right: 0;
  left: 0;
  height: 40px;
  overflow: hidden;
  pointer-events: none;
  opacity: 0;
  transition: opacity 0.5s ease;
  mask:
    repeating-linear-gradient(#000 0 4px, transparent 4px 9px) intersect,
    linear-gradient(rgb(0 0 0 / 75%), transparent);
}

.scene-screen--on .scene-reflection {
  opacity: 1;
}

.scene--night .scene-reflection {
  opacity: 0;
}

.scene-sun.scene-sun--mirror {
  top: 0;
  bottom: auto;
  background: linear-gradient(0deg, #f9a8d4, #c026d3);
  transform: translateY(-104%);
}

.scene--dawn .scene-screen--on .scene-sun--mirror,
.scene--rising .scene-screen--on .scene-sun--mirror,
.scene--live .scene-screen--on .scene-sun--mirror {
  transform: translateY(-50%);
}

.scene-name {
  position: absolute;
  inset: 0 10px;
  display: grid;
  place-content: center;
  overflow: hidden;
  font-size: 12px;
  text-overflow: ellipsis;
  white-space: nowrap;
  transition: opacity 0.25s ease;
}

.scene-screen--on .scene-name {
  opacity: 0;
}

.scene-screen:disabled .scene-name {
  opacity: 0.6;
}

@media (prefers-reduced-motion: reduce) {
  .scene *,
  .scene *::before {
    transition: none !important;
  }
}
</style>
