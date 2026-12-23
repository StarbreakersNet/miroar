<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HFlex from "@/components/c/hFlex.vue";
import HModal from "@/components/c/hModal.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import HText from "@/components/c/hText.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import SettingRow from "@/components/SettingRow.vue";
import { useLoader } from "@/composables/useLoader";
import { useUpdateStore } from "@/stores/update";
import type { UpdateChannel } from "@/types/Update";

const CHANNELS: UpdateChannel[] = ["stable", "beta", "alpha"];

const updateStore = useUpdateStore();
const goingBack = useLoader();
const { t } = useI18n();

const isConfirming = ref(false);
const question = ref<"alphaConfirm" | "goBackConfirm">("alphaConfirm");

const channel = computed(() => updateStore.info?.channel ?? "stable");
const canGoBack = computed(() => Boolean(updateStore.info?.goBackVersion));
// Kept while the block folds
const goBackVersion = computed<string>(
  previous => updateStore.info?.goBackVersion ?? previous ?? ""
);
const isInstalling = computed(() => updateStore.info?.state === "installing");
const isBusy = computed(() =>
  ["checking", "downloading", "installing"].includes(updateStore.info?.state ?? "")
);
const keepText = computed(() =>
  channel.value === "alpha"
    ? ""
    : t(`update.channel.keep.${channel.value}`, { version: updateStore.info?.current ?? "" })
);

function choose(next: UpdateChannel) {
  if (next === "alpha") {
    ask("alphaConfirm");
  } else {
    void updateStore.setChannel(next);
  }
}

function ask(next: typeof question.value) {
  question.value = next;
  isConfirming.value = true;
}

async function confirm() {
  isConfirming.value = false;
  if (question.value === "alphaConfirm") {
    await updateStore.setChannel("alpha");
  } else {
    await goingBack.run(() => updateStore.goBack());
  }
}
</script>

<template>
  <div class="update-channel-row">
    <div>
      <setting-row :help="t(`update.channel.help.${channel}`)" :label="t('update.channel.label')">
        <h-radio-group :disabled="isInstalling" :value="channel" @update:value="choose($event)">
          <h-radio-button v-for="name in CHANNELS" :key="name" :value="name">
            {{ t(`update.channel.names.${name}`) }}
          </h-radio-button>
        </h-radio-group>
      </setting-row>
    </div>
    <expand-block :open="canGoBack">
      <div class="update-channel-row-back">
        <h-text class="update-channel-row-keep">{{ keepText }}</h-text>
        <h-button
          :disabled="isBusy"
          :loading="goingBack.loading"
          secondary
          @click="ask('goBackConfirm')">
          {{ t("update.channel.goBack", { version: goBackVersion }) }}
        </h-button>
      </div>
    </expand-block>
    <h-modal
      v-model:show="isConfirming"
      class="update-channel-dialog"
      preset="card"
      :title="t(`update.channel.${question}.title`, { version: goBackVersion })">
      <h-text>{{ t(`update.channel.${question}.text`) }}</h-text>
      <template #footer>
        <h-flex justify="end" :size="8">
          <h-button quaternary @click="isConfirming = false">
            {{ t("update.channel.cancel") }}
          </h-button>
          <h-button type="primary" @click="confirm()">
            {{ t(`update.channel.${question}.confirm`, { version: goBackVersion }) }}
          </h-button>
        </h-flex>
      </template>
    </h-modal>
  </div>
</template>

<style lang="scss" scoped>
.update-channel-row-back {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 16px;
  align-items: center;
  justify-content: space-between;
  margin-top: 12px;
  padding: 10px 12px;
  border: 1px solid var(--mr-border);
  border-radius: 10px;
}

.update-channel-row-keep {
  flex: 1 1 240px;
}
</style>

<style lang="scss">
// Not scoped: the modal is teleported out of the component
.update-channel-dialog {
  width: min(460px, calc(100vw - 32px));
}
</style>
