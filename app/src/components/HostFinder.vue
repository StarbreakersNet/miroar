<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { IconPlus, IconRefresh } from "@tabler/icons-vue";
import AddHostForm from "@/components/AddHostForm.vue";
import HButton from "@/components/c/hButton.vue";
import HIcon from "@/components/c/hIcon.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import FinderRow from "@/components/FinderRow.vue";
import FinderSection from "@/components/FinderSection.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostsStore } from "@/stores/hosts";
import { shortAddress } from "@/utils/hostDisplay";
import type { DiscoveredHost } from "@/types/Host";

const hostsStore = useHostsStore();
const searching = useLoader();
const { t } = useI18n();

const isFormOpen = ref(false);
const addingId = ref<string>();

async function addHost(host: DiscoveredHost) {
  addingId.value = host.serverId;
  try {
    await hostsStore.add(host.name, host.address, host.serverId);
  } finally {
    addingId.value = undefined;
  }
}

async function searchAgain() {
  await searching.run(() => hostsStore.searchAgain());
}
</script>

<template>
  <finder-section
    :note="t('hosts.searching')"
    :show-note="hostsStore.newHosts.length === 0"
    :title="t('hosts.discoveredTitle')">
    <template #action>
      <h-button
        :aria-label="t('hosts.searchAgain')"
        circle
        :loading="searching.loading"
        quaternary
        size="small"
        :title="t('hosts.searchAgain')"
        @click="searchAgain()">
        <template #icon>
          <h-icon><icon-refresh /></h-icon>
        </template>
      </h-button>
    </template>
    <finder-row
      v-for="host in hostsStore.newHosts"
      :key="host.serverId"
      :can-add="host.isCompatible"
      :loading="addingId === host.serverId"
      :name="host.name"
      :note="
        host.isCompatible
          ? shortAddress(host.address)
          : t('hosts.incompatible', { version: host.version })
      "
      @added="addHost(host)" />
    <template #footer>
      <h-button
        class="host-finder-toggle"
        quaternary
        size="small"
        @click="isFormOpen = !isFormOpen">
        <template #icon>
          <h-icon class="host-finder-plus" :class="{ 'host-finder-plus--open': isFormOpen }">
            <icon-plus />
          </h-icon>
        </template>
        {{ t("hosts.addTitle") }}
      </h-button>
      <expand-block :open="isFormOpen">
        <p class="help-text host-finder-help">{{ t("hosts.addHelp") }}</p>
        <add-host-form />
      </expand-block>
    </template>
  </finder-section>
</template>

<style lang="scss" scoped>
.host-finder-help {
  margin-bottom: 12px;
}

.host-finder-toggle {
  margin-left: -10px;
}

.host-finder-plus {
  transition: transform 0.25s ease;
}

.host-finder-plus--open {
  transform: rotate(45deg);
}

@media (prefers-reduced-motion: reduce) {
  .host-finder-plus {
    transition: none;
  }
}
</style>
