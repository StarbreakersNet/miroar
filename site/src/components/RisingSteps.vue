<script setup lang="ts">
import { computed, useTemplateRef } from "vue";
import { useLandscape, useLandscapeMark } from "@/composables/useLandscape";
import { useSite } from "@/composables/useSite";

const { text } = useSite();
const { stepsDone, stepsOpacity } = useLandscape();
const sectionRef = useTemplateRef("sectionRef");
useLandscapeMark("rise", sectionRef);

const steps = text.rise.steps;
const isReady = computed(() => stepsDone.value === steps.length);
const current = computed(() => Math.min(stepsDone.value, steps.length - 1));
</script>

<template>
  <section ref="sectionRef" class="rising-steps">
    <div class="rising-steps__pin" :style="{ opacity: stepsOpacity }">
      <transition name="fade" mode="out-in">
        <h2 :key="String(isReady)" class="rising-steps__title">
          {{ isReady ? text.rise.ready : text.rise.title }}
        </h2>
      </transition>
      <ol class="rising-steps__list">
        <li
          v-for="(step, index) in steps"
          :key="step.title"
          class="rising-steps__step"
          :class="{
            'rising-steps__step--on': index <= current,
            'rising-steps__step--current': index === current,
          }">
          <h3 class="rising-steps__name">{{ step.title }}</h3>
          <p class="rising-steps__text">{{ step.text }}</p>
        </li>
      </ol>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/mixins";
@use "@/assets/variables";

.rising-steps {
  height: 420vh;
  margin-top: 20vh;
  padding: 0 variables.$gutter;
}

.rising-steps__pin {
  position: sticky;
  top: 0;
  height: 100vh;
  height: 100svh;
}

.rising-steps__title {
  @include mixins.shade;

  position: absolute;
  top: clamp(80px, 13vh, 130px);
  left: 0;
  max-width: 6.8em;
  font-size: clamp(32px, 3.7vw, 58px);
}

.rising-steps__list {
  position: absolute;
  inset: auto 0 7vh;
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr)) minmax(0, 1.25fr) repeat(2, minmax(0, 1fr));
  gap: 24px;
}

.rising-steps__step {
  @include mixins.shade(66%, 56px);

  opacity: 0.74;
  transition: opacity 0.4s;

  // The sun's reflection stays free in the middle column
  &:nth-child(3) {
    grid-column: 4;
  }
}

.rising-steps__name {
  margin-bottom: 4px;
  padding-top: 14px;
  border-top: 2px solid rgb(255 255 255 / 33%);
  font-size: 22px;
  letter-spacing: 0;
  line-height: 1.4;
  transition: border-color 0.4s;
}

.rising-steps__text {
  max-width: 19em;
  color: variables.$pale-soft;
  font-size: 17px;
  line-height: 1.42;
}

.rising-steps__step--on {
  opacity: 1;

  .rising-steps__name {
    border-color: variables.$pink;
  }
}

@media (max-width: variables.$narrow) {
  .rising-steps__title {
    top: 84px;
    max-width: none;
  }

  .rising-steps__list {
    bottom: 20px;
    grid-template-columns: minmax(0, 1fr);
  }

  .rising-steps__step {
    grid-area: 1 / 1;
    opacity: 0;

    &:nth-child(3) {
      grid-column: 1;
    }
  }

  .rising-steps__step--current {
    opacity: 1;
  }
}

@media (prefers-reduced-motion: reduce) {
  .rising-steps {
    height: 320vh;
  }
}
</style>
