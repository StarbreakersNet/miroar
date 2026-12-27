<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, useTemplateRef, watch } from "vue";
import ActionButton from "@/components/ActionButton.vue";
import AutoplayToggle from "@/components/AutoplayToggle.vue";
import SwapLabel from "@/components/SwapLabel.vue";
import { useReducedMotion } from "@/composables/useReducedMotion";
import { useSite } from "@/composables/useSite";
import {
  COLUMNS,
  outcomeOf,
  PACKET_COUNT,
  pickLosses,
  ROWS,
  SPARE_COUNT,
  type Outcome,
} from "@/utils/packets";

const LOSS = 10;
/** Long enough to read what happened */
const STEP_MS: Record<Outcome, number> = { whole: 2600, repaired: 3600, broken: 5600 };
const SUN_HEIGHTS = [0, 18, 36, 52];

const { text } = useSite();
const lost = ref<number[]>([]);
const freshLosses = ref<number[]>([]);
const step = ref(0);
const frame = ref(0);

const isReduced = useReducedMotion();
const pictureRef = useTemplateRef("pictureRef");
const isPlaying = ref(true);
const isHovered = ref(false);
const isFocused = ref(false);
const isInView = ref(false);
const isHeld = computed(() => isHovered.value || isFocused.value || !isInView.value);
let observer: IntersectionObserver | null = null;

const outcome = computed(() => outcomeOf(lost.value.length));
const isBroken = computed(() => outcome.value === "broken");
const status = computed(() =>
  text.packets[outcome.value].replace("{count}", String(lost.value.length))
);

function losePackets() {
  freshLosses.value = pickLosses(lost.value, LOSS);
  lost.value = [...lost.value, ...freshLosses.value];
  step.value++;
}

function showNextFrame() {
  freshLosses.value = [];
  lost.value = [];
  frame.value++;
  step.value++;
}

function goOn() {
  if (isBroken.value) {
    showNextFrame();
  } else {
    losePackets();
  }
}

function hold(event: PointerEvent) {
  isHovered.value = event.pointerType === "mouse";
}

function holdForKeyboard(event: FocusEvent) {
  isFocused.value = (event.target as HTMLElement).matches(":focus-visible");
}

watch(isReduced, () => {
  isPlaying.value = !isReduced.value;
});

onMounted(() => {
  observer = new IntersectionObserver(
    entries => {
      isInView.value = entries[entries.length - 1].isIntersecting;
    },
    { threshold: 0.5 }
  );
  observer.observe(pictureRef.value!);
});

onUnmounted(() => observer?.disconnect());
</script>

