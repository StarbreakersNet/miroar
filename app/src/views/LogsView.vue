<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HTabPane from "@/components/c/hTabPane.vue";
import HTabs from "@/components/c/hTabs.vue";
import LogPanel from "@/components/LogPanel.vue";
import { useAppStore } from "@/stores/app";
import type { LogSide } from "@/types/Log";

const appStore = useAppStore();
const { t } = useI18n();

const side = ref<LogSide>("client");
</script>

<template>
  <!-- The host has only its own logs; a client also reads those of the host it watches -->
  <h-card v-if="appStore.isHost" class="logs-view" size="small">
    <log-panel side="host" />
  </h-card>
  <h-card v-else class="logs-view" size="small">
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

<style scoped lang="scss">
// Every level passes the page's height down to the list, the only part that scrolls
.logs-view {
  flex: 1;
  min-height: 0;

  :deep(.n-card-content),
  :deep(.n-tabs),
  :deep(.n-tabs-pane-wrapper),
  :deep(.n-tab-pane) {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
}
</style>
