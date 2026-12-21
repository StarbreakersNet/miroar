<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import LanguageRow from "@/components/LanguageRow.vue";
import HorizonSteps from "@/components/scene/HorizonSteps.vue";
import SettingRow from "@/components/SettingRow.vue";
import UpdateCard from "@/components/UpdateCard.vue";
import { useHostingStore } from "@/stores/hosting";
import type { StartMode } from "@/types/Hosting";

// In the order they happen: the host answers from the chosen moment on
const MOMENTS: StartMode[] = ["boot", "signIn", "off"];

const hostingStore = useHostingStore();
const { t } = useI18n();

const steps = computed(() => {
  const start = MOMENTS.findIndex(key => key === hostingStore.settings?.startMode);
  return MOMENTS.map((key, index) => ({
    key,
    label: t(`hostSettings.startModes.${key}.label`),
    note: t(`hostSettings.startModes.${key}.note`),
    isLit: index >= start,
  }));
});
</script>

<template>
  <h-flex vertical :size="16">
    <transition mode="out-in" name="fade">
      <h-card v-if="hostingStore.settings" size="small" :title="t('hostSettings.startMode')">
        <horizon-steps
          v-model="hostingStore.settings.startMode"
          :label="t('hostSettings.startMode')"
          :steps="steps" />
        <transition mode="out-in" name="fade">
          <p :key="hostingStore.settings.startMode" class="host-general-help">
            {{ t(`hostSettings.startModes.${hostingStore.settings.startMode}.help`) }}
          </p>
        </transition>
      </h-card>
      <div v-else class="host-general-placeholder" />
    </transition>
    <update-card>
      <setting-row
        v-if="hostingStore.settings"
        :help="t('hostSettings.autoUpdateHelp')"
        :label="t('hostSettings.autoUpdate')">
        <h-switch v-model:value="hostingStore.settings.autoUpdate" />
      </setting-row>
    </update-card>
    <h-card size="small">
      <language-row />
    </h-card>
  </h-flex>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.host-general-help {
  // Room for the longest text: the page does not move from one moment to the next
  min-height: 3em;
  margin: 0;
  font-size: variables.$font-size-help;
  line-height: 1.5;
  color: var(--mr-text-2);
}

.host-general-placeholder {
  min-height: 200px;
}
</style>
