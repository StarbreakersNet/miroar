<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useSessionStore } from "@/stores/session";
import { formatSummary, statsRows } from "@/utils/sessionStats";

const sessionStore = useSessionStore();
const stopping = useLoader();
const { t } = useI18n();

const summary = computed(() =>
  sessionStore.connected ? formatSummary(sessionStore.connected.format) : ""
);
const rows = computed(() => (sessionStore.stats ? statsRows(sessionStore.stats) : []));

async function stopWatching() {
  await stopping.run(() => sessionStore.disconnect());
}
</script>

<template>
  <h-card v-if="sessionStore.connected" size="small" :title="sessionStore.connected.serverName">
    <template #header-extra>
      <h-text class="mono" depth="3">{{ summary }}</h-text>
    </template>
    <transition mode="out-in" name="fade">
      <h-text v-if="rows.length === 0" depth="3">{{ t("session.waiting") }}</h-text>
      <dl v-else class="session-stats">
        <template v-for="row in rows" :key="row.key">
          <dt>{{ t(`session.stats.${row.key}`) }}</dt>
          <dd class="mono">{{ row.value ?? t("session.stats.unknown") }}</dd>
        </template>
      </dl>
    </transition>
    <template #action>
      <h-flex justify="end">
        <h-button :loading="stopping.loading" type="primary" @click="stopWatching()">
          {{ t("session.stop") }}
        </h-button>
      </h-flex>
    </template>
  </h-card>
</template>

<style lang="scss" scoped>
.session-stats {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 6px 24px;
  margin: 0;

  dd {
    margin: 0;
  }
}
</style>
