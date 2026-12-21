<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { IconPlus, IconRefresh } from "@tabler/icons-vue";
import AddHostForm from "@/components/AddHostForm.vue";
import HButton from "@/components/c/hButton.vue";
import HIcon from "@/components/c/hIcon.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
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
  <section class="host-finder">
    <header class="host-finder-head">
      <h2>{{ t("hosts.discoveredTitle") }}</h2>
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
    </header>
    <transition name="fade">
      <p v-if="hostsStore.newHosts.length === 0" class="host-finder-none">
        {{ t("hosts.searching") }}
      </p>
    </transition>
    <transition-group class="host-finder-list" name="host-finder-row" tag="ul">
      <li v-for="host in hostsStore.newHosts" :key="host.serverId">
        <span class="host-finder-dot" :class="{ 'host-finder-dot--off': !host.isCompatible }" />
        <strong>{{ host.name }}</strong>
        <span class="host-finder-note">
          {{
            host.isCompatible
              ? shortAddress(host.address)
              : t("hosts.incompatible", { version: host.version })
          }}
        </span>
        <h-button
          :disabled="!host.isCompatible"
          :loading="addingId === host.serverId"
          secondary
          size="small"
          type="primary"
          @click="addHost(host)">
          {{ t("hosts.add") }}
        </h-button>
      </li>
    </transition-group>
    <h-button class="host-finder-toggle" quaternary size="small" @click="isFormOpen = !isFormOpen">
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
  </section>
</template>

<style lang="scss" scoped>
.host-finder {
  margin-top: 8px;
}

.host-finder-head {
  display: flex;
  gap: 6px;
  align-items: center;

  h2 {
    margin: 0;
    font-size: 15px;
    font-weight: 600;
  }
}

.host-finder-none {
  margin: 8px 0;
  font-size: 13px;
  color: var(--mr-text-2);
}

.host-finder-list {
  position: relative;
  margin: 6px 0;
  padding: 0;
  list-style: none;

  li {
    display: flex;
    gap: 10px;
    align-items: center;
    padding: 9px 0;
    border-bottom: 1px solid var(--mr-border);
  }
}

.host-finder-dot {
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--mr-ready);
}

.host-finder-dot--off {
  background: #d97706;
}

.host-finder-note {
  flex: 1;
  font-size: 13px;
  color: var(--mr-text-2);
}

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

.host-finder-row-leave-active {
  transition: opacity 0.2s ease;
}

.host-finder-row-leave-to {
  opacity: 0;
}

@media (prefers-reduced-motion: reduce) {
  .host-finder-plus,
  .host-finder-row-leave-active {
    transition: none;
  }
}
</style>
