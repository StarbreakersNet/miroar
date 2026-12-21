<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import LanguageCard from "@/components/LanguageCard.vue";
import SettingRow from "@/components/SettingRow.vue";
import UpdateCard from "@/components/UpdateCard.vue";
import { useHostingStore } from "@/stores/hosting";
import type { StartMode } from "@/types/Hosting";

const START_MODES: StartMode[] = ["off", "signIn", "boot"];

const hostingStore = useHostingStore();
const { t } = useI18n();
</script>

<template>
  <h-flex vertical :size="16">
    <transition mode="out-in" name="fade">
      <h-card v-if="hostingStore.settings" size="small" :title="t('hostSettings.startTitle')">
        <setting-row :help="t('hostSettings.startModeHelp')" :label="t('hostSettings.startMode')">
          <h-radio-group v-model:value="hostingStore.settings.startMode">
            <h-radio-button v-for="mode in START_MODES" :key="mode" :value="mode">
              {{ t(`hostSettings.startModes.${mode}`) }}
            </h-radio-button>
          </h-radio-group>
        </setting-row>
        <setting-row :label="t('hostSettings.autoUpdate')">
          <h-switch v-model:value="hostingStore.settings.autoUpdate" />
        </setting-row>
      </h-card>
      <div v-else class="host-settings-placeholder" />
    </transition>
    <language-card />
    <update-card />
  </h-flex>
</template>

<style scoped lang="scss">
.host-settings-placeholder {
  min-height: 200px;
}
</style>
