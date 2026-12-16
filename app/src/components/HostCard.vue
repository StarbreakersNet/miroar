<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostsStore } from "@/stores/hosts";
import type { HostEntry } from "@/types/Host";

const { host } = defineProps<{
  host: HostEntry;
}>();

const hostsStore = useHostsStore();
const removing = useLoader();
const { t } = useI18n();

async function removeHost() {
  await removing.run(() => hostsStore.remove(host.address));
}
</script>

<template>
  <h-card size="small" :title="host.name">
    <template #header-extra>
      <h-text class="mono" depth="3">{{ host.address }}</h-text>
    </template>
    <h-flex align="center" justify="space-between">
      <h-text depth="3">{{ t("hosts.comingSoon") }}</h-text>
      <h-flex :size="8">
        <h-button :loading="removing.loading" quaternary @click="removeHost()">
          {{ t("hosts.remove") }}
        </h-button>
        <h-button disabled type="primary">{{ t("hosts.watch") }}</h-button>
      </h-flex>
    </h-flex>
  </h-card>
</template>
