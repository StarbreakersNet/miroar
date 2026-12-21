<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HInputNumber from "@/components/c/hInputNumber.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import SettingRow from "@/components/SettingRow.vue";
import { BITRATE_MAX_MBPS, BITRATE_MIN_MBPS } from "@/models/VideoPreset";
import { useHostingStore } from "@/stores/hosting";

const hostingStore = useHostingStore();
const { t } = useI18n();

const maxBitrateMbps = computed({
  get: () => (hostingStore.settings ? hostingStore.settings.maxBitrateKbps / 1000 : null),
  set: (value: number | null) => {
    if (value !== null && hostingStore.settings) {
      hostingStore.settings.maxBitrateKbps = Math.round(value * 1000);
    }
  },
});
</script>

<template>
  <transition mode="out-in" name="fade">
    <h-card v-if="hostingStore.settings" size="small">
      <setting-row :help="t('hostSettings.maxBitrateHelp')" :label="t('hostSettings.maxBitrate')">
        <h-input-number
          v-model:value="maxBitrateMbps"
          class="host-settings-field"
          :max="BITRATE_MAX_MBPS"
          :min="BITRATE_MIN_MBPS"
          :step="50">
          <template #suffix>Mbit/s</template>
        </h-input-number>
      </setting-row>
      <setting-row :help="t('hostSettings.audioHelp')" :label="t('hostSettings.audio')">
        <h-switch v-model:value="hostingStore.settings.audio" />
      </setting-row>
      <setting-row :help="t('hostSettings.testPatternHelp')" :label="t('hostSettings.testPattern')">
        <h-switch v-model:value="hostingStore.settings.testPattern" />
      </setting-row>
    </h-card>
    <div v-else class="host-settings-placeholder" />
  </transition>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.host-settings-field {
  width: variables.$setting-field-width;
}

.host-settings-placeholder {
  min-height: 220px;
}
</style>
