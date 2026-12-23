<script setup lang="ts">
import { useTemplateRef } from "vue";
import { useLandscape, useLandscapeMark } from "@/composables/useLandscape";
import { useSite } from "@/composables/useSite";

const MAX_DELAY = 400;

const { text } = useSite();
const { delay, sliderOpacity } = useLandscape();
const sectionRef = useTemplateRef("sectionRef");
useLandscapeMark("lake", sectionRef);
</script>

<template>
  <section ref="sectionRef" class="lag-lake">
    <div class="lag-lake__pin">
      <div class="lag-lake__words">
        <h2>{{ text.lake.title }}</h2>
        <p class="lag-lake__text">{{ text.lake.text }}</p>
      </div>
      <div class="lag-lake__slider" :style="{ opacity: sliderOpacity }">
        <label for="lag-lake-delay">{{ text.lake.delay }}</label>
        <output class="lag-lake__value" for="lag-lake-delay">
          {{ delay }} {{ text.lake.unit }}
        </output>
        <input
          id="lag-lake-delay"
          v-model.number="delay"
          class="lag-lake__input"
          type="range"
          min="0"
          :max="MAX_DELAY"
          step="10" />
      </div>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/mixins";
@use "@/assets/variables";

.lag-lake {
  height: 210vh;
  padding: 0 variables.$gutter;
}

.lag-lake__pin {
  position: sticky;
  top: 0;
  height: 100vh;
  height: 100svh;
  padding-top: clamp(64px, 11vh, 120px);

  > * {
    max-width: 620px;
  }
}

.lag-lake__words {
  @include mixins.shade;
}

.lag-lake__text {
  margin-top: 16px;
}

.lag-lake__slider {
  @include mixins.shade;

  position: absolute;
  inset: auto 0 5vh;
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  gap: 4px 24px;
  align-items: end;
  font-size: 20px;
  font-weight: 500;
}

.lag-lake__value {
  font-size: 44px;
  font-variant-numeric: tabular-nums;
  line-height: 1;
}

.lag-lake__input {
  grid-column: 1 / -1;
  width: 100%;
  height: 44px;
  margin: 0;
  accent-color: variables.$pink;
}

@media (min-width: 600px) {
  .lag-lake__pin > * {
    max-width: min(620px, 56vw);
  }
}
</style>
