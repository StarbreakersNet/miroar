<script setup lang="ts">
import { computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HInputNumber from "@/components/c/hInputNumber.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import HSelect from "@/components/c/hSelect.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import HText from "@/components/c/hText.vue";
import LanguageCard from "@/components/LanguageCard.vue";
import NetworkInterfaceSelect from "@/components/NetworkInterfaceSelect.vue";
import SettingRow from "@/components/SettingRow.vue";
import StreamActionsSettings from "@/components/StreamActionsSettings.vue";
import UpdateCard from "@/components/UpdateCard.vue";
import {
  BITRATE_MAX_MBPS,
  BITRATE_MIN_MBPS,
  FPS_PRESETS,
  HDR_PEAK_MAX_NITS,
  HDR_PEAK_MIN_NITS,
  MIN_LOADER_MAX_SECONDS,
  RESOLUTION_PRESETS,
} from "@/models/VideoPreset";
import { useAppStore } from "@/stores/app";
import { useSessionStore } from "@/stores/session";
import { useStreamStore } from "@/stores/stream";
import { resolutionLabel } from "@/utils/videoFormat";
import type { Scaling, WindowMode, WindowPlacement } from "@/types/Video";

const appStore = useAppStore();
const streamStore = useStreamStore();
const sessionStore = useSessionStore();
const { t } = useI18n();

const WINDOW_MODES: WindowMode[] = ["windowed", "borderless", "fullscreen"];
const WINDOW_PLACEMENTS: WindowPlacement[] = ["remembered", "center", "topHalf", "bottomHalf"];
const SCALINGS: Scaling[] = ["fit", "fill", "stretch", "integer", "native"];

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

const minLoaderSeconds = computed({
  get: () => (streamStore.settings ? streamStore.settings.window.minLoaderMs / 1000 : null),
  set: (value: number | null) => {
    if (value !== null && streamStore.settings) {
      streamStore.settings.window.minLoaderMs = Math.round(value * 1000);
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

onMounted(() => {
  void streamStore.loadNetworkInterfaces();
});
</script>

<template>
  <h-flex vertical :size="16">
    <transition name="fade">
      <h-text v-if="sessionStore.connected" tag="p" type="info">
        {{ t("settings.appliesNextTime") }}
      </h-text>
    </transition>
    <h-card size="small" :title="t('settings.formatTitle')">
      <div v-if="streamStore.settings">
        <setting-row :help="t('settings.resolutionHelp')" :label="t('settings.resolution')">
          <h-select
            v-model:value="resolutionKey"
            class="settings-field"
            :options="resolutionOptions" />
        </setting-row>
        <setting-row :label="t('settings.fps')">
          <h-select
            v-model:value="streamStore.settings.format.fps"
            class="settings-field"
            :options="fpsOptions" />
        </setting-row>
        <setting-row :label="t('settings.chroma')">
          <h-radio-group v-model:value="streamStore.settings.format.chroma">
            <h-radio-button value="yuv444">{{ t("settings.chroma444") }}</h-radio-button>
            <h-radio-button value="yuv420">{{ t("settings.chroma420") }}</h-radio-button>
          </h-radio-group>
        </setting-row>
        <setting-row :label="t('settings.bitDepth')">
          <h-radio-group v-model:value="streamStore.settings.format.bitDepth">
            <h-radio-button value="10">{{ t("settings.bits", { bits: 10 }) }}</h-radio-button>
            <h-radio-button value="8">{{ t("settings.bits", { bits: 8 }) }}</h-radio-button>
          </h-radio-group>
        </setting-row>
        <setting-row :help="t('settings.hdrHelp')" :label="t('settings.hdr')">
          <h-switch v-model:value="streamStore.settings.format.hdr" :disabled="!canUseHdr" />
        </setting-row>
        <setting-row :help="t('settings.hdrPeakHelp')" :label="t('settings.hdrPeak')">
          <h-input-number
            v-model:value="hdrPeakNits"
            class="settings-field"
            :disabled="!streamStore.settings.format.hdr"
            :max="HDR_PEAK_MAX_NITS"
            :min="HDR_PEAK_MIN_NITS"
            :step="100">
            <template #suffix>nits</template>
          </h-input-number>
        </setting-row>
        <setting-row :label="t('settings.bitrate')">
          <h-input-number
            v-model:value="bitrateMbps"
            class="settings-field"
            :max="BITRATE_MAX_MBPS"
            :min="BITRATE_MIN_MBPS"
            :step="50">
            <template #suffix>Mbit/s</template>
          </h-input-number>
        </setting-row>
      </div>
      <p class="help-text settings-note">{{ decoderSummary }}</p>
      <transition name="fade">
        <h-text v-if="streamStore.exceedsDecoder" class="settings-note" tag="p" type="warning">
          {{ t("settings.exceedsDecoder") }}
        </h-text>
      </transition>
      <template #action>
        <h-flex justify="end">
          <h-button @click="streamStore.resetFormat()">{{ t("settings.reset") }}</h-button>
        </h-flex>
      </template>
    </h-card>
    <h-card v-if="streamStore.settings" size="small" :title="t('settings.windowTitle')">
      <setting-row :help="t('settings.windowHelp')" :label="t('settings.windowModeLabel')">
        <h-radio-group v-model:value="streamStore.settings.window.mode">
          <h-radio-button v-for="mode in WINDOW_MODES" :key="mode" :value="mode">
            {{ t(`settings.windowMode.${mode}`) }}
          </h-radio-button>
        </h-radio-group>
      </setting-row>
      <setting-row :label="t('settings.placementLabel')">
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
      </setting-row>
      <setting-row
        :help="t(`settings.scalingHelp.${streamStore.settings.window.scaling}`)"
        :label="t('settings.scalingLabel')">
        <h-radio-group v-model:value="streamStore.settings.window.scaling">
          <h-radio-button v-for="scaling in SCALINGS" :key="scaling" :value="scaling">
            {{ t(`settings.scaling.${scaling}`) }}
          </h-radio-button>
        </h-radio-group>
      </setting-row>
      <setting-row :label="t('settings.showStats')">
        <h-switch v-model:value="streamStore.settings.window.showStats" />
      </setting-row>
      <setting-row
        :help="t('settings.showDetailedStatsHelp')"
        :label="t('settings.showDetailedStats')">
        <h-switch
          v-model:value="streamStore.settings.window.showDetailedStats"
          :disabled="!streamStore.settings.window.showStats" />
      </setting-row>
      <setting-row :help="t('settings.hasOutlineHelp')" :label="t('settings.hasOutline')">
        <h-switch v-model:value="streamStore.settings.window.hasOutline" />
      </setting-row>
      <setting-row :help="t('settings.minLoaderHelp')" :label="t('settings.minLoader')">
        <h-input-number
          v-model:value="minLoaderSeconds"
          class="settings-field"
          :max="MIN_LOADER_MAX_SECONDS"
          :min="0"
          :precision="1"
          :step="0.5">
          <template #suffix>s</template>
        </h-input-number>
      </setting-row>
      <setting-row :label="t('settings.audio')">
        <h-switch v-model:value="streamStore.settings.audio" />
      </setting-row>
    </h-card>
    <stream-actions-settings />
    <h-card v-if="streamStore.settings" size="small" :title="t('network.title')">
      <setting-row :help="t('network.clientHelp')" :label="t('network.interface')">
        <network-interface-select
          v-model="streamStore.settings.networkInterface"
          :interfaces="streamStore.networkInterfaces"
          @opened="streamStore.loadNetworkInterfaces()" />
      </setting-row>
    </h-card>
    <h-card v-if="streamStore.settings" size="small" :title="t('settings.resetAllTitle')">
      <setting-row :help="t('settings.resetAllHelp')" :label="t('settings.resetAllLabel')">
        <h-button @click="streamStore.resetAll()">{{ t("settings.resetAll") }}</h-button>
      </setting-row>
    </h-card>
    <language-card />
    <update-card />
  </h-flex>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.settings-field {
  width: variables.$setting-field-width;
}

.settings-note {
  margin: 16px 0 0;
}
</style>
