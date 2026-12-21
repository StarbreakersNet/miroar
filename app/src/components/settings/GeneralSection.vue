<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import LanguageRow from "@/components/LanguageRow.vue";
import SettingRow from "@/components/SettingRow.vue";
import UpdateCard from "@/components/UpdateCard.vue";
import { useStreamStore } from "@/stores/stream";

const streamStore = useStreamStore();
const { t } = useI18n();
</script>

<template>
  <h-flex vertical :size="16">
    <update-card />
    <h-card size="small">
      <language-row />
      <setting-row
        v-if="streamStore.settings"
        :help="t('settings.resetAllHelp')"
        :label="t('settings.resetAllLabel')">
        <h-button @click="streamStore.resetAll()">{{ t("settings.resetAll") }}</h-button>
      </setting-row>
    </h-card>
  </h-flex>
</template>
