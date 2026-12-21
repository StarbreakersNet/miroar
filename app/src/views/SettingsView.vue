<script setup lang="ts">
import { computed } from "vue";
import { RouterView, useRoute } from "vue-router";
import { useI18n } from "vue-i18n";
import HText from "@/components/c/hText.vue";
import { useSessionStore } from "@/stores/session";

const sessionStore = useSessionStore();
const route = useRoute();
const { t } = useI18n();

const showNotice = computed(
  () => Boolean(sessionStore.connected) && route.meta.appliesNextTime === true
);
</script>

<template>
  <div>
    <transition name="fade">
      <h-text v-if="showNotice" class="settings-notice" tag="p" type="info">
        {{ t("settings.appliesNextTime") }}
      </h-text>
    </transition>
    <router-view v-slot="{ Component: section }">
      <transition mode="out-in" name="page">
        <component :is="section" />
      </transition>
    </router-view>
  </div>
</template>

<style scoped lang="scss">
.settings-notice {
  margin: 0;
  padding-bottom: 16px;
}
</style>
