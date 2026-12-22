<script setup lang="ts">
import { useI18n } from "vue-i18n";
import LatencySpark from "@/components/session/LatencySpark.vue";
import { useTween } from "@/composables/useTween";
import { formatFigure } from "@/utils/figure";

const { latency, history, caption } = defineProps<{
  /** In milliseconds; `null` while unknown */
  latency: number | null;
  history: number[];
  caption: string;
}>();

const total = useTween(() => latency ?? 0);
const { locale } = useI18n();
</script>

<template>
  <div class="latency-total">
    <div>
      <p class="latency-total-figure">
        {{ latency === null ? "—" : formatFigure(total, locale, 1) }}
        <small>ms</small>
      </p>
      <p class="latency-total-caption">{{ caption }}</p>
    </div>
    <latency-spark :values="history" />
  </div>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.latency-total {
  display: flex;
  gap: 24px;
  align-items: flex-end;
  justify-content: space-between;
  margin-bottom: 16px;
}

.latency-total-figure {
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

.latency-total-caption {
  margin: 4px 0 0;
  font-size: variables.$font-size-help;
  color: var(--mr-text-2);
}
</style>
