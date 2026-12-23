<script setup lang="ts">
import { useTemplateRef } from "vue";
import BaskulNod from "@/components/BaskulNod.vue";
import DownloadSection from "@/components/DownloadSection.vue";
import HeroSection from "@/components/HeroSection.vue";
import HomeUses from "@/components/HomeUses.vue";
import KeyFigures from "@/components/KeyFigures.vue";
import LagLake from "@/components/LagLake.vue";
import PacketMosaic from "@/components/PacketMosaic.vue";
import PixelLoupe from "@/components/PixelLoupe.vue";
import ProjectStory from "@/components/ProjectStory.vue";
import QuestionList from "@/components/QuestionList.vue";
import RisingSteps from "@/components/RisingSteps.vue";
import SiteFooter from "@/components/SiteFooter.vue";
import SiteNav from "@/components/SiteNav.vue";
import SkyScene from "@/components/SkyScene.vue";
import StreamWindows from "@/components/StreamWindows.vue";
import { provideLandscape, useLandscapeMark } from "@/composables/useLandscape";
import { provideSite } from "@/composables/useSite";
import type { Locale } from "@/utils/locale";

const { locale } = defineProps<{ locale: Locale }>();

provideSite(locale);
const landscape = provideLandscape();
const dawnRef = useTemplateRef("dawnRef");
useLandscapeMark("dawn", dawnRef, landscape);
</script>

<template>
  <sky-scene />
  <site-nav />
  <main>
    <hero-section />
    <rising-steps />
    <lag-lake />
    <div ref="dawnRef" class="app-dawn"></div>
    <div class="app-day daylight">
      <home-uses />
      <stream-windows />
      <pixel-loupe />
      <packet-mosaic />
      <key-figures />
    </div>
    <baskul-nod />
    <project-story />
    <download-section />
    <question-list />
  </main>
  <site-footer />
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.app-dawn {
  height: 110vh;
}

.app-day {
  display: grid;
  gap: variables.$section-gap;
  padding: 14vh variables.$gutter variables.$section-gap;
  color: variables.$ink;

  > :deep(*) {
    width: 100%;
    max-width: variables.$page-width;
    margin-inline: auto;
  }
}
</style>
