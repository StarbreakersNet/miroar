<script setup lang="ts">
import ActionButton from "@/components/ActionButton.vue";
import { useSite } from "@/composables/useSite";
import { REPOSITORY_URL } from "@/utils/links";

const { text } = useSite();
</script>

<template>
  <section class="hero-section">
    <h1>{{ text.hero.title }}</h1>
    <p class="hero-section__lead">{{ text.hero.lead }}</p>
    <div class="hero-section__actions">
      <action-button href="#download">{{ text.hero.download }}</action-button>
      <action-button tone="outline" :href="REPOSITORY_URL">{{ text.hero.code }}</action-button>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/mixins";
@use "@/assets/variables";

.hero-section {
  height: 100vh;
  height: 100svh;
  min-height: 620px;
  padding: clamp(104px, 19vh, 190px) variables.$gutter 0;

  > * {
    max-width: min(44vw, 680px);
  }
}

.hero-section__lead {
  @include mixins.shade(42%);

  margin: 22px 0 28px;
  color: variables.$pale-soft;
  font-size: clamp(18px, 1.5vw, 22px);
}

.hero-section__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 14px;
}

@media (max-width: variables.$narrow) {
  .hero-section {
    padding-top: 88px;

    > * {
      max-width: none;
    }
  }

  .hero-section__lead {
    margin: 16px 0 20px;
  }
}
</style>
