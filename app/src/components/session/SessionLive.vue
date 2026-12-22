<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import HostUpdateLine from "@/components/HostUpdateLine.vue";
import FactList, { type Fact } from "@/components/session/FactList.vue";
import LatencyPath from "@/components/session/LatencyPath.vue";
import LatencyTotal from "@/components/session/LatencyTotal.vue";
import MeasureList from "@/components/session/MeasureList.vue";
import { useStreamFact } from "@/composables/useStreamFact";
import { useSessionStore } from "@/stores/session";
import { latencySteps } from "@/utils/latency";
import { formatEncoder, formatSummary, isExperimental, statsRows } from "@/utils/sessionStats";
import { isHostUpdateNews } from "@/utils/updateStatus";

const sessionStore = useSessionStore();
const { fact, soundFacts } = useStreamFact();
const { t } = useI18n();

const session = computed(() => sessionStore.connected);
const stats = computed(() => sessionStore.stats);
const steps = computed(() => (stats.value ? latencySteps(stats.value) : []));
const rows = computed(() => (stats.value ? statsRows(stats.value) : []));
const encoder = computed(() => session.value?.encoder ?? null);
const limits = computed(() => session.value?.limits ?? []);
const hasHostUpdateNews = computed(() =>
  sessionStore.hostUpdate ? isHostUpdateNews(sessionStore.hostUpdate) : false
);

const facts = computed<Fact[]>(() => {
  const now = stats.value;
  return now
    ? [
        fact("fps", now.fps),
        fact("bitrate", now.bitrateMbps),
        fact("lost", now.framesLost),
        ...soundFacts(now.audio),
      ]
    : [];
});
</script>

<template>
  <div v-if="session" class="session-live">
    <transition mode="out-in" name="fade">
      <h-text v-if="!stats" depth="3">{{ t("session.waiting") }}</h-text>
      <div v-else>
        <latency-total
          :caption="t('session.totalCaption')"
          :history="sessionStore.latencyHistory"
          :latency="stats.totalLatencyMs" />
        <latency-path :steps="steps" />
        <fact-list class="session-live-facts" :facts="facts" />
      </div>
    </transition>
    <div v-if="limits.length > 0" class="session-live-limits">
      <h-text depth="3">{{ t("session.limits.title") }}</h-text>
      <ul>
        <li v-for="limit in limits" :key="limit">
          <h-text type="warning">{{ t(`session.limits.${limit}`) }}</h-text>
        </li>
      </ul>
    </div>
    <measure-list class="session-live-measures" :rows="rows">
      <div>
        <dt>{{ t("session.format") }}</dt>
        <dd class="mono">{{ formatSummary(session.format) }}</dd>
      </div>
      <div v-if="encoder">
        <dt>{{ t("session.encoder") }}</dt>
        <dd>
          <h-tag v-if="isExperimental(encoder)" :bordered="false" size="small" type="warning">
            {{ t("session.experimental") }}
          </h-tag>
          <span class="mono">{{ formatEncoder(encoder) }}</span>
        </dd>
      </div>
    </measure-list>
    <expand-block :open="hasHostUpdateNews">
      <div class="session-live-update"><host-update-line /></div>
    </expand-block>
  </div>
</template>

<style lang="scss" scoped>
.session-live {
  padding: 16px;
}

.session-live-facts {
  margin-top: 18px;
}

.session-live-measures {
  margin-top: 14px;
}

.session-live-limits {
  margin-top: 14px;

  ul {
    margin: 4px 0 0;
    padding-left: 20px;
  }
}

.session-live-update {
  padding-top: 16px;
}
</style>
