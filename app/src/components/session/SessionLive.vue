<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import HostUpdateLine from "@/components/HostUpdateLine.vue";
import FactList, { type Fact } from "@/components/session/FactList.vue";
import LatencyPath from "@/components/session/LatencyPath.vue";
import LatencySpark from "@/components/session/LatencySpark.vue";
import MeasureList from "@/components/session/MeasureList.vue";
import { useTween } from "@/composables/useTween";
import { useSessionStore } from "@/stores/session";
import { formatFigure } from "@/utils/figure";
import { latencySteps } from "@/utils/latency";
import { formatEncoder, formatSummary, isExperimental, statsRows } from "@/utils/sessionStats";
import { isHostUpdateNews } from "@/utils/updateStatus";

const sessionStore = useSessionStore();
const { t, locale } = useI18n();

const session = computed(() => sessionStore.connected);
const stats = computed(() => sessionStore.stats);
const total = useTween(() => stats.value?.totalLatencyMs ?? 0);
const steps = computed(() => (stats.value ? latencySteps(stats.value) : []));
const rows = computed(() => (stats.value ? statsRows(stats.value) : []));
const encoder = computed(() => session.value?.encoder ?? null);
const limits = computed(() => session.value?.limits ?? []);
const hasHostUpdateNews = computed(() =>
  sessionStore.hostUpdate ? isHostUpdateNews(sessionStore.hostUpdate) : false
);

const facts = computed<Fact[]>(() => {
  const now = stats.value;
  if (!now) {
    return [];
  }
  const sound = now.audio
    ? [fact("glitches", now.audio.underruns + now.audio.overflows + now.audio.packetsLost)]
    : [];
  return [
    fact("fps", now.fps),
    fact("bitrate", now.bitrateMbps),
    fact("lost", now.framesLost),
    ...sound,
  ];
});

function fact(key: string, value: number): Fact {
  const shown = Math.round(value);
  return {
    key,
    figure: formatFigure(shown, locale.value),
    unit: t(`session.facts.${key}`, shown),
  };
}
</script>

<template>
  <div v-if="session" class="session-live">
    <transition mode="out-in" name="fade">
      <h-text v-if="!stats" depth="3">{{ t("session.waiting") }}</h-text>
      <div v-else>
        <div class="session-live-top">
          <div>
            <p class="session-live-total">
              {{ stats.totalLatencyMs === null ? "—" : formatFigure(total, locale, 1) }}
              <small>ms</small>
            </p>
            <p class="session-live-caption">{{ t("session.totalCaption") }}</p>
          </div>
          <latency-spark :values="sessionStore.latencyHistory" />
        </div>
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
@use "@/assets/variables";

.session-live {
  padding: 16px;
}

.session-live-top {
  display: flex;
  gap: 24px;
  align-items: flex-end;
  justify-content: space-between;
  margin-bottom: 16px;
}

.session-live-total {
  margin: 0;
  font-size: 40px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  line-height: 1.05;
  letter-spacing: -0.02em;

  small {
    font-size: 18px;
    font-weight: 500;
    letter-spacing: 0;
    color: var(--mr-text-2);
  }
}

.session-live-caption {
  margin: 4px 0 0;
  font-size: variables.$font-size-help;
  color: var(--mr-text-2);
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
