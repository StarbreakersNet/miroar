<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import LanguageCard from "@/components/LanguageCard.vue";
import SettingRow from "@/components/SettingRow.vue";
import UpdateCard from "@/components/UpdateCard.vue";
import { useStreamStore } from "@/stores/stream";

const streamStore = useStreamStore();
const { t } = useI18n();
</script>

<template>
  <h-flex vertical :size="16">
    <language-card />
    <h-card v-if="streamStore.settings" size="small" :title="t('settings.resetAllTitle')">
      <setting-row :help="t('settings.resetAllHelp')" :label="t('settings.resetAllLabel')">
        <h-button @click="streamStore.resetAll()">{{ t("settings.resetAll") }}</h-button>
      </setting-row>
    </h-card>
    <update-card />
  </h-flex>
</template>
