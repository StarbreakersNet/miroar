<script setup lang="ts">
const {
  step,
  duration,
  isHeld = false,
} = defineProps<{
  /** Changes at each step: the ring starts again */
  step: number;
  /** In milliseconds */
  duration: number;
  /** Waits, without being switched off */
  isHeld?: boolean;
  playLabel: string;
  pauseLabel: string;
}>();
const isPlaying = defineModel<boolean>({ required: true });
const emit = defineEmits<{ elapsed: [] }>();

function toggle() {
  isPlaying.value = !isPlaying.value;
}
</script>

<template>
  <button
    type="button"
    class="autoplay-toggle"
    :aria-label="isPlaying ? pauseLabel : playLabel"
    :title="isPlaying ? pauseLabel : playLabel"
    @click="toggle()">
    <svg class="autoplay-toggle__drawing" viewBox="0 0 52 52" aria-hidden="true">
      <circle class="autoplay-toggle__track" cx="26" cy="26" r="24" />
      <circle
        v-if="isPlaying"
        :key="step"
        class="autoplay-toggle__ring"
        :class="{ 'autoplay-toggle__ring--held': isHeld }"
        :style="{ animationDuration: `${duration}ms` }"
        cx="26"
        cy="26"
        r="24"
        pathLength="1"
        @animationend="emit('elapsed')" />
      <path
        class="autoplay-toggle__icon"
        :class="{ 'autoplay-toggle__icon--on': isPlaying }"
        d="M19 18h5v16h-5zM28 18h5v16h-5z" />
      <path
        class="autoplay-toggle__icon"
        :class="{ 'autoplay-toggle__icon--on': !isPlaying }"
        d="M21 17l14 9-14 9z" />
    </svg>
  </button>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.autoplay-toggle {
  width: 52px;
  height: 52px;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: none;
  color: variables.$magenta;
  cursor: pointer;
  transition: background 0.25s;

  &:hover {
    background: rgb(154 25 169 / 12%);
  }

  &:focus-visible {
    border-radius: 50%;
  }
}

.autoplay-toggle__drawing {
  display: block;
}

.autoplay-toggle__track,
.autoplay-toggle__ring {
  fill: none;
  stroke: currentcolor;
  stroke-width: 3;
}

.autoplay-toggle__track {
  opacity: 0.28;
}

.autoplay-toggle__ring {
  stroke-dasharray: 1;
  stroke-linecap: round;
  transform: rotate(-90deg);
  transform-origin: center;
  animation: autoplay-toggle-ring linear both;
}

.autoplay-toggle__ring--held {
  animation-play-state: paused;
}

.autoplay-toggle__icon {
  fill: currentcolor;
  opacity: 0;
  transform: scale(0.4);
  transform-origin: center;
  transition:
    opacity 0.2s,
    transform 0.3s;
}

.autoplay-toggle__icon--on {
  opacity: 1;
  transform: none;
}

@keyframes autoplay-toggle-ring {
  from {
    stroke-dashoffset: 1;
  }

  to {
    stroke-dashoffset: 0;
  }
}
</style>
