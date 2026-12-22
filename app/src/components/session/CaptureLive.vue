<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HText from "@/components/c/hText.vue";
import FactList, { type Fact } from "@/components/session/FactList.vue";
import LatencyPath from "@/components/session/LatencyPath.vue";
import LatencyTotal from "@/components/session/LatencyTotal.vue";
import MeasureList from "@/components/session/MeasureList.vue";
import { useCaptureModeLabel } from "@/composables/useCaptureModeLabel";
import { useStreamFact } from "@/composables/useStreamFact";
import { useSessionStore } from "@/stores/session";
import { captureLatencySteps } from "@/utils/latency";
import { captureStatsRows } from "@/utils/sessionStats";

const sessionStore = useSessionStore();
const captureModeLabel = useCaptureModeLabel();
const { fact, soundFacts } = useStreamFact();
const { t } = useI18n();

const capture = computed(() => sessionStore.capture);
const stats = computed(() => sessionStore.stats);
const steps = computed(() => (stats.value ? captureLatencySteps(stats.value) : []));
const rows = computed(() => (stats.value ? captureStatsRows(stats.value) : []));

const soundProblem = computed(() => {
  const sound = capture.value?.sound;
  return sound === "denied" || sound === "missing" || sound === "failed" ? sound : undefined;
});

const facts = computed<Fact[]>(() => {
  const now = stats.value;
  return now ? [fact("fps", now.fps), fact("lost", now.framesLost), ...soundFacts(now.audio)] : [];
});
</script>

<template>
  <div v-if="capture" class="capture-live">
    <transition mode="out-in" name="fade">
      <h-text v-if="!stats" depth="3">{{ t("session.waiting") }}</h-text>
      <div v-else>
        <latency-total
          :caption="t('captures.totalCaption')"
          :history="sessionStore.latencyHistory"
          :latency="stats.totalLatencyMs" />
        <latency-path :steps="steps" />
        <fact-list class="capture-live-facts" :facts="facts" />
      </div>
    </transition>
    <h-text v-if="soundProblem" class="capture-live-sound" tag="p" type="warning">
      {{ t(`captures.sound.${soundProblem}`) }}
    </h-text>
    <measure-list class="capture-live-measures" :rows="rows">
      <div>
        <dt>{{ t("session.format") }}</dt>
        <dd class="mono">{{ captureModeLabel(capture.mode) }}</dd>
      </div>
    </measure-list>
  </div>
</template>

<style lang="scss" scoped>
.capture-live {
  padding: 16px;
}

.capture-live-facts {
  margin-top: 18px;
}

.capture-live-sound {
  margin: 14px 0 0;
}

.capture-live-measures {
  margin-top: 14px;
}
</style>
