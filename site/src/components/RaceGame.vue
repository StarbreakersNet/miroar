<script setup lang="ts">
import { useId } from "vue";

const id = useId();
</script>

<template>
  <svg viewBox="0 0 640 360" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
    <defs>
      <linearGradient :id="`${id}-sky`" x2="0" y2="1">
        <stop offset="0" stop-color="#1f6f8b" />
        <stop offset=".6" stop-color="#8fd0c5" />
        <stop offset="1" stop-color="#ffe2a8" />
      </linearGradient>
      <linearGradient :id="`${id}-road`" x2="0" y2="1">
        <stop offset="0" stop-color="#6c5a55" />
        <stop offset="1" stop-color="#2d2a30" />
      </linearGradient>
      <linearGradient :id="`${id}-car`" x2="0" y2="1">
        <stop offset="0" stop-color="#ffd23f" />
        <stop offset="1" stop-color="#ee7b30" />
      </linearGradient>
      <clipPath :id="`${id}-lane`"><path d="M302 178h36l250 182H52z" /></clipPath>
    </defs>
    <rect width="640" height="360" :fill="`url(#${id}-sky)`" />
    <circle cx="452" cy="120" r="30" fill="#fff6d8" />
    <path
      d="M0 190l70-62 44 30 78-84 74 70 40-26 56 62 60-48 64 40 70-74 84 92v60H0z"
      fill="#3d8f95" />
    <path d="M192 74l74 70-34-8-20 18-24-30-28 20zM556 98l84 92-46-22-22 12z" fill="#2f7780" />
    <path d="M0 206c90-34 150 8 230-16s150-6 220-18 130-6 190 10v178H0z" fill="#d98b4a" />
    <path
      d="M0 238c120-28 180 0 300-30l-40 152H0zM640 226c-90-22-170 4-300-18l70 152h230z"
      fill="#b9652f" />
    <path d="M302 178h36l250 182H52z" :fill="`url(#${id}-road)`" />
    <g :clip-path="`url(#${id}-lane)`">
      <path
        class="race-game__marks"
        fill="#ffe9c2"
        d="M318.500 150h3l1 14h-5zM317 194h6l2 18h-10zM314 238h12l3 22h-18zM310 282h20l5 28h-30zM305 326h30l7 34h-44z" />
    </g>
    <path d="M302 178L52 360h22l232-182zM338 178l250 182h-22L334 178z" fill="#fff" opacity=".75" />
    <path
      d="M52 226l8-52 8 52zM40 214h40v8H40zM574 222l9-58 9 58zM560 208h46v8h-46z"
      fill="#3b5d3a" />
    <ellipse cx="320" cy="331" rx="78" ry="10" fill="#0007" />
    <path d="M256 316q-3-28 14-34l14-28q36-9 72 0l14 28q17 6 14 34z" :fill="`url(#${id}-car)`" />
    <path d="M282 280l9-20q29-6 58 0l9 20z" fill="#17323a" />
    <path d="M262 288h26v10h-24zM378 288h-26v10h24z" fill="#ff3d3d" />
    <path d="M256 312h128v10H256z" fill="#7a2f16" />
    <path d="M262 320h22v13h-22zM356 320h22v13h-22z" fill="#111" />
  </svg>
</template>

<style lang="scss" scoped>
.race-game__marks {
  animation: race-game-road 1.1s linear infinite;
}

@keyframes race-game-road {
  to {
    transform: translateY(44px);
  }
}

@media (prefers-reduced-motion: reduce) {
  .race-game__marks {
    animation: none;
  }
}
</style>
