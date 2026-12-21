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
import ExpandBlock from "@/components/ExpandBlock.vue";
import NetworkInterfaceSelect from "@/components/NetworkInterfaceSelect.vue";
import SettingRow from "@/components/SettingRow.vue";
import BitrateField from "@/components/settings/BitrateField.vue";
import StreamPreview from "@/components/settings/StreamPreview.vue";
import {
  FPS_PRESETS,
  HDR_PEAK_MAX_NITS,
  HDR_PEAK_MIN_NITS,
  RESOLUTION_PRESETS,
} from "@/models/VideoPreset";
import { useAppStore } from "@/stores/app";
import { useStreamStore } from "@/stores/stream";
import { resolutionLabel } from "@/utils/videoFormat";

const appStore = useAppStore();
const streamStore = useStreamStore();
const { t } = useI18n();

const resolutionOptions = computed(() => [
  { label: t("settings.resolutionNative"), value: "0x0" },
  ...RESOLUTION_PRESETS.map(resolution => ({
    label: resolutionLabel(resolution),
    value: `${resolution.width}x${resolution.height}`,
  })),
]);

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

onMounted(() => {
  void streamStore.loadNetworkInterfaces();
});
</script>

<template>
  <h-flex vertical :size="16">
    <h-card v-if="streamStore.settings" size="small" :title="t('settings.formatTitle')">
      <template #header-extra>
        <h-button quaternary size="small" @click="streamStore.resetFormat()">
          {{ t("settings.reset") }}
        </h-button>
      </template>
      <stream-preview v-model="streamStore.settings.format" />
      <transition name="fade">
        <h-text v-if="streamStore.exceedsDecoder" class="settings-note" tag="p" type="warning">
          {{ t("settings.exceedsDecoder") }}
        </h-text>
      </transition>
      <setting-row :label="t('settings.chroma')">
        <h-radio-group v-model:value="streamStore.settings.format.chroma">
          <h-radio-button value="yuv444">{{ t("settings.chroma444") }}</h-radio-button>
          <h-radio-button value="yuv420">{{ t("settings.chroma420") }}</h-radio-button>
        </h-radio-group>
      </setting-row>
      <setting-row :help="t('settings.bitDepthHelp')" :label="t('settings.bitDepth')">
        <h-radio-group v-model:value="streamStore.settings.format.bitDepth">
          <h-radio-button value="10">{{ t("settings.bits", { bits: 10 }) }}</h-radio-button>
          <h-radio-button value="8">{{ t("settings.bits", { bits: 8 }) }}</h-radio-button>
        </h-radio-group>
      </setting-row>
      <setting-row :help="t('settings.hdrHelp')" :label="t('settings.hdr')">
        <h-switch v-model:value="streamStore.settings.format.hdr" :disabled="!canUseHdr" />
      </setting-row>
      <expand-block :open="canUseHdr && streamStore.settings.format.hdr">
        <div class="settings-nested">
          <setting-row :help="t('settings.hdrPeakHelp')" :label="t('settings.hdrPeak')">
            <h-input-number
              v-model:value="hdrPeakNits"
              class="settings-field"
              :max="HDR_PEAK_MAX_NITS"
              :min="HDR_PEAK_MIN_NITS"
              :step="100">
              <template #suffix>nits</template>
            </h-input-number>
          </setting-row>
        </div>
      </expand-block>
      <setting-row
        class="settings-after-fold"
        :help="t('settings.resolutionHelp')"
        :label="t('settings.resolution')">
        <h-select
          v-model:value="resolutionKey"
          class="settings-field"
          :options="resolutionOptions" />
      </setting-row>
      <setting-row :help="decoderSummary" :label="t('settings.fps')">
        <h-radio-group v-model:value="streamStore.settings.format.fps">
          <h-radio-button v-for="fps in FPS_PRESETS" :key="fps" :value="fps">
            {{ fps }}
          </h-radio-button>
        </h-radio-group>
      </setting-row>
      <setting-row :label="t('settings.bitrate')">
        <bitrate-field v-model="streamStore.settings.format.bitrateKbps" />
      </setting-row>
    </h-card>
    <h-card v-if="streamStore.settings" size="small" :title="t('settings.soundNetworkTitle')">
      <setting-row :label="t('settings.audio')">
        <h-switch v-model:value="streamStore.settings.audio" />
      </setting-row>
      <setting-row :help="t('network.clientHelp')" :label="t('network.interface')">
        <network-interface-select
          v-model="streamStore.settings.networkInterface"
          :interfaces="streamStore.networkInterfaces"
          @opened="streamStore.loadNetworkInterfaces()" />
      </setting-row>
    </h-card>
  </h-flex>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.settings-field {
  width: variables.$setting-field-width;
}

.settings-note {
  margin: 0 0 14px;
}

.settings-nested {
  padding: 12px 0;
  border-top: 1px solid var(--mr-border);
}

// A fold between two rows hides their divider
.settings-after-fold {
  border-top: 1px solid var(--mr-border);
}
</style>
