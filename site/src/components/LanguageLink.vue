<script setup lang="ts">
import { useSite } from "@/composables/useSite";
import { rememberLanguage } from "@/utils/language";
import { otherLocale, pathOf } from "@/utils/locale";

const { locale } = useSite();
const target = otherLocale(locale);
const url = `${import.meta.env.BASE_URL}${pathOf(target)}`;
</script>

<template>
  <a :href="url" :hreflang="target" :lang="target" @click="rememberLanguage(target)"><slot /></a>
</template>
