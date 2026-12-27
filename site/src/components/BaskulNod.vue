<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, useTemplateRef, watch } from "vue";
import baskulLogoUrl from "@/assets/baskul-logo.svg";
import ActionButton from "@/components/ActionButton.vue";
import { useLandscapeMark } from "@/composables/useLandscape";
import { useReducedMotion } from "@/composables/useReducedMotion";
import { useSite } from "@/composables/useSite";
import { BASKUL_URL } from "@/utils/links";
import { clamp } from "@/utils/math";

const { text } = useSite();
const isReduced = useReducedMotion();
const sectionRef = useTemplateRef("sectionRef");
const deskRef = useTemplateRef("deskRef");
useLandscapeMark("cover", sectionRef);

/** The pointer, in fractions of the drawing */
const x = ref(0.3);
const y = ref(0.5);
const isOnHost = computed(() => x.value >= 0.5);
let isHeld = false;
let isVisible = false;
let request = 0;
let observer: IntersectionObserver | null = null;

function wander(now: number) {
  request = 0;
  if (isVisible && !isReduced.value) {
    if (!isHeld) {
      x.value = 0.5 + 0.3 * Math.sin(now / 1100);
      y.value = 0.5 + 0.08 * Math.sin(now / 550);
    }
    request = requestAnimationFrame(wander);
  }
}

function startWandering() {
  request ||= requestAnimationFrame(wander);
}

function followPointer(event: PointerEvent) {
  const box = deskRef.value!.getBoundingClientRect();
  isHeld = true;
  x.value = clamp((event.clientX - box.left) / box.width);
  y.value = clamp((event.clientY - box.top) / box.height);
}

function release() {
  isHeld = false;
}

watch(isReduced, startWandering);

onMounted(() => {
  observer = new IntersectionObserver(([entry]) => {
    isVisible = entry.isIntersecting;
    startWandering();
  });
  observer.observe(deskRef.value!);
});

onUnmounted(() => {
  observer?.disconnect();
  cancelAnimationFrame(request);
});
</script>

<template>
  <section id="baskul" ref="sectionRef" class="baskul-nod">
    <div class="baskul-nod__content">
      <div>
        <img class="baskul-nod__logo" :src="baskulLogoUrl" alt="Baskul" width="132" height="44" />
        <h2>{{ text.baskul.title }}</h2>
        <p class="baskul-nod__text">{{ text.baskul.text }}</p>
        <p class="baskul-nod__text">{{ text.baskul.together }}</p>
        <action-button tone="white" :href="BASKUL_URL">{{ text.baskul.link }}</action-button>
      </div>
      <div
        ref="deskRef"
        class="baskul-nod__desk"
        role="img"
        :aria-label="text.baskul.alt"
        @pointermove="followPointer($event)"
        @pointerleave="release()">
        <div class="baskul-nod__screen" :class="{ 'baskul-nod__screen--on': !isOnHost }">
          <span class="baskul-nod__name">{{ text.baskul.client }}</span>
        </div>
        <div class="baskul-nod__screen" :class="{ 'baskul-nod__screen--on': isOnHost }">
          <span class="baskul-nod__name">{{ text.baskul.host }}</span>
        </div>
        <div class="baskul-nod__path" :style="{ transform: `translate(${x * 100}%, ${y * 100}%)` }">
          <svg class="baskul-nod__pointer" viewBox="0 0 20 26">
            <path
              d="M2 2v19l5-4.600 3.400 7.600 3.600-1.600-3.400-7.400H17z"
              fill="#fff"
              stroke="#2d168f"
              stroke-width="1.600"
              stroke-linejoin="round" />
          </svg>
        </div>
      </div>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.baskul-nod {
  padding: clamp(70px, 13vh, 140px) variables.$gutter;
  overflow: hidden;
  background: variables.$baskul;
  color: #fff;
}

.baskul-nod__content {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: clamp(30px, 6vw, 90px);
  align-items: center;
  max-width: variables.$page-width;
  margin: 0 auto;
}

.baskul-nod__logo {
  width: auto;
  height: 44px;
  margin-bottom: 26px;
  filter: invert(1);
}

.baskul-nod__text {
  max-width: 32em;
  margin: 18px 0;
  font-size: 20px;
}

.baskul-nod__desk {
  position: relative;
  display: flex;
  justify-content: space-between;
  align-items: center;
  aspect-ratio: 16 / 9;
  cursor: none;
  touch-action: pan-y;
}

.baskul-nod__screen {
  position: relative;
  width: 45%;
  aspect-ratio: 16 / 10;
  border: 4px solid variables.$baskul-pale;
  border-radius: 12px;
  transition: background 0.2s;
}

.baskul-nod__screen--on {
  background: variables.$baskul-pale;
}

.baskul-nod__name {
  position: absolute;
  top: calc(100% + 14px);
  left: 0;
  font-size: 19px;
}

.baskul-nod__path {
  position: absolute;
  inset: 0;
  pointer-events: none;
}

.baskul-nod__pointer {
  display: block;
  width: 44px;
  margin: -3px;
}

@media (max-width: variables.$narrow) {
  .baskul-nod__content {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
