<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HInput from "@/components/c/hInput.vue";
import HInputNumber from "@/components/c/hInputNumber.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import NetworkInterfaceSelect from "@/components/NetworkInterfaceSelect.vue";
import SettingRow from "@/components/SettingRow.vue";
import NetworkPreview from "@/components/settings/NetworkPreview.vue";
import { useHostingStore } from "@/stores/hosting";

const PORT_MIN = 1024;
const PORT_MAX = 65535;

const hostingStore = useHostingStore();
const { t } = useI18n();

const port = computed({
  get: () => hostingStore.settings?.port ?? null,
  set: (value: number | null) => {
    if (value !== null && hostingStore.settings) {
      hostingStore.settings.port = Math.round(value);
    }
  },
});
</script>

<template>
  <transition mode="out-in" name="fade">
    <h-flex v-if="hostingStore.settings" vertical :size="16">
      <h-card class="host-network-seen" content-style="padding: 0" size="small">
        <network-preview :settings="hostingStore.settings" />
      </h-card>
      <h-card size="small">
        <setting-row :label="t('hostSettings.name')">
          <h-input
            v-model:value="hostingStore.settings.name"
            class="host-settings-field"
            clearable
            :placeholder="hostingStore.settings.computerName" />
        </setting-row>
        <setting-row :help="t('hostSettings.announceHelp')" :label="t('hostSettings.announce')">
          <h-switch v-model:value="hostingStore.settings.announce" />
        </setting-row>
        <setting-row :help="t('hostSettings.portHelp')" :label="t('hostSettings.port')">
          <h-input-number
            v-model:value="port"
            class="host-settings-field"
            :max="PORT_MAX"
            :min="PORT_MIN"
            :show-button="false" />
        </setting-row>
        <setting-row :help="t('network.hostHelp')" :label="t('network.interface')">
          <network-interface-select
            v-model="hostingStore.settings.interface"
            :interfaces="hostingStore.networkInterfaces"
            @opened="hostingStore.loadNetworkInterfaces()" />
        </setting-row>
      </h-card>
    </h-flex>
    <div v-else class="host-settings-placeholder" />
  </transition>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.host-network-seen {
  overflow: hidden;
}

.host-settings-field {
  width: variables.$setting-field-width;
}

.host-settings-placeholder {
  min-height: 320px;
}
</style>
