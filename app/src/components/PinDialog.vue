<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HFlex from "@/components/c/hFlex.vue";
import HInputOtp from "@/components/c/hInputOtp.vue";
import HModal from "@/components/c/hModal.vue";
import HText from "@/components/c/hText.vue";
import { useSessionStore } from "@/stores/session";

const PIN_LENGTH = 6;

const sessionStore = useSessionStore();
const { t } = useI18n();

const digits = ref<string[]>([]);

const isOpen = computed(() => sessionStore.pinRequest !== undefined);
const pin = computed(() => digits.value.join(""));
const isComplete = computed(() => new RegExp(`^\\d{${PIN_LENGTH}}$`).test(pin.value));

function isDigit(value: string) {
  return value === "" || /^\d$/.test(value);
}

function submitPin() {
  if (isComplete.value) {
    const value = pin.value;
    digits.value = [];
    void sessionStore.submitPin(value);
  }
}

function closePinDialog() {
  digits.value = [];
  void sessionStore.submitPin(null);
}
</script>

<template>
  <h-modal
    class="pin-dialog"
    :mask-closable="false"
    preset="card"
    :show="isOpen"
    :title="t('pairing.title')"
    @update:show="closePinDialog()">
    <h-flex vertical :size="16">
      <h-text>{{ t("pairing.help", { name: sessionStore.pinRequest?.hostName ?? "" }) }}</h-text>
      <h-input-otp
        v-model:value="digits"
        :allow-input="isDigit"
        :length="PIN_LENGTH"
        size="large"
        @finish="submitPin()" />
    </h-flex>
    <template #footer>
      <h-flex justify="end" :size="8">
        <h-button quaternary @click="closePinDialog()">{{ t("pairing.cancel") }}</h-button>
        <h-button :disabled="!isComplete" type="primary" @click="submitPin()">
          {{ t("pairing.submit") }}
        </h-button>
      </h-flex>
    </template>
  </h-modal>
</template>

<style lang="scss">
// Not scoped: the modal is teleported out of the component
.pin-dialog {
  width: 420px;
}
</style>
