<script setup lang="ts">
import ActionButton from "@/components/ActionButton.vue";
import TextLink from "@/components/TextLink.vue";
import { useSite } from "@/composables/useSite";
import { guideUrl, MACOS_DOWNLOAD_URL, WINDOWS_DOWNLOAD_URL } from "@/utils/links";

const { locale, text } = useSite();
const { host, client, trust } = text.download;
const APPS = [
  { ...host, url: WINDOWS_DOWNLOAD_URL },
  { ...client, url: MACOS_DOWNLOAD_URL },
];
const SYSTEMS = [trust.windows, trust.macos];
</script>

<template>
  <section id="download" class="download-section">
    <h2>{{ text.download.title }}</h2>
    <p class="download-section__lead">{{ text.download.lead }}</p>
    <div class="download-section__columns">
      <div v-for="app in APPS" :key="app.title">
        <h3>{{ app.title }}</h3>
        <p class="download-section__text">{{ app.text }}</p>
        <action-button tone="magenta" :href="app.url">{{ app.button }}</action-button>
      </div>
    </div>
    <div class="download-section__trust">
      <h3>{{ trust.title }}</h3>
      <div class="download-section__columns">
        <p>{{ trust.text }}</p>
        <p>{{ trust.proof }}</p>
        <div v-for="system in SYSTEMS" :key="system.title">
          <h4 class="download-section__system">{{ system.title }}</h4>
          <ol class="download-section__steps">
            <li v-for="step in system.steps" :key="step">{{ step }}</li>
          </ol>
        </div>
      </div>
      <p class="download-section__guide">
        <text-link :href="guideUrl(locale)">{{ trust.guide }}</text-link>
      </p>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.download-section {
  padding: clamp(70px, 13vh, 140px) variables.$gutter;
  background: variables.$pale;
  color: variables.$ink;

  > * {
    max-width: variables.$page-width;
    margin-inline: auto;
  }
}

.download-section__lead {
  margin-top: 16px;
  font-size: 20px;
}

.download-section__columns {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 32px clamp(28px, 5vw, 80px);
  margin-top: 48px;
}

.download-section__text {
  margin: 12px 0 20px;
}

.download-section__trust {
  margin-top: clamp(56px, 10vh, 96px);
  padding-top: 40px;
  border-top: 2px solid variables.$pink-line;

  .download-section__columns {
    margin-top: 20px;
  }
}

.download-section__system {
  margin: 0 0 6px;
  font-size: 20px;
  font-weight: 600;
}

.download-section__steps {
  padding-left: 1.2em;
  list-style: decimal;

  li {
    margin: 4px 0;
  }
}

.download-section__guide {
  margin-top: 28px;
}

@media (max-width: variables.$narrow) {
  .download-section__columns {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
