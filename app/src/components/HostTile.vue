<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HSelect from "@/components/c/hSelect.vue";
import SourceTile from "@/components/SourceTile.vue";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import { displayDetails, shortAddress } from "@/utils/hostDisplay";
import type { HostDisplay, HostEntry } from "@/types/Host";
import type { SceneScreen, SceneState } from "@/types/Scene";

const { host, compact = false } = defineProps<{
  host: HostEntry;
  compact?: boolean;
}>();

const hostsStore = useHostsStore();
const sessionStore = useSessionStore();
const { t } = useI18n();

const isConnecting = computed(() => sessionStore.connectingAddress === host.address);
const isWatching = computed(() => sessionStore.connected?.address === host.address);

const state = computed<SceneState>(() => {
  if (isWatching.value) {
    return "live";
  }
  if (isConnecting.value) {
    return "rising";
  }
  return hostsStore.isOnLocalNetwork(host) ? "dawn" : "night";
});

const stateLabel = computed(() => {
  if (state.value === "live" || state.value === "rising") {
    return t(`hosts.state.${state.value}`);
  }
  return host.isPaired ? t(`hosts.state.${state.value}`) : t("hosts.state.unpaired");
});

// Unknown until a first connection: a plain screen stands for them
const allScreens = computed<SceneScreen[]>(() =>
  host.displays.length > 0
    ? host.displays.map((display, index) => ({
        id: display.id,
        name: displayName(display, index),
        ratio: display.resolution.width / display.resolution.height,
        canStream: display.canStream,
        note: display.canStream ? details(display) : t("hosts.displayUnsupported"),
      }))
    : [{ id: "", name: "", ratio: 16 / 9, canStream: true }]
);
const chosenId = computed(() => host.display ?? allScreens.value[0].id);
const screens = computed(() =>
  compact ? allScreens.value.filter(screen => screen.id === chosenId.value) : allScreens.value
);
const chosenIndex = computed(() =>
  host.displays.findIndex(display => display.id === chosenId.value)
);
const chosen = computed(() => host.displays[chosenIndex.value]);
const canChoose = computed(() => host.displays.length > 1);
const isLocked = computed(() => sessionStore.isBusy && !isWatching.value);

const displayOptions = computed(() =>
  host.displays.map((display, index) => ({
    value: display.id,
    label: `${displayName(display, index)} · ${details(display)}`,
    disabled: !display.canStream,
  }))
);

function displayName(display: HostDisplay, index: number) {
  return display.name || t("hosts.displayNumber", { n: index + 1 });
}

function details(display: HostDisplay) {
  return `${displayDetails(display)}${display.isHdr ? " · HDR" : ""}`;
}

// Watching this host: the stream starts again on the chosen display
async function chooseDisplay(id: string) {
  await hostsStore.chooseDisplay(host.address, id);
  if (isWatching.value) {
    await sessionStore.connect(host);
  }
}

// Unpaired: the same connection asks the host for a code first
async function watchHost() {
  await sessionStore.connect(host);
}

function removeHost() {
  void hostsStore.remove(host.address);
}
</script>

<template>
  <source-tile
    :can-choose="!compact && canChoose && !isLocked"
    :compact="compact"
    :name="host.name"
    :screens="screens"
    :selected="chosenId"
    :state="state"
    :state-help="host.isPaired ? undefined : t('hosts.pairHelp')"
    :state-label="stateLabel"
    :watch-label="host.isPaired ? t('hosts.watch') : t('hosts.pair')"
    @chosen="chooseDisplay($event)"
    @removed="removeHost()"
    @watched="watchHost()">
    <template #display>
      <h-select
        v-if="compact && canChoose"
        :aria-label="t('hosts.display')"
        :disabled="isLocked"
        :options="displayOptions"
        size="small"
        :value="chosenId"
        @update:value="chooseDisplay($event)" />
      <template v-else-if="chosen">
        <strong>{{ displayName(chosen, chosenIndex) }}</strong>
        <span>{{ details(chosen) }}</span>
      </template>
      <span v-else>{{ shortAddress(host.address) }}</span>
    </template>
    <slot />
  </source-tile>
</template>
