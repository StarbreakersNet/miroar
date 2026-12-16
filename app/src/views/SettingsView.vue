<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HForm from "@/components/c/hForm.vue";
import HFormItem from "@/components/c/hFormItem.vue";
import HInputNumber from "@/components/c/hInputNumber.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import HSelect from "@/components/c/hSelect.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import HText from "@/components/c/hText.vue";
import {
  BITRATE_MAX_MBPS,
  BITRATE_MIN_MBPS,
  FPS_PRESETS,
  RESOLUTION_PRESETS,
} from "@/models/VideoPreset";
import { useAppStore } from "@/stores/app";
import { useStreamStore } from "@/stores/stream";
import { resolutionLabel } from "@/utils/videoFormat";
import type { WindowMode } from "@/types/Video";

const appStore = useAppStore();
const streamStore = useStreamStore();
const { t } = useI18n();

const WINDOW_MODES: WindowMode[] = ["windowed", "borderless", "fullscreen"];

const resolutionOptions = RESOLUTION_PRESETS.map(resolution => ({
  label: resolutionLabel(resolution),
  value: `${resolution.width}x${resolution.height}`,
}));
const fpsOptions = FPS_PRESETS.map(fps => ({ label: `${fps} i/s`, value: fps }));

const resolutionKey = computed({
  get: () => {
    const resolution = streamStore.format?.resolution;
    return resolution ? `${resolution.width}x${resolution.height}` : null;
  },
  set: (key: string | null) => {
    if (key && streamStore.format) {
      const [width, height] = key.split("x").map(Number);
      streamStore.format.resolution = { width, height };
    }
  },
});

const bitrateMbps = computed({
  get: () => (streamStore.format ? streamStore.format.bitrateKbps / 1000 : null),
  set: (value: number | null) => {
    if (value !== null && streamStore.format) {
      streamStore.format.bitrateKbps = Math.round(value * 1000);
    }
  },
});

const decoderSummary = computed(() => {
  const capabilities = appStore.info?.capabilities;
  return capabilities
    ? t("settings.decoder", {
        fps: capabilities.maxFps,
        chroma: capabilities.maxChroma === "yuv444" ? "4:4:4" : "4:2:0",
        bits: capabilities.maxBitDepth,
      })
    : "";
});
</script>

<template>
  <h-flex vertical :size="16">
    <h-card size="small" :title="t('settings.formatTitle')">
      <h-form v-if="streamStore.format" label-placement="left" label-width="auto">
        <h-form-item :label="t('settings.resolution')">
          <h-select
            v-model:value="resolutionKey"
            class="settings-field"
            :options="resolutionOptions" />
        </h-form-item>
        <h-form-item :label="t('settings.fps')">
          <h-select
            v-model:value="streamStore.format.fps"
            class="settings-field"
            :options="fpsOptions" />
        </h-form-item>
        <h-form-item :label="t('settings.chroma')">
          <h-radio-group v-model:value="streamStore.format.chroma">
            <h-radio-button value="yuv444">{{ t("settings.chroma444") }}</h-radio-button>
            <h-radio-button value="yuv420">{{ t("settings.chroma420") }}</h-radio-button>
          </h-radio-group>
        </h-form-item>
        <h-form-item :label="t('settings.bitDepth')">
          <h-radio-group v-model:value="streamStore.format.bitDepth">
            <h-radio-button value="10">{{ t("settings.bits", { bits: 10 }) }}</h-radio-button>
            <h-radio-button value="8">{{ t("settings.bits", { bits: 8 }) }}</h-radio-button>
          </h-radio-group>
        </h-form-item>
        <h-form-item :label="t('settings.hdr')">
          <h-switch v-model:value="streamStore.format.hdr" disabled />
        </h-form-item>
        <h-form-item :label="t('settings.bitrate')">
          <h-input-number
            v-model:value="bitrateMbps"
            class="settings-field"
            :max="BITRATE_MAX_MBPS"
            :min="BITRATE_MIN_MBPS"
            :step="50">
            <template #suffix>Mbit/s</template>
          </h-input-number>
        </h-form-item>
      </h-form>
      <h-flex vertical :size="4">
        <h-text depth="3">{{ decoderSummary }}</h-text>
        <transition name="fade">
          <h-text v-if="streamStore.exceedsDecoder" type="warning">
            {{ t("settings.exceedsDecoder") }}
          </h-text>
        </transition>
      </h-flex>
      <template #action>
        <h-button @click="streamStore.resetFormat()">{{ t("settings.reset") }}</h-button>
      </template>
    </h-card>
    <h-card size="small" :title="t('settings.windowTitle')">
      <h-radio-group v-model:value="streamStore.windowMode">
        <h-radio-button v-for="mode in WINDOW_MODES" :key="mode" :value="mode">
          {{ t(`settings.windowMode.${mode}`) }}
        </h-radio-button>
      </h-radio-group>
      <p class="help-text">{{ t("settings.windowHelp") }}</p>
    </h-card>
  </h-flex>
</template>

<style scoped lang="scss">
.settings-field {
  width: 260px;
}
</style>
