<script setup lang="ts">
import { onMounted, onUnmounted, ref, useTemplateRef, watch } from "vue";
import RaceGame from "@/components/RaceGame.vue";
import { useLandscape } from "@/composables/useLandscape";
import { useReducedMotion } from "@/composables/useReducedMotion";
import { DelayedReflection } from "@/utils/landscape/reflection";
import { createRenderer, type LandscapeRenderer } from "@/utils/landscape/renderer";
import { landscapeAt, type Landscape } from "@/utils/landscape/timeline";
import { clamp } from "@/utils/math";

const MAX_PIXEL_RATIO = 1.5;
const MIN_DETAIL = 0.45;
const SLOW_FRAME_MS = 24;
const SLOW_FRAMES_BEFORE_LESS_DETAIL = 40;
/** The boat sails by itself when the pointer has not moved for this long */
const POINTER_IDLE_MS = 2600;
const BOAT_INERTIA_MS = 95;
const SETTLING_MS = 1500;

const { sections, stepsDone, stepsOpacity, sliderOpacity, delay } = useLandscape();
const isReduced = useReducedMotion();
const canvasRef = useTemplateRef("canvasRef");
const pictureRef = useTemplateRef("pictureRef");
const mirrorRef = useTemplateRef("mirrorRef");
const mistRef = useTemplateRef("mistRef");
const hasPicture = ref(false);

let renderer: LandscapeRenderer | null = null;
let request = 0;
let width = 0;
let height = 0;
let detail = 1;
let slowFrames = 0;
let previousFrame = 0;
let lastWake = 0;
let boat = 0.62;
let boatTarget = 0.62;
let boatMovedAt = 0;
let pointerMovedAt = -Infinity;
const reflection = new DelayedReflection();

function pixelRatio() {
  return Math.min(devicePixelRatio, MAX_PIXEL_RATIO) * detail;
}

function resize() {
  const canvas = canvasRef.value!;
  width = canvas.clientWidth;
  height = canvas.clientHeight;
  canvas.width = Math.round(width * pixelRatio());
  canvas.height = Math.round(height * pixelRatio());
  wake();
}

function lowerDetailIfSlow(elapsed: number) {
  // Longer gaps come from a pause of the loop, not from a slow drawing
  if (elapsed < 120) {
    slowFrames = elapsed > SLOW_FRAME_MS ? slowFrames + 1 : Math.max(0, slowFrames - 1);
  }
  if (slowFrames > SLOW_FRAMES_BEFORE_LESS_DETAIL && detail > MIN_DETAIL) {
    detail *= 0.75;
    slowFrames = 0;
    resize();
  }
}

function topOf(mark: "rise" | "lake" | "dawn") {
  return sections.get(mark)!.getBoundingClientRect().top + scrollY;
}

function isCovered() {
  const cover = sections.get("cover");
  return cover !== undefined && cover.getBoundingClientRect().top <= 0;
}

function moveBoat(now: number) {
  if (now - pointerMovedAt > POINTER_IDLE_MS && !isReduced.value) {
    boatTarget = 0.5 + 0.27 * Math.sin(now / 1300);
  }
  boat += (boatTarget - boat) * (1 - Math.exp((boatMovedAt - now) / BOAT_INERTIA_MS));
  boatMovedAt = now;
  reflection.record(now, boat);
}

function place(
  element: HTMLElement,
  landscape: Landscape,
  top: number,
  tall: number,
  alpha: number
) {
  const inset = Math.max(4, landscape.frameHeight * 0.022);
  const left = landscape.sunX - landscape.frameHalfWidth + inset;
  element.style.opacity = String(alpha);
  element.style.width = `${2 * (landscape.frameHalfWidth - inset)}px`;
  element.style.height = `${tall}px`;
  element.style.setProperty("--picture-height", `${landscape.frameHeight - inset}px`);
  element.style.transform = `translate(${left}px, ${top + inset}px)`;
}

