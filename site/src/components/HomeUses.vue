<script setup lang="ts">
import { useSite } from "@/composables/useSite";

const { text } = useSite();
const [corner, screens, sharing] = text.uses.items;
</script>

<template>
  <section id="uses">
    <h2>{{ text.uses.title }}</h2>
    <ul class="home-uses__list">
      <li>
        <svg class="home-uses__drawing" viewBox="0 0 320 190" aria-hidden="true">
          <path class="home-uses__line" d="M0 178h320M212 178V8M212 178l-28 0" />
          <rect class="home-uses__night" x="244" y="96" width="46" height="82" rx="6" />
          <circle class="home-uses__sun" cx="267" cy="118" r="8" />
          <path class="home-uses__thin" d="M298 108q10 10 0 22M306 98q18 20 0 42" />
          <rect class="home-uses__night" x="26" y="52" width="136" height="84" rx="8" />
          <path class="home-uses__sun" d="M62 128a32 32 0 0 1 64 0z" />
          <path class="home-uses__bright" d="M34 128h120" />
          <path class="home-uses__line" d="M94 136v18M66 154h56" />
          <path class="home-uses__line" d="M8 154h172M22 154v24M166 154v24" />
        </svg>
        <h3>{{ corner.title }}</h3>
        <p class="home-uses__text">{{ corner.text }}</p>
      </li>
      <li>
        <svg class="home-uses__drawing" viewBox="0 0 320 190" aria-hidden="true">
          <rect class="home-uses__night" x="40" y="8" width="240" height="150" rx="10" />
          <rect class="home-uses__paper" x="52" y="20" width="98" height="54" rx="5" />
          <rect class="home-uses__paper" x="158" y="20" width="110" height="54" rx="5" />
          <path
            class="home-uses__thin"
            d="M64 36h52M64 48h70M64 60h40M170 36h34M170 48h84M170 60h62" />
          <rect class="home-uses__pink" x="48" y="82" width="224" height="68" rx="3" />
          <path class="home-uses__sun" d="M130 142a30 30 0 0 1 60 0z" />
          <path class="home-uses__bright" d="M60 142h200" />
          <path class="home-uses__line" d="M160 158v20M110 178h100" />
        </svg>
        <h3>{{ screens.title }}</h3>
        <p class="home-uses__text">{{ screens.text }}</p>
      </li>
      <li>
        <svg class="home-uses__drawing" viewBox="0 0 320 190" aria-hidden="true">
          <rect class="home-uses__night" x="10" y="34" width="300" height="86" rx="4" />
          <rect class="home-uses__pink" x="84" y="34" width="152" height="86" />
          <path class="home-uses__sun" d="M128 108a32 32 0 0 1 64 0z" />
          <path class="home-uses__bright" d="M96 108h128" />
          <path class="home-uses__cut" d="M84 20v114M236 20v114" />
          <path
            class="home-uses__line"
            d="M28 77h36M52 65l12 12-12 12M292 77h-36M268 65l-12 12 12 12" />
          <path
            class="home-uses__paper"
            d="M118 146h84a10 10 0 0 1 10 10v16a10 10 0 0 1-10 10h-84a10 10 0 0 1-10-10v-16a10 10 0 0 1 10-10z" />
          <path class="home-uses__thin" d="M122 158h52M122 170h74" />
        </svg>
        <h3>{{ sharing.title }}</h3>
        <p class="home-uses__text">{{ sharing.text }}</p>
      </li>
    </ul>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.home-uses__list {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 48px clamp(28px, 4vw, 64px);
  margin-top: clamp(40px, 7vh, 72px);
}

.home-uses__text {
  margin-top: 10px;
}

.home-uses__drawing {
  display: block;
  width: 100%;
  max-width: 380px;
  margin-bottom: 22px;
  fill: none;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.home-uses__line {
  stroke: variables.$ink;
  stroke-width: 4;
}

.home-uses__thin {
  stroke: variables.$magenta;
  stroke-width: 4;
}

.home-uses__cut {
  stroke: variables.$magenta;
  stroke-width: 3;
  stroke-dasharray: 2 9;
}

.home-uses__bright {
  stroke: #d946ef;
  stroke-width: 4;
}

.home-uses__night {
  fill: variables.$ink;
}

.home-uses__pink {
  fill: #6d1f6d;
}

.home-uses__sun {
  fill: variables.$pink;
}

.home-uses__paper {
  fill: #fff;
}

@media (max-width: variables.$narrow) {
  .home-uses__list {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
