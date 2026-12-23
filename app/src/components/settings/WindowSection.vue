<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HInputNumber from "@/components/c/hInputNumber.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import SettingRow from "@/components/SettingRow.vue";
import DesktopTuningFields from "@/components/settings/DesktopTuningFields.vue";
import WindowPreview from "@/components/settings/WindowPreview.vue";
import { READY_PAUSE_MAX_SECONDS } from "@/models/VideoPreset";
import { useStreamStore } from "@/stores/stream";
import type { Scaling, WindowMode, WindowPlacement } from "@/types/Video";

const WINDOW_MODES: WindowMode[] = ["windowed", "borderless", "fullscreen"];
const WINDOW_PLACEMENTS: WindowPlacement[] = ["remembered", "center", "topHalf", "bottomHalf"];
const SCALINGS: Scaling[] = ["fit", "fill", "stretch", "integer", "native"];

const streamStore = useStreamStore();
const { t } = useI18n();

const readyPauseSeconds = computed({
  get: () => (streamStore.settings ? streamStore.settings.window.readyPauseMs / 1000 : null),
  set: (value: number | null) => {
    if (value !== null && streamStore.settings) {
      streamStore.settings.window.readyPauseMs = Math.round(value * 1000);
    }
  },
});
</script>

<template>
  <h-flex vertical :size="16">
    <h-card v-if="streamStore.settings" size="small" :title="t('settings.windowTitle')">
      <window-preview v-model="streamStore.settings.window" />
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
      <setting-row :help="t('settings.hasAutoCropHelp')" :label="t('settings.hasAutoCrop')">
        <h-switch v-model:value="streamStore.settings.window.hasAutoCrop" />
      </setting-row>
      <setting-row
        :help="t('settings.hidesDesktopHelp')"
        :label="t('settings.hidesDesktop')"
        :tag="t('common.experimental')">
        <h-switch
          v-model:value="streamStore.settings.window.hidesDesktop"
          :disabled="streamStore.settings.window.mode === 'fullscreen'" />
      </setting-row>
      <desktop-tuning-fields
        v-model="streamStore.settings.window.desktopTuning"
        @reset-asked="streamStore.resetDesktopTuning()" />
      <setting-row :help="t('settings.hasOutlineHelp')" :label="t('settings.hasOutline')">
        <h-switch v-model:value="streamStore.settings.window.hasOutline" />
      </setting-row>
      <setting-row :help="t('settings.readyPauseHelp')" :label="t('settings.readyPause')">
        <h-input-number
          v-model:value="readyPauseSeconds"
          class="settings-field"
          :max="READY_PAUSE_MAX_SECONDS"
          :min="0"
          :precision="1"
          :step="0.5">
          <template #suffix>s</template>
        </h-input-number>
      </setting-row>
    </h-card>
    <h-card v-if="streamStore.settings" size="small" :title="t('settings.statsTitle')">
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
    </h-card>
  </h-flex>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.settings-field {
  width: variables.$setting-field-width;
}
</style>
