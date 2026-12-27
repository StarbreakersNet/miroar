<script setup lang="ts">
const { href } = defineProps<{ href: string }>();
</script>

<template>
  <a class="text-link" :href="href">
    <span class="text-link__text"><slot /></span>
    <svg class="text-link__arrow" viewBox="0 0 14 14" aria-hidden="true">
      <path d="M3 11L11 3M4.500 3H11v6.500" />
    </svg>
  </a>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.text-link {
  color: variables.$magenta;
  font-weight: 500;
  text-decoration: none;
}

// The line under the text rises on hover, and fills like the sky at dawn
.text-link__text {
  padding: 2px 3px;
  margin: 0 -3px;
  border-radius: 4px 4px 0 0;
  background:
    linear-gradient(#d946ef, #d946ef) 0 100% / 100% 2px no-repeat,
    linear-gradient(0deg, #f9b9dc, #fbd5ea) 0 100% / 100% 0 no-repeat;
  box-decoration-break: clone;
  transition:
    background-size 0.35s cubic-bezier(0.2, 0.7, 0.2, 1),
    color 0.25s;
}

.text-link__arrow {
  width: 0.72em;
  height: 0.72em;
  margin-left: 0.4em;
  overflow: visible;
  fill: none;
  stroke: currentcolor;
  stroke-width: 1.8;
  stroke-linecap: round;
  stroke-linejoin: round;
  transition: transform 0.35s cubic-bezier(0.2, 0.7, 0.2, 1);
}

.text-link:hover {
  color: #6d0f79;

  .text-link__text {
    background-size:
      100% 2px,
      100% 100%;
  }

  .text-link__arrow {
    transform: translate(3px, -3px);
  }
}
</style>
