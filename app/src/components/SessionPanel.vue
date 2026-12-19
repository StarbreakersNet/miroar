<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import HostUpdateLine from "@/components/HostUpdateLine.vue";
import { useLoader } from "@/composables/useLoader";
import { useSessionStore } from "@/stores/session";
import { formatEncoder, formatSummary, isExperimental, statsRows } from "@/utils/sessionStats";
import { isHostUpdateNews } from "@/utils/updateStatus";

const sessionStore = useSessionStore();
const stopping = useLoader();
const { t } = useI18n();

const summary = computed(() =>
  sessionStore.connected ? formatSummary(sessionStore.connected.format) : ""
);
const rows = computed(() => (sessionStore.stats ? statsRows(sessionStore.stats) : []));
const encoder = computed(() => sessionStore.connected?.encoder ?? null);
const limits = computed(() => sessionStore.connected?.limits ?? []);
const hasHostUpdateNews = computed(() =>
  sessionStore.hostUpdate ? isHostUpdateNews(sessionStore.hostUpdate) : false
);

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
    <h-flex v-if="encoder" align="center" class="session-encoder" :size="8">
      <h-text depth="3">{{ t("session.encoder") }}</h-text>
      <h-text class="mono">{{ formatEncoder(encoder) }}</h-text>
      <h-tag v-if="isExperimental(encoder)" :bordered="false" size="small" type="warning">
        {{ t("session.experimental") }}
      </h-tag>
    </h-flex>
    <div v-if="limits.length > 0" class="session-limits">
      <h-text depth="3">{{ t("session.limits.title") }}</h-text>
      <ul>
        <li v-for="limit in limits" :key="limit">
          <h-text type="warning">{{ t(`session.limits.${limit}`) }}</h-text>
        </li>
      </ul>
    </div>
    <transition name="fade">
      <div v-if="hasHostUpdateNews" class="session-host-update">
        <host-update-line />
      </div>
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

.session-encoder,
.session-limits {
  margin-top: 12px;
}

.session-host-update {
  padding-top: 12px;
}

.session-limits ul {
  margin: 4px 0 0;
  padding-left: 20px;
}
</style>