function draw(now: number) {
  const landscape = landscapeAt(
    scrollY,
    { rise: topOf("rise"), lake: topOf("lake"), dawn: topOf("dawn") },
    { width, height: innerHeight, canvasHeight: height }
  );
  stepsDone.value = Math.floor(landscape.steps);
  stepsOpacity.value = landscape.stepsOpacity;
  sliderOpacity.value = landscape.sliderOpacity;
  hasPicture.value = landscape.pictureAlpha > 0;
  mistRef.value!.style.opacity = String(landscape.mist);
  if (landscape.boatAlpha > 0) {
    moveBoat(now);
  }
  renderer?.draw({
    landscape,
    width,
    height,
    pixelRatio: pixelRatio(),
    seconds: isReduced.value ? 0 : (now / 1000) % 600,
    boatX: boat * width,
    reflectionX: landscape.boatAlpha > 0 ? reflection.positionAt(now, delay.value) * width : 0,
  });
  const { horizon, frameHeight, pictureAlpha } = landscape;
  const inset = Math.max(4, frameHeight * 0.022);
  place(pictureRef.value!, landscape, horizon - frameHeight, frameHeight - inset, pictureAlpha);
  place(mirrorRef.value!, landscape, horizon, frameHeight * 0.42, pictureAlpha * 0.55);
  return landscape;
}

function loop(now: number) {
  request = 0;
  if (!isCovered() && !document.hidden) {
    lowerDetailIfSlow(now - previousFrame);
    previousFrame = now;
    const landscape = draw(now);
    const isSettling = landscape.boatAlpha > 0 && now - lastWake < SETTLING_MS;
    if (!isReduced.value || isSettling) {
      request ||= requestAnimationFrame(loop);
    }
  }
}

function wake() {
  lastWake = performance.now();
  request ||= requestAnimationFrame(loop);
}

function steer(event: PointerEvent) {
  boatTarget = clamp(event.clientX / width, 0.06, 0.94);
  pointerMovedAt = performance.now();
  wake();
}

watch([delay, isReduced], wake);

onMounted(() => {
  renderer = createRenderer(canvasRef.value!);
  resize();
  addEventListener("resize", resize);
  addEventListener("scroll", wake, { passive: true });
  addEventListener("pointermove", steer, { passive: true });
  document.addEventListener("visibilitychange", wake);
});

onUnmounted(() => {
  cancelAnimationFrame(request);
  removeEventListener("resize", resize);
  removeEventListener("scroll", wake);
  removeEventListener("pointermove", steer);
  document.removeEventListener("visibilitychange", wake);
});
</script>

<template>
  <div class="sky-scene" aria-hidden="true">
    <canvas ref="canvasRef" class="sky-scene__canvas"></canvas>
    <div ref="pictureRef" class="sky-scene__picture">
      <race-game :is-hidden="!hasPicture" />
    </div>
    <div ref="mirrorRef" class="sky-scene__picture sky-scene__picture--mirror">
      <race-game :is-hidden="!hasPicture" />
    </div>
    <div ref="mistRef" class="sky-scene__mist"></div>
  </div>
</template>

<style lang="scss" scoped>
.sky-scene {
  position: fixed;
  inset: 0;
  z-index: -1;
  // lvh: the canvas does not resize each time a phone hides its address bar
  height: 100vh;
  height: 100lvh;
  overflow: hidden;
  pointer-events: none;
}

.sky-scene__canvas {
  display: block;
  width: 100%;
  height: 100%;
  background: linear-gradient(#0c0610, #4a1246 70%, #12070f 70%);
}

.sky-scene__picture {
  position: absolute;
  top: 0;
  left: 0;
  overflow: hidden;
  border-radius: 10px 10px 0 0;
  opacity: 0;

  :deep(canvas) {
    height: var(--picture-height);
  }
}

.sky-scene__picture--mirror {
  border-radius: 0;
  mask: repeating-linear-gradient(rgb(0 0 0 / 60%) 0 5px, transparent 5px 11px);

  :deep(canvas) {
    transform: scaleY(-1);
  }
}

.sky-scene__mist {
  position: absolute;
  inset: 64% 0 0;
  background: linear-gradient(transparent, rgb(255 241 248 / 74%) 40%);
  opacity: 0;
}
</style>
