<script setup lang="ts">
import { computed, onMounted } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HInput from "@/components/c/hInput.vue";
import HInputNumber from "@/components/c/hInputNumber.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import LanguageCard from "@/components/LanguageCard.vue";
import NetworkInterfaceSelect from "@/components/NetworkInterfaceSelect.vue";
import SettingRow from "@/components/SettingRow.vue";
import UpdateCard from "@/components/UpdateCard.vue";
import { useLoader } from "@/composables/useLoader";
import { BITRATE_MAX_MBPS, BITRATE_MIN_MBPS } from "@/models/VideoPreset";
import { useHostingStore } from "@/stores/hosting";
import type { StartMode } from "@/types/Hosting";

const PORT_MIN = 1024;
const PORT_MAX = 65535;
const START_MODES: StartMode[] = ["off", "signIn", "boot"];

const hostingStore = useHostingStore();
const saving = useLoader();
const resetting = useLoader();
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

async function saveSettings() {
  await saving.run(() => hostingStore.saveSettings());
}

// Shown in the form; saved only with Save, like any other change
async function loadDefaults() {
  await resetting.run(() => hostingStore.loadDefaultSettings());
}

onMounted(() => {
  void hostingStore.loadSettings();
  void hostingStore.loadNetworkInterfaces();
});
</script>

<template>
  <h-flex vertical :size="16">
    <h-card size="small" :title="t('hostSettings.title')">
      <transition mode="out-in" name="fade">
        <div v-if="hostingStore.settings">
          <setting-row :label="t('hostSettings.name')">
            <h-input
              v-model:value="hostingStore.settings.name"
              class="host-settings-field"
              clearable
              :placeholder="hostingStore.settings.computerName" />
          </setting-row>
          <setting-row :help="t('hostSettings.portHelp')" :label="t('hostSettings.port')">
            <h-input-number
              v-model:value="port"
              class="host-settings-field"
              :max="PORT_MAX"
              :min="PORT_MIN"
              :show-button="false" />
          </setting-row>
          <setting-row
            :help="t('hostSettings.maxBitrateHelp')"
            :label="t('hostSettings.maxBitrate')">
            <h-input-number
              v-model:value="maxBitrateMbps"
              class="host-settings-field"
              :max="BITRATE_MAX_MBPS"
              :min="BITRATE_MIN_MBPS"
              :step="50">
              <template #suffix>Mbit/s</template>
            </h-input-number>
          </setting-row>
          <setting-row :help="t('hostSettings.audioHelp')" :label="t('hostSettings.audio')">
            <h-switch v-model:value="hostingStore.settings.audio" />
          </setting-row>
          <setting-row :help="t('hostSettings.announceHelp')" :label="t('hostSettings.announce')">
            <h-switch v-model:value="hostingStore.settings.announce" />
          </setting-row>
          <setting-row :help="t('network.hostHelp')" :label="t('network.interface')">
            <network-interface-select
              v-model="hostingStore.settings.interface"
              :interfaces="hostingStore.networkInterfaces"
              @opened="hostingStore.loadNetworkInterfaces()" />
          </setting-row>
          <setting-row :help="t('hostSettings.startModeHelp')" :label="t('hostSettings.startMode')">
            <h-radio-group v-model:value="hostingStore.settings.startMode">
              <h-radio-button v-for="mode in START_MODES" :key="mode" :value="mode">
                {{ t(`hostSettings.startModes.${mode}`) }}
              </h-radio-button>
            </h-radio-group>
          </setting-row>
          <setting-row :label="t('hostSettings.autoUpdate')">
            <h-switch v-model:value="hostingStore.settings.autoUpdate" />
          </setting-row>
          <setting-row
            :help="t('hostSettings.testPatternHelp')"
            :label="t('hostSettings.testPattern')">
            <h-switch v-model:value="hostingStore.settings.testPattern" />
          </setting-row>
        </div>
        <div v-else class="host-settings-placeholder" />
      </transition>
      <template #action>
        <h-flex justify="end">
          <h-button quaternary :loading="resetting.loading" @click="loadDefaults()">
            {{ t("hostSettings.defaults") }}
          </h-button>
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
@use "@/assets/variables";

.host-settings-field {
  width: variables.$setting-field-width;
}

.host-settings-placeholder {
  min-height: 320px;
}
</style>
