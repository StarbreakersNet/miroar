<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { IconCopy } from "@tabler/icons-vue";
import HButton from "@/components/c/hButton.vue";
import HIcon from "@/components/c/hIcon.vue";
import SceneTile from "@/components/scene/SceneTile.vue";
import { useCopy } from "@/composables/useCopy";
import { useHostingStore } from "@/stores/hosting";
import { shortAddress } from "@/utils/hostDisplay";
import type { HostSettings } from "@/types/Hosting";

const { settings } = defineProps<{ settings: HostSettings }>();

const hostingStore = useHostingStore();
const { copy } = useCopy();
const { t } = useI18n();

const name = computed(() => settings.name.trim() || settings.computerName);
const network = computed(() =>
  hostingStore.networkInterfaces.find(entry => entry.name === settings.interface)
);
const isMissing = computed(() => settings.interface !== null && !network.value);
const address = computed(() => {
  const ip = network.value?.addresses[0] ?? hostingStore.status?.localAddress;
  return ip && !isMissing.value ? shortAddress(`${ip}:${settings.port}`) : "";
});
const isFound = computed(() => settings.announce && !isMissing.value);
const line = computed(() => {
  if (isMissing.value) {
    return t("hostSettings.seen.interfaceMissing", { name: settings.interface });
  }
  return t(settings.announce ? "hostSettings.seen.announced" : "hostSettings.seen.hidden");
});

async function copyAddress() {
  await copy(address.value);
}
</script>

<template>
  <scene-tile
    :label="t('hostSettings.seen.title')"
    :state="isFound ? 'dawn' : 'night'"
    :title="name">
    <p class="network-preview-line">
      <span
        class="network-preview-dot"
        :class="{ 'network-preview-dot--on': isFound, 'network-preview-dot--error': isMissing }" />
      {{ line }}
    </p>
    <p class="network-preview-address">{{ address || t("hostStatus.addressUnknown") }}</p>
    <template #actions>
      <h-button :disabled="!address" secondary @click="copyAddress()">
        <template #icon>
          <h-icon><icon-copy /></h-icon>
        </template>
        {{ t("hostStatus.copyAddress") }}
      </h-button>
    </template>
  </scene-tile>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.network-preview-line {
  display: flex;
  gap: 8px;
  align-items: baseline;
  margin: 2px 0 6px;
  font-size: variables.$font-size-help;
  color: var(--mr-text-2);
}

.network-preview-dot {
  flex: none;
  width: 8px;
  height: 8px;
  background: var(--mr-text-3);
  border-radius: 50%;
}

.network-preview-dot--on {
  background: var(--mr-ready);
}

.network-preview-dot--error {
  background: #dc2626;
}

.network-preview-address {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  user-select: text;
}
</style>
