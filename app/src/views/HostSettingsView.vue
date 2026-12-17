<script setup lang="ts">
import { computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HForm from "@/components/c/hForm.vue";
import HFormItem from "@/components/c/hFormItem.vue";
import HInput from "@/components/c/hInput.vue";
import HInputNumber from "@/components/c/hInputNumber.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import LanguageCard from "@/components/LanguageCard.vue";
import UpdateCard from "@/components/UpdateCard.vue";
import { useLoader } from "@/composables/useLoader";
import { BITRATE_MAX_MBPS, BITRATE_MIN_MBPS } from "@/models/VideoPreset";
import { useHostingStore } from "@/stores/hosting";

const PORT_MIN = 1024;
const PORT_MAX = 65535;
const DISPLAY_MAX = 15;

const hostingStore = useHostingStore();
const saving = useLoader();
const { t } = useI18n();

const maxBitrateMbps = computed({
  get: () => (hostingStore.settings ? hostingStore.settings.maxBitrateKbps / 1000 : null),
  set: (value: number | null) => {
    if (value !== null && hostingStore.settings) {
      hostingStore.settings.maxBitrateKbps = Math.round(value * 1000);
    }
  },
});

const port = computed({
  get: () => hostingStore.settings?.port ?? null,
  set: (value: number | null) => {
    if (value !== null && hostingStore.settings) {
      hostingStore.settings.port = Math.round(value);
    }
  },
});

const display = computed({
  get: () => hostingStore.settings?.display ?? null,
  set: (value: number | null) => {
    if (value !== null && hostingStore.settings) {
      hostingStore.settings.display = Math.round(value);
    }
  },
});

async function saveSettings() {
  await saving.run(() => hostingStore.saveSettings());
}

onMounted(() => {
  void hostingStore.loadSettings();
});
</script>

<template>
  <h-flex vertical :size="16">
    <h-card size="small" :title="t('hostSettings.title')">
      <transition mode="out-in" name="fade">
        <h-form v-if="hostingStore.settings" label-placement="left" label-width="auto">
          <h-form-item :label="t('hostSettings.name')">
            <h-input
              v-model:value="hostingStore.settings.name"
              class="host-settings-field"
              clearable
              :placeholder="hostingStore.settings.computerName" />
          </h-form-item>
          <h-form-item :label="t('hostSettings.port')">
            <h-input-number
              v-model:value="port"
              class="host-settings-field"
              :max="PORT_MAX"
              :min="PORT_MIN"
              :show-button="false" />
          </h-form-item>
          <h-form-item :label="t('hostSettings.display')">
            <h-input-number
              v-model:value="display"
              class="host-settings-field"
              :max="DISPLAY_MAX"
              :min="0" />
          </h-form-item>
          <h-form-item :label="t('hostSettings.maxBitrate')">
            <h-input-number
              v-model:value="maxBitrateMbps"
              class="host-settings-field"
              :max="BITRATE_MAX_MBPS"
              :min="BITRATE_MIN_MBPS"
              :step="50">
              <template #suffix>Mbit/s</template>
            </h-input-number>
          </h-form-item>
          <h-form-item :label="t('hostSettings.audio')">
            <h-switch v-model:value="hostingStore.settings.audio" />
          </h-form-item>
          <h-form-item :label="t('hostSettings.startAtLogin')">
            <h-switch v-model:value="hostingStore.settings.startAtLogin" />
          </h-form-item>
          <h-form-item :label="t('hostSettings.autoUpdate')">
            <h-switch v-model:value="hostingStore.settings.autoUpdate" />
          </h-form-item>
          <h-form-item :label="t('hostSettings.testPattern')">
            <h-switch v-model:value="hostingStore.settings.testPattern" />
          </h-form-item>
        </h-form>
        <div v-else class="host-settings-placeholder" />
      </transition>
      <p class="help-text">{{ t("hostSettings.help") }}</p>
      <template #action>
        <h-flex justify="end">
          <h-button :disabled="!hostingStore.hasChanges" @click="hostingStore.discardChanges()">
            {{ t("hostSettings.discard") }}
          </h-button>
          <h-button
            :disabled="!hostingStore.hasChanges"
            :loading="saving.loading"
            type="primary"
            @click="saveSettings()">
            {{ t("hostSettings.save") }}
          </h-button>
        </h-flex>
      </template>
    </h-card>
    <language-card />
    <update-card />
  </h-flex>
</template>

<style scoped lang="scss">
.host-settings-field {
  width: 260px;
}

.host-settings-placeholder {
  min-height: 320px;
}
</style>
