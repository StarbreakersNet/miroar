<script setup lang="ts">
import logoUrl from "@/assets/miroar-logo.svg";
import { useSite } from "@/composables/useSite";
import { guideUrl, RELEASES_URL, REPOSITORY_URL } from "@/utils/links";
import { otherLocale, pathOf } from "@/utils/locale";

const { locale, text } = useSite();
const target = otherLocale(locale);
const targetUrl = `${import.meta.env.BASE_URL}${pathOf(target)}`;
</script>

<template>
  <footer class="site-footer">
    <div class="site-footer__content">
      <img class="site-footer__logo" :src="logoUrl" alt="Miroar" width="105" height="34" />
      <a :href="guideUrl(locale)">{{ text.footer.guide }}</a>
      <a :href="RELEASES_URL">{{ text.footer.releases }}</a>
      <a :href="REPOSITORY_URL">{{ text.footer.code }}</a>
      <a :href="targetUrl" :hreflang="target" :lang="target">{{ text.footer.language }}</a>
    </div>
  </footer>
</template>

<style lang="scss" scoped>
@use "@/assets/mixins";
@use "@/assets/variables";

.site-footer {
  padding: 44px variables.$gutter;
  background: variables.$night;
  color: #f3dbe8;
}

.site-footer__content {
  display: flex;
  flex-wrap: wrap;
  gap: 14px 30px;
  align-items: center;
  max-width: variables.$page-width;
  margin: 0 auto;

  a {
    @include mixins.menu-link;

    padding: 8px 0;
  }
}

.site-footer__logo {
  width: auto;
  height: 34px;
  margin-right: auto;
}
</style>
