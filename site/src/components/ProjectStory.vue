<script setup lang="ts">
import { useSite } from "@/composables/useSite";

const { text } = useSite();
</script>

<template>
  <section class="project-story">
    <div class="project-story__content">
      <svg class="project-story__desk" viewBox="0 0 560 420" aria-hidden="true">
        <rect class="project-story__ink" x="90" y="10" width="380" height="238" rx="14" />
        <rect class="project-story__client" x="102" y="22" width="356" height="104" rx="5" />
        <rect class="project-story__paper" x="122" y="38" width="138" height="72" rx="6" />
        <rect class="project-story__paper" x="276" y="38" width="162" height="72" rx="6" />
        <path
          class="project-story__line project-story__line--magenta"
          d="M138 58h56M138 76h100M138 94h74M292 58h40M292 76h124M292 94h92" />
        <rect class="project-story__host" x="102" y="130" width="356" height="106" rx="5" />
        <path class="project-story__sun" d="M228 218a52 52 0 0 1 104 0z" />
        <path class="project-story__line project-story__line--bright" d="M122 220h316" />
        <path class="project-story__line" d="M280 248v36M216 286h128" />
        <rect class="project-story__paper" x="392" y="266" width="62" height="20" rx="6" />
        <path class="project-story__line" d="M20 290h520M52 290v116M508 290v116" />
        <rect class="project-story__ink" x="402" y="306" width="62" height="100" rx="8" />
        <circle class="project-story__sun" cx="433" cy="334" r="11" />
        <path class="project-story__line project-story__line--magenta" d="M418 388h30" />
        <path
          class="project-story__line project-story__line--link"
          d="M400 356C300 372 372 262 300 244" />
      </svg>
      <div>
        <h2>{{ text.story.title }}</h2>
        <p
          v-for="paragraph in text.story.paragraphs"
          :key="paragraph"
          class="project-story__paragraph">
          {{ paragraph }}
        </p>
        <p class="project-story__author">{{ text.story.author }}</p>
      </div>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.project-story {
  padding: clamp(70px, 13vh, 140px) variables.$gutter;
  background: #fbe3ef;
  color: variables.$ink;
}

.project-story__content {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  gap: 40px clamp(30px, 6vw, 90px);
  align-items: center;
  max-width: variables.$page-width;
  margin: 0 auto;
}

.project-story__desk {
  display: block;
  width: 100%;
  max-width: 600px;
}

.project-story__ink {
  fill: variables.$ink;
}

.project-story__client {
  fill: #e9b6d6;
}

.project-story__host {
  fill: #6d1f6d;
}

.project-story__paper {
  fill: #fff;
}

.project-story__sun {
  fill: variables.$pink;
}

.project-story__line {
  fill: none;
  stroke: variables.$ink;
  stroke-linecap: round;
  stroke-width: 5;
}

.project-story__line--magenta {
  stroke: variables.$magenta;
}

.project-story__line--bright {
  stroke: #d946ef;
}

.project-story__line--link {
  stroke: variables.$magenta;
  stroke-dasharray: 1 13;
}

.project-story__paragraph {
  margin-top: 18px;
  font-size: 20px;
}

.project-story__author {
  margin-top: 22px;
  color: variables.$magenta;
  font-weight: 500;
}

@media (max-width: variables.$narrow) {
  .project-story__content {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