<template>
  <section class="packet-mosaic">
    <div>
      <h2>{{ text.packets.title }}</h2>
      <p class="packet-mosaic__text">{{ text.packets.text }}</p>
      <div class="packet-mosaic__actions">
        <action-button
          tone="magenta"
          @click="goOn()"
          @pointerenter="hold($event)"
          @pointerleave="isHovered = false"
          @focus="holdForKeyboard($event)"
          @blur="isFocused = false">
          <swap-label
            :labels="[text.packets.lose, text.packets.next]"
            :current="Number(isBroken)" />
        </action-button>
        <autoplay-toggle
          v-model="isPlaying"
          :step="step"
          :duration="STEP_MS[outcome]"
          :is-held="isHeld"
          :play-label="text.packets.play"
          :pause-label="text.packets.pause"
          @elapsed="goOn()" />
      </div>
      <p class="packet-mosaic__status" :aria-live="isPlaying && !isHeld ? 'off' : 'polite'">
        <transition name="fade" mode="out-in">
          <span :key="status" class="packet-mosaic__message">{{ status }}</span>
        </transition>
      </p>
    </div>
    <div
      ref="pictureRef"
      role="img"
      :aria-label="text.packets.alt"
      @pointerenter="hold($event)"
      @pointerleave="isHovered = false">
      <svg
        class="packet-mosaic__picture"
        :viewBox="`0 0 ${COLUMNS * 32} ${ROWS * 26}`"
        aria-hidden="true">
        <defs>
          <linearGradient id="packet-mosaic-sky" x2="0" y2="1">
            <stop offset="0" stop-color="#3a0f45" />
            <stop offset=".45" stop-color="#a82f96" />
            <stop offset=".8" stop-color="#f9a8d4" />
          </linearGradient>
          <linearGradient id="packet-mosaic-sun" x2="0" y2="1">
            <stop offset="0" stop-color="#ffe3f1" />
            <stop offset="1" stop-color="#d946ef" />
          </linearGradient>
        </defs>
        <rect width="640" height="364" fill="url(#packet-mosaic-sky)" />
        <circle
          cx="330"
          :cy="220 - SUN_HEIGHTS[frame % SUN_HEIGHTS.length]"
          r="84"
          fill="url(#packet-mosaic-sun)" />
        <path
          d="M0 190l70-46 60 34 66-52 74 88 60 22 72-10 78-92 54 40 46-26 60 44v172H0z"
          fill="#7d2478" />
        <path d="M0 236l90-30 84 44 90 14h130l86-34 70 18 90-32v148H0z" fill="#3d1240" />
        <path d="M0 268h640v96H0z" fill="#5a1760" />
        <path
          d="M252 280h156M268 296h124M286 312h88M304 328h52M318 344h24"
          stroke="#f9a8d4"
          stroke-width="7"
          stroke-linecap="round" />
        <rect
          v-for="packet in lost"
          :key="packet"
          class="packet-mosaic__hole"
          :class="{
            'packet-mosaic__hole--repaired': !isBroken && freshLosses.includes(packet),
            'packet-mosaic__hole--filled': !isBroken && !freshLosses.includes(packet),
          }"
          :x="(packet % COLUMNS) * 32"
          :y="Math.floor(packet / COLUMNS) * 26"
          width="32"
          height="26" />
        <g v-if="frame > 0" :key="frame">
          <rect
            v-for="packet in PACKET_COUNT"
            :key="packet"
            class="packet-mosaic__arrival"
            :style="{ animationDelay: `${packet * 3}ms` }"
            :x="((packet - 1) % COLUMNS) * 32"
            :y="Math.floor((packet - 1) / COLUMNS) * 26"
            width="32.5"
            height="26.5" />
        </g>
        <path
          class="packet-mosaic__grid"
          :d="
            Array.from({ length: COLUMNS - 1 }, (_, column) => `M${(column + 1) * 32} 0v364`).join(
              ''
            ) + Array.from({ length: ROWS - 1 }, (_, row) => `M0 ${(row + 1) * 26}h640`).join('')
          " />
      </svg>
      <div class="packet-mosaic__spares">
        <i
          v-for="spare in SPARE_COUNT"
          :key="spare"
          :class="{ 'packet-mosaic__spare--used': spare <= lost.length }"></i>
      </div>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.packet-mosaic {
  display: grid;
  grid-template-columns: minmax(0, 6fr) minmax(0, 7fr);
  gap: clamp(28px, 5vw, 80px);
  align-items: center;
}

.packet-mosaic__text {
  margin: 16px 0 22px;
}

.packet-mosaic__actions {
  display: flex;
  gap: 14px;
}

.packet-mosaic__message {
  display: block;
}

.packet-mosaic__status {
  min-height: 4.6em;
  margin-top: 16px;
  font-weight: 500;
}

.packet-mosaic__picture {
  display: block;
  width: 100%;
  border-radius: 10px;
}

.packet-mosaic__grid {
  fill: none;
  stroke: rgb(255 255 255 / 14%);
  stroke-width: 1;
}

.packet-mosaic__hole {
  fill: #fff;
  animation: packet-mosaic-lose 0.25s backwards;
}

.packet-mosaic__arrival {
  fill: #1f0a22;
  animation: packet-mosaic-arrive 0.3s both;
}

.packet-mosaic__hole--repaired {
  animation: packet-mosaic-repair 1.5s forwards;
}

.packet-mosaic__hole--filled {
  opacity: 0;
}

@keyframes packet-mosaic-lose {
  from {
    opacity: 0;
  }
}

@keyframes packet-mosaic-arrive {
  40% {
    fill: #f9a8d4;
    opacity: 0.8;
  }

  to {
    fill: #f9a8d4;
    opacity: 0;
  }
}

@keyframes packet-mosaic-repair {
  0%,
  35% {
    fill: #fff;
  }

  55%,
  70% {
    fill: #d946ef;
    opacity: 1;
  }

  100% {
    fill: #d946ef;
    opacity: 0;
  }
}

.packet-mosaic__spares {
  display: grid;
  grid-template-columns: repeat(28, minmax(0, 1fr));
  gap: 4px;
  margin-top: 14px;

  i {
    aspect-ratio: 32 / 26;
    border-radius: 2px;
    background: #d946ef;
    box-shadow: inset 0 0 0 2px #d946ef;
    transition: background 0.4s 0.6s;
  }

  .packet-mosaic__spare--used {
    background: transparent;
  }
}

@media (max-width: variables.$narrow) {
  .packet-mosaic {
    grid-template-columns: minmax(0, 1fr);
  }

  .packet-mosaic__spares {
    grid-template-columns: repeat(14, minmax(0, 1fr));
  }
}

@media (prefers-reduced-motion: reduce) {
  .packet-mosaic__hole,
  .packet-mosaic__arrival {
    animation-duration: 0s;
    animation-delay: 0s !important;
  }
}
</style>
