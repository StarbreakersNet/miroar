<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { IconVolume, IconVolumeOff } from "@tabler/icons-vue";
import HIcon from "@/components/c/hIcon.vue";
import SunrisePicture from "@/components/scene/SunrisePicture.vue";
import TestPatternPicture from "@/components/scene/TestPatternPicture.vue";
import { useTween } from "@/composables/useTween";
import { BITRATE_MAX_MBPS } from "@/models/VideoPreset";
import { useHostingStore } from "@/stores/hosting";
import { formatFigure } from "@/utils/figure";
import type { HostSettings } from "@/types/Hosting";

const settings = defineModel<HostSettings>({ required: true });

const hostingStore = useHostingStore();
const { t, locale } = useI18n();

const session = computed(() => hostingStore.status?.session ?? null);
const ratio = computed(() => {
  const size = session.value?.format?.resolution;
  return size?.height ? size.width / size.height : 16 / 9;
});
const max = computed(() => settings.value.maxBitrateKbps / 1000);
const asked = computed(() => (session.value?.format?.bitrateKbps ?? 0) / 1000);
const shownMax = useTween(() => max.value);
const caption = computed(() => {
  const name = session.value?.clientName;
  if (!name || !asked.value) {
    return t("hostSettings.broadcast.idle");
  }
  const isLimited = asked.value > max.value;
  return t(isLimited ? "hostSettings.broadcast.limited" : "hostSettings.broadcast.passes", {
    name,
    bitrate: formatFigure(asked.value, locale.value),
  });
});
const patternLabel = computed(() =>
  t(
    settings.value.testPattern
      ? "hostSettings.broadcast.showScreen"
      : "hostSettings.broadcast.showPattern"
  )
);

function share(mbps: number) {
  return Math.min(1, mbps / BITRATE_MAX_MBPS);
}

function togglePattern() {
  settings.value.testPattern = !settings.value.testPattern;
}
</script>

<template>
  <div class="broadcast-preview">
    <div class="broadcast-stage" :style="{ '--ratio': ratio }">
      <div class="broadcast-end">
        <button
          :aria-label="patternLabel"
          class="broadcast-screen broadcast-screen--button"
          :title="patternLabel"
          type="button"
          @click="togglePattern()">
          <sunrise-picture :ratio="ratio" />
          <test-pattern-picture
            class="broadcast-pattern"
            :class="{ 'broadcast-pattern--on': settings.testPattern }" />
        </button>
        <span>{{ hostingStore.status?.name ?? t("hostSettings.broadcast.host") }}</span>
      </div>
      <div class="broadcast-link">
        <strong>
          {{ formatFigure(shownMax, locale) }}
          <small>{{ t("hostSettings.broadcast.max") }}</small>
        </strong>
        <div class="broadcast-pipe">
          <i class="broadcast-pipe-max" :style="{ transform: `scaleY(${share(max)})` }" />
          <i
            v-if="asked"
            class="broadcast-pipe-asked"
            :style="{ transform: `scaleY(${share(Math.min(asked, max))})` }" />
        </div>
        <div class="broadcast-sound" :class="{ 'broadcast-sound--off': !settings.audio }">
          <h-icon :size="16">
            <icon-volume v-if="settings.audio" />
            <icon-volume-off v-else />
          </h-icon>
          <span class="broadcast-sound-line" />
        </div>
      </div>
      <div class="broadcast-end">
        <div class="broadcast-screen" :class="{ 'broadcast-screen--idle': !session }">
          <sunrise-picture :ratio="ratio" />
          <test-pattern-picture
            class="broadcast-pattern"
            :class="{ 'broadcast-pattern--on': settings.testPattern }" />
        </div>
        <span>{{ session?.clientName ?? t("hostSettings.broadcast.client") }}</span>
      </div>
    </div>
    <p class="broadcast-caption">{{ caption }}</p>
  </div>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.broadcast-preview {
  display: grid;
  gap: 12px;
  padding-bottom: 16px;
}

.broadcast-stage {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(110px, 0.8fr) minmax(0, 1fr);
  align-items: center;
  padding: 22px 20px 14px;
  background: var(--mr-dawn-sky);
  border-radius: 10px;
}

.broadcast-end {
  display: grid;
  gap: 8px;
  justify-items: center;
  font-size: variables.$font-size-help;
  color: var(--mr-text-2);
}

.broadcast-screen {
  position: relative;
  box-sizing: border-box;
  width: min(100%, 128px * var(--ratio));
  padding: 0;
  overflow: hidden;
  aspect-ratio: var(--ratio);
  background: none;
  border: 3px solid var(--mr-dawn-bright);
  border-radius: 9px;
  transition: opacity 0.3s ease;
}

.broadcast-screen--button {
  cursor: pointer;

  &:hover {
    border-color: var(--mr-primary);
  }

  &:focus-visible {
    outline: 2px solid var(--mr-primary);
    outline-offset: 3px;
  }
}

.broadcast-screen--idle {
  opacity: 0.35;
}

.broadcast-pattern {
  position: absolute;
  inset: 0;
  opacity: 0;
  transition: opacity 0.3s ease;
}

.broadcast-pattern--on {
  opacity: 1;
}

.broadcast-link {
  display: grid;
  gap: 6px;
  padding-bottom: 14px;
  text-align: center;

  strong {
    font-size: 20px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    line-height: 1.2;
  }

  small {
    display: block;
    font-size: variables.$font-size-help;
    font-weight: 400;
    color: var(--mr-text-2);
  }
}

.broadcast-pipe {
  position: relative;
  height: 48px;

  i {
    position: absolute;
    inset: 0;
    transition: transform 0.35s cubic-bezier(0.22, 0.9, 0.3, 1);
  }
}

.broadcast-pipe-max {
  background: color-mix(in srgb, var(--mr-dawn-bright) 30%, transparent);
}

.broadcast-pipe-asked {
  background: linear-gradient(90deg, #d946ef, #f9a8d4 50%, #d946ef);
}

.broadcast-sound {
  position: relative;
  display: grid;
  place-items: center;
  color: var(--mr-text);
}

.broadcast-sound-line {
  position: absolute;
  top: 50%;
  right: 0;
  left: 0;
  height: 3px;
  background: linear-gradient(
    90deg,
    var(--mr-info) calc(50% - 16px),
    transparent calc(50% - 16px) calc(50% + 16px),
    var(--mr-info) calc(50% + 16px)
  );
  transition: opacity 0.3s ease;
}

.broadcast-sound--off {
  color: var(--mr-text-3);

  .broadcast-sound-line {
    opacity: 0;
  }
}

.broadcast-caption {
  margin: 0;
  font-size: variables.$font-size-help;
  color: var(--mr-text-2);
}

@media (prefers-reduced-motion: reduce) {
  .broadcast-screen,
  .broadcast-pattern,
  .broadcast-pipe i,
  .broadcast-sound-line {
    transition: none;
  }
}
</style>
