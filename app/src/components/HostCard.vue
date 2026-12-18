<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HSelect from "@/components/c/hSelect.vue";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import { displayDetails } from "@/utils/hostDisplay";
import type { HostDisplay, HostEntry } from "@/types/Host";

const { host } = defineProps<{
  host: HostEntry;
}>();

const hostsStore = useHostsStore();
const sessionStore = useSessionStore();
const removing = useLoader();
const { t } = useI18n();

const isConnecting = computed(() => sessionStore.connectingAddress === host.address);
const isWatching = computed(() => sessionStore.connected?.address === host.address);
const watchLabel = computed(() => {
  if (isWatching.value) {
    return t("hosts.watching");
  }
  return host.isPaired ? t("hosts.watch") : t("hosts.pair");
});

const displayOptions = computed(() =>
  host.displays.map((display, index) => ({
    value: display.id,
    label: displayLabel(display, index),
    disabled: !display.canStream,
  }))
);

const selectedDisplay = computed({
  get: () => host.display,
  set: (id: string | null) => void chooseDisplay(id),
});

function displayLabel(display: HostDisplay, index: number) {
  const name = display.name || t("hosts.displayUnnamed");
  const parts = [`${index + 1}. ${name}`, displayDetails(display)];
  if (display.isPrimary) {
    parts.push(t("hosts.displayPrimary"));
  }
  if (display.isHdr) {
    parts.push("HDR");
  }
  if (!display.canStream) {
    parts.push(t("hosts.displayUnsupported"));
  }
  return parts.join(" · ");
}

// Watching this host: the stream starts again on the chosen display
async function chooseDisplay(id: string | null) {
  await hostsStore.chooseDisplay(host.address, id);
  if (isWatching.value) {
    await sessionStore.connect(host);
  }
}

async function removeHost() {
  await removing.run(() => hostsStore.remove(host.address));
}

// Unpaired: the same connection asks the host for a code first
async function watchHost() {
  await sessionStore.connect(host);
}
</script>

<template>
  <h-card size="small" :title="host.name">
    <template #header-extra>
      <h-text class="mono" depth="3">{{ host.address }}</h-text>
    </template>
    <h-flex v-if="host.displays.length > 1" align="center" class="host-display" :wrap="false">
      <h-text depth="3">{{ t("hosts.display") }}</h-text>
      <h-select
        v-model:value="selectedDisplay"
        class="host-display-select"
        :disabled="sessionStore.isBusy && !isWatching"
        :options="displayOptions"
        size="small" />
    </h-flex>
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
          {{ watchLabel }}
        </h-button>
      </h-flex>
    </h-flex>
    <transition name="fade">
      <p v-if="!host.isPaired" class="help-text host-pair-help">{{ t("hosts.pairHelp") }}</p>
    </transition>
  </h-card>
</template>

<style scoped lang="scss">
.host-display {
  margin-bottom: 12px;
}

.host-pair-help {
  margin-top: 8px;
}

.host-display-select {
  max-width: 480px;
}
</style>
