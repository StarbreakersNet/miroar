<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import SunrisePicture from "@/components/scene/SunrisePicture.vue";
import { useStreamSource } from "@/composables/useStreamSource";
import { pictureBox, titleBarHeight, windowBox, type Box } from "@/utils/windowLayout";
import type { Resolution, WindowOptions, WindowPlacement } from "@/types/Video";

const options = defineModel<WindowOptions>({ required: true });

const PLACES: WindowPlacement[] = ["topHalf", "center", "bottomHalf"];

const source = useStreamSource();
const { t } = useI18n();

// The screen this window is on, in real pixels
const screen: Resolution = {
  width: window.screen.width * window.devicePixelRatio,
  height: window.screen.height * window.devicePixelRatio,
};

const frame = computed(() => windowBox(options.value, source.value, screen));
const picture = computed(() => pictureBox(options.value, frame.value, source.value, screen));
const barShare = computed(() => `${(titleBarHeight(options.value) / frame.value.height) * 100}%`);

function percent(box: Box) {
  return {
    left: `${box.x * 100}%`,
    top: `${box.y * 100}%`,
    width: `${box.width * 100}%`,
    height: `${box.height * 100}%`,
  };
}
</script>

<template>
  <div class="window-preview">
    <div
      class="window-preview-screen"
      :style="{ aspectRatio: `${screen.width} / ${screen.height}` }">
      <div
        class="window-preview-window"
        :class="{
          'window-preview-window--outline': options.hasOutline || options.mode === 'windowed',
        }"
        :style="percent(frame)">
        <div class="window-preview-bar" :style="{ height: barShare }">
          <i />
          <i />
          <i />
        </div>
        <div class="window-preview-content">
          <div class="window-preview-picture" :style="percent(picture)">
            <sunrise-picture :ratio="source.width / source.height" />
          </div>
          <transition name="fade">
            <div v-if="options.showStats" class="window-preview-stats">
              <b />
              <b />
              <template v-if="options.showDetailedStats">
                <b />
                <b />
              </template>
            </div>
          </transition>
        </div>
      </div>
      <button
        v-for="place in PLACES"
        :key="place"
        :aria-pressed="options.placement === place"
        class="window-preview-place"
        :disabled="options.mode === 'fullscreen'"
        type="button"
        @click="options.placement = place">
        <span>{{ t(`settings.placement.${place}`) }}</span>
      </button>
    </div>
    <p>{{ t("settings.windowPreview") }}</p>
  </div>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.window-preview {
  display: grid;
  gap: 10px;
  justify-items: center;
  padding: 4px 0 16px;

  p {
    margin: 0;
    font-size: variables.$font-size-help;
    color: var(--mr-text-2);
  }
}

.window-preview-screen {
  position: relative;
  display: grid;
  grid-template-rows: repeat(3, 1fr);
  width: min(100%, 420px);
  overflow: hidden;
  background: linear-gradient(160deg, var(--mr-desk-top), var(--mr-desk-bottom));
  border: 5px solid var(--mr-bezel);
  border-radius: 12px;
}

.window-preview-window,
.window-preview-picture {
  position: absolute;
  transition:
    left 0.35s,
    top 0.35s,
    width 0.35s,
    height 0.35s;
  transition-timing-function: cubic-bezier(0.22, 0.9, 0.3, 1);
}

.window-preview-window {
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: #000;
}

.window-preview-window--outline {
  box-shadow:
    0 0 0 1px rgb(255 255 255 / 35%),
    0 6px 16px rgb(0 0 0 / 45%);
}

.window-preview-bar {
  display: flex;
  flex: none;
  gap: 3px;
  align-items: center;
  padding-left: 5px;
  overflow: hidden;
  background: #4a4046;

  i {
    width: 5px;
    height: 5px;
    background: #ff5f57;
    border-radius: 50%;

    &:nth-child(2) {
      background: #febc2e;
    }

    &:nth-child(3) {
      background: #28c840;
    }
  }
}

.window-preview-content {
  position: relative;
  flex: 1;
  overflow: hidden;
}

.window-preview-stats {
  position: absolute;
  top: 6px;
  left: 6px;
  display: grid;
  gap: 3px;
  padding: 5px;
  background: rgb(20 10 18 / 72%);
  border-radius: 4px;

  b {
    width: 26px;
    height: 2px;
    background: rgb(255 255 255 / 75%);

    &:nth-child(even) {
      width: 18px;
    }
  }
}

.window-preview-place {
  position: relative;
  display: grid;
  place-content: center;
  padding: 0;
  font: inherit;
  font-size: 12px;
  color: #fff;
  cursor: pointer;
  background: transparent;
  border: 0;

  span {
    padding: 3px 9px;
    background: rgb(20 10 18 / 82%);
    border-radius: 6px;
    opacity: 0;
    transition: opacity 0.15s ease;
  }

  &:hover:not(:disabled) span,
  &:focus-visible span {
    opacity: 1;
  }

  &:disabled {
    cursor: default;
  }
}

@media (prefers-reduced-motion: reduce) {
  .window-preview-window,
  .window-preview-picture {
    transition: none;
  }
}
</style>
