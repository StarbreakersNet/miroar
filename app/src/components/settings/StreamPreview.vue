<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import SunrisePicture from "@/components/scene/SunrisePicture.vue";
import FactList from "@/components/session/FactList.vue";
import ChromaLens from "@/components/settings/ChromaLens.vue";
import { useStreamSource } from "@/composables/useStreamSource";
import { useTween } from "@/composables/useTween";
import { useAppStore } from "@/stores/app";
import { formatFigure } from "@/utils/figure";
import { pixelRate, rawBitrateMbps, streamedResolution } from "@/utils/videoFormat";
import type { VideoFormat } from "@/types/Video";

const format = defineModel<VideoFormat>({ required: true });

const appStore = useAppStore();
const { t, locale } = useI18n();
const source = useStreamSource();

const sent = computed(() => streamedResolution(source.value, format.value.resolution));
const ratio = computed(() => source.value.width / source.value.height);
const zoom = computed(() => sent.value.width / source.value.width);

const interval = useTween(() => 1000 / format.value.fps);
const compression = useTween(
  () => rawBitrateMbps(sent.value, format.value) / (format.value.bitrateKbps / 1000)
);
const load = useTween(() => {
  const most = appStore.info?.capabilities.maxPixelRate ?? 0;
  return most ? (pixelRate(sent.value, format.value.fps) / most) * 100 : 0;
});

const chromaLabel = computed(() => (format.value.chroma === "yuv444" ? "4:4:4" : "4:2:0"));
const facts = computed(() => [
  {
    key: "size",
    figure: `${sent.value.width} × ${sent.value.height}`,
    unit: t("settings.preview.received"),
  },
  {
    key: "pace",
    figure: formatFigure(interval.value, locale.value, 1),
    unit: t("settings.preview.interval"),
  },
  {
    key: "weight",
    figure: formatFigure(compression.value, locale.value),
    unit: t("settings.preview.lighter"),
  },
  {
    key: "load",
    figure: `${formatFigure(load.value, locale.value)} %`,
    unit: t("settings.preview.load"),
  },
]);

function toggleChroma() {
  format.value.chroma = format.value.chroma === "yuv444" ? "yuv420" : "yuv444";
}
</script>

<template>
  <div class="stream-preview">
    <div class="stream-preview-stage" :style="{ '--ratio': ratio }">
      <div class="stream-preview-frame" :class="{ 'stream-preview-frame--reduced': zoom < 1 }">
        <div class="stream-preview-picture" :style="{ transform: `scale(${zoom})` }">
          <sunrise-picture
            :banded="format.bitDepth === '8'"
            :hdr="format.hdr && format.bitDepth === '10'"
            :ratio="ratio" />
        </div>
      </div>
      <button
        :aria-label="t('settings.preview.lens', { chroma: chromaLabel })"
        class="stream-preview-lens"
        :title="t('settings.preview.lensHint')"
        type="button"
        @click="toggleChroma()">
        <chroma-lens :chroma="format.chroma" />
        <span>{{ chromaLabel }}</span>
      </button>
    </div>
    <fact-list :facts="facts" />
  </div>
</template>

<style lang="scss" scoped>
.stream-preview {
  display: grid;
  gap: 12px;
  padding-bottom: 16px;
}

.stream-preview-stage {
  position: relative;
  display: grid;
  place-items: center;
  padding: 16px;
  background: var(--mr-dawn-sky);
  border-radius: 10px;
}

.stream-preview-frame {
  width: min(100%, 132px * var(--ratio));
  aspect-ratio: var(--ratio);
  border-radius: 8px;
}

// The host's display around the smaller picture it sends
.stream-preview-frame--reduced {
  outline: 1px dashed var(--mr-text-3);
}

.stream-preview-picture {
  height: 100%;
  overflow: hidden;
  border-radius: 8px;
  transition: transform 0.4s cubic-bezier(0.22, 0.9, 0.3, 1);
}

.stream-preview-lens {
  position: absolute;
  right: 24px;
  bottom: 25px;
  width: 114px;
  height: 114px;
  padding: 0;
  overflow: hidden;
  font: inherit;
  cursor: pointer;
  background: #1c1030;
  border: 3px solid var(--mr-primary);
  border-radius: 50%;
  transition: transform 0.2s ease;

  &:hover {
    transform: scale(1.04);
  }

  &:focus-visible {
    outline: 2px solid var(--mr-text);
    outline-offset: 3px;
  }

  span {
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    padding: 2px 0 6px;
    font-size: 12px;
    font-weight: 600;
    color: #22171d;
    background: #f9a8d4;
  }
}

@media (prefers-reduced-motion: reduce) {
  .stream-preview-picture,
  .stream-preview-lens {
    transition: none;
  }
}
</style>
