<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HTabPane from "@/components/c/hTabPane.vue";
import HTabs from "@/components/c/hTabs.vue";
import LogPanel from "@/components/LogPanel.vue";
import type { LogSide } from "@/types/Log";

const { t } = useI18n();

const side = ref<LogSide>("client");
</script>

<template>
  <h-card size="small">
    <h-tabs v-model:value="side" animated type="line">
      <h-tab-pane name="client" :tab="t('logs.client')">
        <log-panel side="client" />
      </h-tab-pane>
      <h-tab-pane name="host" :tab="t('logs.host')">
        <log-panel side="host" />
      </h-tab-pane>
    </h-tabs>
  </h-card>
</template>
