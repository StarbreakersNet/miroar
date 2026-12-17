<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import type { HostEntry } from "@/types/Host";

const { host } = defineProps<{
  host: HostEntry;
}>();

const hostsStore = useHostsStore();
const sessionStore = useSessionStore();
const removing = useLoader();
const { t } = useI18n();

const isConnecting = computed(() => sessionStore.connectingAddress === host.address);
const isWatching = computed(() => sessionStore.connected?.address === host.address);

async function removeHost() {
  await removing.run(() => hostsStore.remove(host.address));
}

async function watchHost() {
  await sessionStore.connect(host);
}
</script>

<template>
  <h-card size="small" :title="host.name">
    <template #header-extra>
      <h-text class="mono" depth="3">{{ host.address }}</h-text>
    </template>
    <h-flex align="center" justify="space-between">
      <h-flex :size="8">
        <h-tag :bordered="false" size="small" :type="host.isPaired ? 'success' : 'default'">
          {{ host.isPaired ? t("hosts.paired") : t("hosts.notPaired") }}
        </h-tag>
        <h-tag v-if="hostsStore.isOnLocalNetwork(host)" :bordered="false" size="small" type="info">
          {{ t("hosts.onLocalNetwork") }}
        </h-tag>
      </h-flex>
      <h-flex :size="8">
        <h-button
          :disabled="isWatching || isConnecting"
          :loading="removing.loading"
          quaternary
          @click="removeHost()">
          {{ t("hosts.remove") }}
        </h-button>
        <h-button
          :disabled="sessionStore.isBusy && !isConnecting"
          :loading="isConnecting"
          type="primary"
          @click="watchHost()">
          {{ isWatching ? t("hosts.watching") : t("hosts.watch") }}
        </h-button>
      </h-flex>
    </h-flex>
  </h-card>
</template>
