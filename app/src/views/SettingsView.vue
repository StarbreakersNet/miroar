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
import UpdateCard from "@/components/UpdateCard.vue";
import {
  BITRATE_MAX_MBPS,
  BITRATE_MIN_MBPS,
  FPS_PRESETS,
  HDR_PEAK_MAX_NITS,
  HDR_PEAK_MIN_NITS,
  RESOLUTION_PRESETS,
} from "@/models/VideoPreset";
import { useAppStore } from "@/stores/app";
import { usePreferencesStore, type LanguagePreference } from "@/stores/preferences";
import { useStreamStore } from "@/stores/stream";
import { resolutionLabel } from "@/utils/videoFormat";
import type { Scaling, WindowMode, WindowPlacement } from "@/types/Video";

const appStore = useAppStore();
const streamStore = useStreamStore();
const preferencesStore = usePreferencesStore();
const { t } = useI18n();

const WINDOW_MODES: WindowMode[] = ["windowed", "borderless", "fullscreen"];
const WINDOW_PLACEMENTS: WindowPlacement[] = ["remembered", "center", "topHalf", "bottomHalf"];
const SCALINGS: Scaling[] = ["fit", "fill", "stretch", "integer", "native"];
// Each language is written in itself, whatever the current language
const LANGUAGE_NAMES: Record<Exclude<LanguagePreference, "system">, string> = {
  fr: "Français",
  en: "English",
};

const resolutionOptions = computed(() => [
  { label: t("settings.resolutionNative"), value: "0x0" },
  ...RESOLUTION_PRESETS.map(resolution => ({
    label: resolutionLabel(resolution),
    value: `${resolution.width}x${resolution.height}`,
  })),
]);
const fpsOptions = computed(() =>
  FPS_PRESETS.map(fps => ({ label: t("settings.fpsValue", { fps }), value: fps }))
);

const resolutionKey = computed({
  get: () => {
    const resolution = streamStore.settings?.format.resolution;
    return resolution ? `${resolution.width}x${resolution.height}` : null;
  },
  set: (key: string | null) => {
    if (key && streamStore.settings) {
      const [width, height] = key.split("x").map(Number);
      streamStore.settings.format.resolution = { width, height };
    }
  },
});

const bitrateMbps = computed({
  get: () => (streamStore.settings ? streamStore.settings.format.bitrateKbps / 1000 : null),
  set: (value: number | null) => {
    if (value !== null && streamStore.settings) {
      streamStore.settings.format.bitrateKbps = Math.round(value * 1000);
    }
  },
});

const hdrPeakNits = computed({
  get: () => streamStore.settings?.window.hdrPeakNits ?? null,
  set: (value: number | null) => {
    if (value !== null && streamStore.settings) {
      streamStore.settings.window.hdrPeakNits = Math.round(value);
    }
  },
});

const canUseHdr = computed(
  () => appStore.info?.capabilities.hdr === true && streamStore.settings?.format.bitDepth === "10"
);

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
      <h-form v-if="streamStore.settings" label-placement="left" label-width="auto">
        <h-form-item :label="t('settings.resolution')">
          <h-flex vertical :size="4">
            <h-select
              v-model:value="resolutionKey"
              class="settings-field"
              :options="resolutionOptions" />
            <h-text depth="3">{{ t("settings.resolutionHelp") }}</h-text>
          </h-flex>
        </h-form-item>
        <h-form-item :label="t('settings.fps')">
          <h-select
            v-model:value="streamStore.settings.format.fps"
            class="settings-field"
            :options="fpsOptions" />
        </h-form-item>
        <h-form-item :label="t('settings.chroma')">
          <h-radio-group v-model:value="streamStore.settings.format.chroma">
            <h-radio-button value="yuv444">{{ t("settings.chroma444") }}</h-radio-button>
            <h-radio-button value="yuv420">{{ t("settings.chroma420") }}</h-radio-button>
          </h-radio-group>
        </h-form-item>
        <h-form-item :label="t('settings.bitDepth')">
          <h-radio-group v-model:value="streamStore.settings.format.bitDepth">
            <h-radio-button value="10">{{ t("settings.bits", { bits: 10 }) }}</h-radio-button>
            <h-radio-button value="8">{{ t("settings.bits", { bits: 8 }) }}</h-radio-button>
          </h-radio-group>
        </h-form-item>
        <h-form-item :label="t('settings.hdr')">
          <h-switch v-model:value="streamStore.settings.format.hdr" :disabled="!canUseHdr" />
        </h-form-item>
        <h-form-item :label="t('settings.hdrPeak')">
          <h-input-number
            v-model:value="hdrPeakNits"
            class="settings-field"
            :disabled="!streamStore.settings.format.hdr"
            :max="HDR_PEAK_MAX_NITS"
            :min="HDR_PEAK_MIN_NITS"
            :step="100">
            <template #suffix>nits</template>
          </h-input-number>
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
          <h-text v-if="streamStore.settings?.format.hdr" depth="3">
            {{ t("settings.hdrHelp") }} {{ t("settings.hdrPeakHelp") }}
          </h-text>
        </transition>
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
    <h-card v-if="streamStore.settings" size="small" :title="t('settings.windowTitle')">
      <h-form label-placement="left" label-width="auto">
        <h-form-item :label="t('settings.windowModeLabel')">
          <h-radio-group v-model:value="streamStore.settings.window.mode">
            <h-radio-button v-for="mode in WINDOW_MODES" :key="mode" :value="mode">
              {{ t(`settings.windowMode.${mode}`) }}
            </h-radio-button>
          </h-radio-group>
        </h-form-item>
        <h-form-item :label="t('settings.placementLabel')">
          <h-radio-group
            v-model:value="streamStore.settings.window.placement"
            :disabled="streamStore.settings.window.mode === 'fullscreen'">
            <h-radio-button
              v-for="placement in WINDOW_PLACEMENTS"
              :key="placement"
              :value="placement">
              {{ t(`settings.placement.${placement}`) }}
            </h-radio-button>
          </h-radio-group>
        </h-form-item>
        <h-form-item :label="t('settings.scalingLabel')">
          <h-flex vertical :size="4">
            <h-radio-group v-model:value="streamStore.settings.window.scaling">
              <h-radio-button v-for="scaling in SCALINGS" :key="scaling" :value="scaling">
                {{ t(`settings.scaling.${scaling}`) }}
              </h-radio-button>
            </h-radio-group>
            <h-text depth="3">
              {{ t(`settings.scalingHelp.${streamStore.settings.window.scaling}`) }}
            </h-text>
          </h-flex>
        </h-form-item>
        <h-form-item :label="t('settings.showStats')">
          <h-switch v-model:value="streamStore.settings.window.showStats" />
        </h-form-item>
        <h-form-item :label="t('settings.audio')">
          <h-switch v-model:value="streamStore.settings.audio" />
        </h-form-item>
      </h-form>
      <p class="help-text">{{ t("settings.windowHelp") }}</p>
    </h-card>
    <h-card size="small" :title="t('settings.interfaceTitle')">
      <h-form label-placement="left" label-width="auto">
        <h-form-item :label="t('settings.language')">
          <h-radio-group v-model:value="preferencesStore.language">
            <h-radio-button value="system">{{ t("settings.systemLanguage") }}</h-radio-button>
            <h-radio-button v-for="(name, code) in LANGUAGE_NAMES" :key="code" :value="code">
              {{ name }}
            </h-radio-button>
          </h-radio-group>
        </h-form-item>
      </h-form>
    </h-card>
    <update-card />
  </h-flex>
</template>

<style scoped lang="scss">
.settings-field {
  width: 260px;
}
</style>
