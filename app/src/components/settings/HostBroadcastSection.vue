<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import SettingRow from "@/components/SettingRow.vue";
import BitrateField from "@/components/settings/BitrateField.vue";
import BroadcastPreview from "@/components/settings/BroadcastPreview.vue";
import { useHostingStore } from "@/stores/hosting";

const hostingStore = useHostingStore();
const { t } = useI18n();
</script>

<template>
  <transition mode="out-in" name="fade">
    <h-card v-if="hostingStore.settings" size="small" :title="t('hostSettings.broadcastTitle')">
      <broadcast-preview v-model="hostingStore.settings" />
      <setting-row :help="t('hostSettings.maxBitrateHelp')" :label="t('hostSettings.maxBitrate')">
        <bitrate-field v-model="hostingStore.settings.maxBitrateKbps" />
      </setting-row>
      <setting-row :help="t('hostSettings.audioHelp')" :label="t('hostSettings.audio')">
        <h-switch v-model:value="hostingStore.settings.audio" />
      </setting-row>
      <setting-row :help="t('hostSettings.testPatternHelp')" :label="t('hostSettings.testPattern')">
        <h-switch v-model:value="hostingStore.settings.testPattern" />
      </setting-row>
      <p class="help-text">{{ t("hostSettings.appliesNextStream") }}</p>
    </h-card>
    <div v-else class="host-settings-placeholder" />
  </transition>
</template>

<style scoped lang="scss">
.host-settings-placeholder {
  min-height: 420px;
}
</style>
