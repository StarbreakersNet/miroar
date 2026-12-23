<script setup lang="ts">
const { href, tone = "pink" } = defineProps<{
  /** A link when given, otherwise a button */
  href?: string;
  tone?: "pink" | "magenta" | "white" | "outline";
}>();
</script>

<template>
  <component
    :is="href ? 'a' : 'button'"
    class="action-button"
    :class="`action-button--${tone}`"
    :href="href"
    :type="href ? undefined : 'button'">
    <slot />
  </component>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.action-button {
  display: inline-flex;
  align-items: center;
  min-height: 52px;
  padding: 0 26px;
  border: 0;
  border-radius: 26px;
  background: variables.$pink;
  color: #22171d;
  font-weight: 500;
  text-decoration: none;
  cursor: pointer;
  transition:
    background 0.2s,
    transform 0.2s;

  &:hover {
    background: variables.$pink-light;
  }

  &:active {
    transform: scale(0.97);
  }

  &:focus-visible {
    border-radius: 26px;
  }
}

.action-button--magenta {
  background: variables.$magenta;
  color: #fff;

  &:hover {
    background: variables.$magenta-light;
  }
}

.action-button--white {
  background: #fff;
  color: #2d168f;

  &:hover {
    background: variables.$baskul-pale;
  }
}

.action-button--outline {
  background: none;
  box-shadow: inset 0 0 0 2px currentcolor;
  color: inherit;

  &:hover {
    background: rgb(255 255 255 / 12%);
  }
}
</style>
