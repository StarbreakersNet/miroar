<script setup lang="ts">
import logoUrl from "@/assets/miroar-logo.svg";
import { useSite } from "@/composables/useSite";
import { REPOSITORY_URL } from "@/utils/links";
import { otherLocale, pathOf } from "@/utils/locale";

const { locale, text } = useSite();
const target = otherLocale(locale);
const targetUrl = `${import.meta.env.BASE_URL}${pathOf(target)}`;
</script>

<template>
  <header class="site-nav">
    <img class="site-nav__logo" :src="logoUrl" alt="Miroar" width="118" height="38" />
    <nav class="site-nav__links" :aria-label="text.nav.label">
      <a class="site-nav__wide" href="#uses">{{ text.nav.uses }}</a>
      <a class="site-nav__wide" href="#picture">{{ text.nav.picture }}</a>
      <a class="site-nav__wide" href="#baskul">{{ text.nav.baskul }}</a>
      <a class="site-nav__wide" :href="REPOSITORY_URL">{{ text.nav.code }}</a>
      <a href="#download">{{ text.nav.download }}</a>
      <a :href="targetUrl" :hreflang="target" :lang="target">{{ text.nav.language }}</a>
    </nav>
  </header>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.site-nav {
  position: absolute;
  inset: 0 0 auto;
  z-index: 1;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 22px variables.$gutter;
}

.site-nav__logo {
  width: auto;
  height: 38px;
}

.site-nav__links {
  display: flex;
  gap: 28px;

  a {
    padding: 10px 0;
    font-size: 17px;
    text-decoration: none;

    &:hover {
      text-decoration: underline;
      text-underline-offset: 5px;
    }
  }
}

@media (max-width: variables.$narrow) {
  .site-nav__logo {
    height: 32px;
  }

  .site-nav__links {
    gap: 18px;
  }

  .site-nav__wide {
    display: none;
  }
}
</style>
