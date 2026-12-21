<script setup lang="ts">
import { computed, h } from "vue";
import { useI18n } from "vue-i18n";
import { IconDots, IconPlayerPlayFilled, IconPlayerStopFilled, IconTrash } from "@tabler/icons-vue";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HDropdown from "@/components/c/hDropdown.vue";
import HIcon from "@/components/c/hIcon.vue";
import HSelect from "@/components/c/hSelect.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import HostScene from "@/components/scene/HostScene.vue";
import { useLoader } from "@/composables/useLoader";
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
const stopping = useLoader();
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

const menuOptions = computed(() => [
  {
    key: "remove",
    label: t("hosts.remove"),
    disabled: isWatching.value || isConnecting.value,
    icon: () => h(HIcon, null, { default: () => h(IconTrash, { stroke: 1.75 }) }),
  },
]);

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

async function stopWatching() {
  await stopping.run(() => sessionStore.disconnect());
}

function removeHost() {
  void hostsStore.remove(host.address);
}
</script>

<template>
  <h-card
    class="host-tile"
    :class="{ 'host-tile--compact': compact }"
    content-style="padding: 0"
    size="small">
    <div class="host-tile-stage">
      <div class="host-tile-scene">
        <host-scene
          :can-choose="!compact && canChoose && !isLocked"
          :screens="screens"
          :selected="chosenId"
          :state="state"
          @chosen="chooseDisplay($event)" />
      </div>
      <div class="host-tile-head">
        <div>
          <h2>{{ host.name }}</h2>
          <p :title="host.isPaired ? undefined : t('hosts.pairHelp')">
            <span class="host-tile-dot" :class="`host-tile-dot--${state}`" />
            {{ stateLabel }}
          </p>
        </div>
        <h-dropdown :options="menuOptions" trigger="click" @select="removeHost()">
          <h-button :aria-label="t('hosts.more')" circle quaternary size="small">
            <template #icon>
              <h-icon><icon-dots /></h-icon>
            </template>
          </h-button>
        </h-dropdown>
      </div>
      <div class="host-tile-foot">
        <div class="host-tile-display">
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
        </div>
        <h-button
          v-if="isWatching"
          :loading="stopping.loading"
          secondary
          strong
          @click="stopWatching()">
          <template #icon>
            <h-icon><icon-player-stop-filled /></h-icon>
          </template>
          {{ t("session.stop") }}
        </h-button>
        <h-button
          v-else
          :disabled="sessionStore.isBusy && !isConnecting"
          :loading="isConnecting"
          type="primary"
          @click="watchHost()">
          <template #icon>
            <h-icon><icon-player-play-filled /></h-icon>
          </template>
          {{ host.isPaired ? t("hosts.watch") : t("hosts.pair") }}
        </h-button>
      </div>
    </div>
    <expand-block :open="isWatching">
      <slot />
    </expand-block>
  </h-card>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.host-tile {
  overflow: hidden;
  // Keeps the scene inside the rounded corners in WebKit
  isolation: isolate;
  transition: border-color 0.25s ease;

  &:hover {
    border-color: color-mix(in srgb, var(--mr-primary) 45%, var(--mr-border));
  }
}

.host-tile-stage {
  position: relative;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  height: variables.$scene-height;
}

.host-tile-scene {
  position: absolute;
  inset: 0;
}

.host-tile-head,
.host-tile-foot {
  position: relative;
  display: flex;
  gap: 16px;
  justify-content: space-between;
  padding: 14px 16px;
  // The screens behind stay clickable
  pointer-events: none;

  > * {
    pointer-events: auto;
  }
}

.host-tile-head {
  h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
    line-height: 1.25;
  }

  p {
    display: flex;
    gap: 7px;
    align-items: center;
    margin: 3px 0 0;
    font-size: variables.$font-size-help;
    color: var(--mr-text-2);
  }
}

.host-tile-foot {
  align-items: center;
}

.host-tile-dot {
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--mr-text-3);
  transition: background-color 0.4s ease;
}

.host-tile-dot--dawn {
  background: var(--mr-ready);
}

.host-tile-dot--rising,
.host-tile-dot--live {
  background: var(--mr-primary);
}

.host-tile-display {
  display: flex;
  flex-direction: column;
  min-width: 0;
  font-size: variables.$font-size-help;
  line-height: 1.4;

  strong {
    font-weight: 600;
  }

  span {
    color: var(--mr-text-2);
    font-variant-numeric: tabular-nums;
  }
}

.host-tile--compact {
  .host-tile-stage {
    height: variables.$scene-height-compact;
    padding-left: variables.$scene-width-compact;
  }

  .host-tile-scene {
    right: auto;
    width: variables.$scene-width-compact;
  }

  .host-tile-foot {
    padding-top: 0;
  }

  .host-tile-display {
    flex: 1;
    max-width: 380px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .host-tile,
  .host-tile-dot {
    transition: none;
  }
}
</style>
