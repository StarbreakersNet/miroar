<script setup lang="ts">
import { computed, watchEffect } from "vue";
import {
  darkTheme,
  dateEnUS,
  dateFrFR,
  enUS,
  frFR,
  NConfigProvider,
  NGlobalStyle,
  NMessageProvider,
  useOsTheme,
} from "naive-ui";
import { useI18n } from "vue-i18n";
import AppLayout from "@/AppLayout.vue";
import { useAppStore } from "@/stores/app";
import { usePreferencesStore } from "@/stores/preferences";
import { themeOverrides } from "@/utils/naiveTheme";

usePreferencesStore();

const appStore = useAppStore();
const osTheme = useOsTheme();
const { locale } = useI18n();

const isDark = computed(() => osTheme.value !== "light");
const overrides = computed(() => themeOverrides(isDark.value));
watchEffect(() => {
  document.documentElement.dataset.theme = isDark.value ? "dark" : "light";
});
watchEffect(() => {
  document.documentElement.classList.toggle("has-backdrop", appStore.hasBackdrop);
});
const naiveLocale = computed(() => (locale.value === "fr" ? frFR : enUS));
const naiveDateLocale = computed(() => (locale.value === "fr" ? dateFrFR : dateEnUS));
</script>

<template>
  <n-config-provider
    :date-locale="naiveDateLocale"
    :locale="naiveLocale"
    :theme="isDark ? darkTheme : null"
    :theme-overrides="overrides">
    <n-global-style />
    <n-message-provider placement="top">
      <app-layout />
    </n-message-provider>
  </n-config-provider>
</template>
