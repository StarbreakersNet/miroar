<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HFlex from "@/components/c/hFlex.vue";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostsStore } from "@/stores/hosts";
import type { DiscoveredHost } from "@/types/Host";

const hostsStore = useHostsStore();
const { t } = useI18n();

const addingId = ref<string>();
const searching = useLoader();

async function searchAgain() {
  await searching.run(() => hostsStore.searchAgain());
}

async function addHost(host: DiscoveredHost) {
  addingId.value = host.serverId;
  try {
    await hostsStore.add(host.name, host.address, host.serverId);
  } finally {
    addingId.value = undefined;
  }
}
</script>

<template>
  <transition mode="out-in" name="fade">
    <h-flex
      v-if="hostsStore.newHosts.length === 0"
      align="center"
      justify="space-between"
      :wrap="false">
      <h-text depth="3">{{ t("hosts.searching") }}</h-text>
      <h-button :loading="searching.loading" size="small" @click="searchAgain()">
        {{ t("hosts.searchAgain") }}
      </h-button>
    </h-flex>
    <ul v-else class="discovered-list">
      <li v-for="host in hostsStore.newHosts" :key="host.serverId">
        <h-flex align="center" justify="space-between" :wrap="false">
          <h-flex align="center" :size="8">
            <h-text strong>{{ host.name }}</h-text>
            <h-text class="mono" depth="3">{{ host.address }}</h-text>
            <h-tag v-if="!host.isCompatible" :bordered="false" size="small" type="warning">
              {{ t("hosts.incompatible", { version: host.version }) }}
            </h-tag>
          </h-flex>
          <h-button
            :disabled="!host.isCompatible"
            :loading="addingId === host.serverId"
            size="small"
            type="primary"
            @click="addHost(host)">
            {{ t("hosts.add") }}
          </h-button>
        </h-flex>
      </li>
    </ul>
  </transition>
</template>

<style scoped lang="scss">
.discovered-list {
  margin: 0;
  padding: 0;
  list-style: none;

  li + li {
    margin-top: 8px;
  }
}
</style>
