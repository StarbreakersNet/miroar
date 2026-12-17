<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HFlex from "@/components/c/hFlex.vue";
import HModal from "@/components/c/hModal.vue";
import HText from "@/components/c/hText.vue";
import { useHostingStore } from "@/stores/hosting";

const hostingStore = useHostingStore();
const { t } = useI18n();

const isOpen = computed(() => hostingStore.pin !== undefined);
</script>

<template>
  <h-modal
    class="host-pin-dialog"
    :mask-closable="false"
    preset="card"
    :show="isOpen"
    :title="t('hostPairing.title')"
    @update:show="hostingStore.dismissPin()">
    <h-flex vertical align="center" :size="16">
      <h-text>{{ t("hostPairing.help") }}</h-text>
      <span class="host-pin-dialog-code mono">{{ hostingStore.pin }}</span>
      <h-text depth="3">{{ t("hostPairing.expiry") }}</h-text>
    </h-flex>
    <template #footer>
      <h-flex justify="end">
        <h-button quaternary @click="hostingStore.dismissPin()">
          {{ t("hostPairing.hide") }}
        </h-button>
      </h-flex>
    </template>
  </h-modal>
</template>

<style lang="scss">
// Not scoped: the modal is teleported out of the component
.host-pin-dialog {
  width: 420px;
}

.host-pin-dialog-code {
  font-size: 44px;
  font-weight: 600;
  letter-spacing: 0.3em;
}
</style>
