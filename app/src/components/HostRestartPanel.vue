<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useSessionStore } from "@/stores/session";

const sessionStore = useSessionStore();
const cancelling = useLoader();
const { t } = useI18n();

async function stopWaiting() {
  await cancelling.run(() => sessionStore.disconnect());
}
</script>

<template>
  <h-card
    v-if="sessionStore.reconnecting"
    size="small"
    :title="t('session.reconnecting.title', { name: sessionStore.reconnecting.hostName })">
    <h-text depth="3">{{ t("session.reconnecting.text") }}</h-text>
    <template #action>
      <h-flex justify="end">
        <h-button :loading="cancelling.loading" @click="stopWaiting()">
          {{ t("session.reconnecting.cancel") }}
        </h-button>
      </h-flex>
    </template>
  </h-card>
</template>
