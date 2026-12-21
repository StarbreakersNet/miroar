<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { formatFigure } from "@/utils/figure";

const { values } = defineProps<{
  /** One value per second, the latest last */
  values: number[];
}>();

const SLOTS = 60;
const WIDTH = 220;
const HEIGHT = 44;
const PAD = 5;
const STEP = (WIDTH - 2 * PAD) / (SLOTS - 1);

const { t, locale } = useI18n();

const hovered = ref<number>();

const points = computed(() => {
  const top = Math.max(...values, 1) * 1.15;
  return values.map((value, index) => ({
    value,
    x: WIDTH - PAD - (values.length - 1 - index) * STEP,
    y: HEIGHT - PAD - (value / top) * (HEIGHT - 2 * PAD),
  }));
});
const line = computed(() =>
  points.value.map(point => `${point.x.toFixed(1)},${point.y.toFixed(1)}`).join(" ")
);
const shown = computed(() => points.value[hovered.value ?? points.value.length - 1]);
const caption = computed(() =>
  hovered.value === undefined || !shown.value
    ? t("session.lastMinute")
    : t("session.secondsAgo", {
        ms: formatFigure(shown.value.value, locale.value, 1),
        n: values.length - 1 - hovered.value,
      })
);

function track(event: PointerEvent) {
  const box = (event.currentTarget as SVGElement).getBoundingClientRect();
  const x = ((event.clientX - box.left) / box.width) * WIDTH;
  const ago = Math.round((WIDTH - PAD - x) / STEP);
  hovered.value = Math.min(values.length - 1, Math.max(0, values.length - 1 - ago));
}
</script>

<template>
  <figure class="latency-spark">
    <svg
      :aria-label="`${t('session.stats.totalLatency')}, ${t('session.lastMinute')}`"
      role="img"
      :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
      @pointerleave="hovered = undefined"
      @pointermove="track($event)">
      <line
        class="latency-spark-base"
        :x1="PAD"
        :x2="WIDTH - PAD"
        :y1="HEIGHT - 1"
        :y2="HEIGHT - 1" />
      <polyline class="latency-spark-line" :points="line" />
      <circle v-if="shown" class="latency-spark-dot" :cx="shown.x" :cy="shown.y" r="4" />
    </svg>
    <figcaption>{{ caption }}</figcaption>
  </figure>
</template>

<style lang="scss" scoped>
.latency-spark {
  flex: none;
  width: 220px;
  margin: 0;

  svg {
    display: block;
    width: 100%;
  }

  figcaption {
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    color: var(--mr-text-2);
    text-align: right;
  }
}

.latency-spark-base {
  stroke: var(--mr-border);
}

.latency-spark-line {
  fill: none;
  stroke: var(--mr-path-1);
  stroke-width: 2;
  stroke-linejoin: round;
  stroke-linecap: round;
}

.latency-spark-dot {
  fill: var(--mr-primary);
  stroke: var(--mr-surface);
  stroke-width: 2;
}
</style>
