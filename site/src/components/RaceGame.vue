<script setup lang="ts">
import { onMounted, onUnmounted, useTemplateRef, watch } from "vue";
import { useReducedMotion } from "@/composables/useReducedMotion";
import { paintRace } from "@/utils/race/painter";

const { isHidden = false } = defineProps<{
  /** Covered or transparent: an observer cannot tell */
  isHidden?: boolean;
}>();

const MAX_PIXEL_RATIO = 1.5;
/** A bend, a rival ahead: the picture shown when nothing should move */
const STILL_SECONDS = 7.4;

const isReduced = useReducedMotion();
const canvasRef = useTemplateRef("canvasRef");
let context: CanvasRenderingContext2D | null = null;
let sizes: ResizeObserver | null = null;
let views: IntersectionObserver | null = null;
let isInView = false;
let request = 0;

function draw(now: number) {
  const canvas = canvasRef.value!;
  if (context && canvas.width > 0 && canvas.height > 0) {
    paintRace(context, canvas.width, canvas.height, isReduced.value ? STILL_SECONDS : now / 1000);
  }
}

function loop(now: number) {
  request = 0;
  if (isInView && !isHidden) {
    draw(now);
    if (!isReduced.value) {
      request = requestAnimationFrame(loop);
    }
  }
}

function play() {
  request ||= requestAnimationFrame(loop);
}

function resize() {
  const canvas = canvasRef.value!;
  const ratio = Math.min(devicePixelRatio, MAX_PIXEL_RATIO);
  canvas.width = Math.round(canvas.clientWidth * ratio);
  canvas.height = Math.round(canvas.clientHeight * ratio);
  // Resizing erases the canvas
  draw(performance.now());
}

watch([() => isHidden, isReduced], play);

onMounted(() => {
  context = canvasRef.value!.getContext("2d");
  sizes = new ResizeObserver(resize);
  sizes.observe(canvasRef.value!);
  views = new IntersectionObserver(entries => {
    isInView = entries[entries.length - 1].isIntersecting;
    play();
  });
  views.observe(canvasRef.value!);
});

onUnmounted(() => {
  cancelAnimationFrame(request);
  sizes?.disconnect();
  views?.disconnect();
});
</script>

<template>
  <canvas ref="canvasRef" class="race-game" aria-hidden="true"></canvas>
</template>

<style lang="scss" scoped>
.race-game {
  display: block;
  width: 100%;
  height: 100%;
  background: linear-gradient(#1d5f80, #ffdf9f 45%, #c97f45 45%, #c97f45);
}
</style>
