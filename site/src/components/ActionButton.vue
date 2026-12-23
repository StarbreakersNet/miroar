<script setup lang="ts">
import { ref } from "vue";

const { href, tone = "pink" } = defineProps<{
  /** A link when given, otherwise a button */
  href?: string;
  tone?: "pink" | "magenta" | "white" | "outline";
}>();

/** Where the pointer came in, or went out: the sun rises and sets there */
const sunX = ref("50%");

function followPointer(event: PointerEvent) {
  sunX.value = `${event.offsetX}px`;
}
</script>

<template>
  <component
    :is="href ? 'a' : 'button'"
    class="action-button"
    :class="`action-button--${tone}`"
    :style="{ '--sun-x': sunX }"
    :href="href"
    :type="href ? undefined : 'button'"
    @pointerenter="followPointer($event)"
    @pointerleave="followPointer($event)">
    <span class="action-button__content"><slot /></span>
  </component>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

$sunrise: cubic-bezier(0.3, 0.3, 0.2, 1);

.action-button {
  --button: #{variables.$pink};
  --button-text: #22171d;
  --sun: radial-gradient(#fff, #{variables.$pink-light} 60%);
  --sun-text: var(--button-text);
  --glow: rgb(249 168 212 / 55%);

  position: relative;
  isolation: isolate;
  display: inline-flex;
  align-items: center;
  min-height: 52px;
  padding: 0 26px;
  overflow: hidden;
  border: 0;
  border-radius: 26px;
  background: var(--button);
  color: var(--button-text);
  font-weight: 500;
  text-decoration: none;
  cursor: pointer;
  transition:
    color 0.25s,
    box-shadow 0.45s,
    transform 0.35s $sunrise;

  &::before {
    content: "";
    position: absolute;
    top: 100%;
    left: var(--sun-x);
    z-index: -1;
    width: 230%;
    aspect-ratio: 1;
    border-radius: 50%;
    background: var(--sun);
    transform: translate(-50%, -50%) scale(0);
    transition: transform 0.7s $sunrise;
    pointer-events: none;
  }

  &:focus-visible {
    border-radius: 26px;
  }
}

.action-button__content {
  display: inline-flex;
  align-items: center;
  pointer-events: none;
}

// A tap on a touch screen would leave the button lit
@media (hover: hover) {
  .action-button:hover {
    box-shadow: 0 12px 28px -12px var(--glow);
    color: var(--sun-text);
    transform: translateY(-2px);

    &::before {
      transform: translate(-50%, -50%) scale(1);
    }
  }
}

.action-button:active {
  transform: scale(0.97);
  transition-duration: 0.1s;
}

.action-button--magenta {
  --button: #{variables.$magenta};
  --button-text: #fff;
  --sun: radial-gradient(#c62bc4, #{variables.$magenta-light} 60%);
  --glow: rgb(154 25 169 / 70%);
}

.action-button--white {
  --button: #fff;
  --button-text: #2d168f;
  --sun: radial-gradient(#e9e6ff, #{variables.$baskul-pale} 60%);
  --glow: rgb(20 5 90 / 80%);
}

.action-button--outline {
  --button: transparent;
  --button-text: inherit;
  --sun: #{variables.$pale};
  --sun-text: #{variables.$ink};

  box-shadow: inset 0 0 0 2px currentcolor;

  .daylight & {
    --sun: #{variables.$ink};
    --sun-text: #{variables.$pale};
    --glow: rgb(42 20 36 / 60%);
  }
}

@media (hover: hover) {
  .action-button--outline:hover {
    box-shadow:
      inset 0 0 0 2px var(--sun),
      0 12px 28px -12px var(--glow);
  }
}
</style>
