<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { formatFigure } from "@/utils/figure";
import type { LatencyStep } from "@/utils/latency";

const { steps } = defineProps<{ steps: LatencyStep[] }>();

const { t, locale } = useI18n();
</script>

<template>
  <ol class="latency-path">
    <li
      v-for="step in steps"
      :key="step.key"
      :style="{ flexGrow: step.ms }"
      :title="t(`session.path.${step.key}Help`)">
      <span class="latency-path-bar" :class="`latency-path-bar--${step.key}`" />
      <span class="latency-path-label">{{ t(`session.path.${step.key}`) }}</span>
      <strong>{{ formatFigure(step.ms, locale, 1) }} ms</strong>
    </li>
  </ol>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.latency-path {
  display: flex;
  gap: 2px;
  margin: 0;
  padding: 0;
  font-size: variables.$font-size-help;
  line-height: 1.4;
  list-style: none;

  li {
    display: grid;
    flex: 1 1 0;
    min-width: 78px;
  }

  strong {
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  li:first-child .latency-path-bar {
    border-radius: 5px 0 0 5px;
  }

  li:last-child .latency-path-bar {
    border-radius: 0 5px 5px 0;
  }
}

.latency-path-bar {
  height: 10px;
  margin-bottom: 6px;
  background: var(--mr-path-0);
}

.latency-path-bar--network,
.latency-path-bar--received {
  background: var(--mr-path-1);
}

.latency-path-bar--decode {
  background: var(--mr-path-2);
}

.latency-path-bar--display {
  background: var(--mr-path-3);
}

.latency-path-label {
  color: var(--mr-text-2);
}
</style>
