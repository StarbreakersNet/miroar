<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HFlex from "@/components/c/hFlex.vue";
import HCard from "@/components/c/hCard.vue";
import CaptureFinder from "@/components/CaptureFinder.vue";
import CaptureTile from "@/components/CaptureTile.vue";
import HostFinder from "@/components/HostFinder.vue";
import HostRestartPanel from "@/components/HostRestartPanel.vue";
import HostTile from "@/components/HostTile.vue";
import HostScene from "@/components/scene/HostScene.vue";
import CaptureLive from "@/components/session/CaptureLive.vue";
import SessionLive from "@/components/session/SessionLive.vue";
import { useMediaQuery } from "@/composables/useMediaQuery";
import { useCapturesStore } from "@/stores/captures";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import type { CaptureEntry } from "@/types/Capture";
import type { HostEntry } from "@/types/Host";
import type { SceneScreen } from "@/types/Scene";

const NO_HOST: SceneScreen[] = [{ id: "", name: "", ratio: 16 / 9, canStream: true }];

const capturesStore = useCapturesStore();
const hostsStore = useHostsStore();
const sessionStore = useSessionStore();
const isWide = useMediaQuery("(min-width: 1240px)");
const { t } = useI18n();

const sourceCount = computed(() => hostsStore.hosts.length + capturesStore.captures.length);
// The watched source takes the whole width: columns need two others
const hasColumns = computed(
  () => isWide.value && sourceCount.value - (sessionStore.isWatching ? 1 : 0) > 1
);

function isWatched(host: HostEntry) {
  return sessionStore.connected?.address === host.address;
}

// A host out of sight takes less room than those ready to be watched
function isCompact(host: HostEntry) {
  const isActive = isWatched(host) || sessionStore.connectingAddress === host.address;
  return !hasColumns.value && !isActive && !hostsStore.isOnLocalNetwork(host);
}

function isWatchedCapture(capture: CaptureEntry) {
  return sessionStore.capture?.id === capture.id;
}

function isCompactCapture(capture: CaptureEntry) {
  return !hasColumns.value && !isWatchedCapture(capture) && !capture.isPlugged;
}
</script>

<template>
  <h-flex vertical :size="16">
    <transition mode="out-in" name="fade">
      <host-restart-panel v-if="sessionStore.reconnecting" />
    </transition>
    <transition-group
      class="hosts-tiles"
      :class="{ 'hosts-tiles--columns': hasColumns }"
      name="hosts-tile"
      tag="div">
      <h-card
        v-if="sourceCount === 0"
        key="empty"
        class="hosts-empty"
        content-style="padding: 0"
        size="small">
        <host-scene :screens="NO_HOST" selected="" state="night" />
        <p>
          <strong>{{ t("hosts.emptyTitle") }}</strong>
          {{ t("hosts.empty") }}
        </p>
      </h-card>
      <host-tile
        v-for="host in hostsStore.hosts"
        :key="host.address"
        :class="{ 'hosts-tile--watched': isWatched(host) }"
        :compact="isCompact(host)"
        :host="host">
        <session-live v-if="isWatched(host)" />
      </host-tile>
      <capture-tile
        v-for="capture in capturesStore.captures"
        :key="capture.id"
        :capture="capture"
        :class="{ 'hosts-tile--watched': isWatchedCapture(capture) }"
        :compact="isCompactCapture(capture)">
        <capture-live v-if="isWatchedCapture(capture)" />
      </capture-tile>
    </transition-group>
    <host-finder />
    <capture-finder v-if="capturesStore.isSupported" />
  </h-flex>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.hosts-tiles {
  position: relative;
  display: grid;
  gap: 16px;
}

.hosts-tiles--columns {
  grid-template-columns: 1fr 1fr;

  .hosts-tile--watched {
    grid-column: 1 / -1;
  }
}

.hosts-empty {
  position: relative;
  height: variables.$scene-height;
  overflow: hidden;
  isolation: isolate;

  p {
    position: absolute;
    right: 16px;
    bottom: 14px;
    left: 16px;
    display: grid;
    margin: 0;
    font-size: variables.$font-size-help;
    color: var(--mr-text-2);
    text-align: center;
  }

  strong {
    font-size: 15px;
    color: var(--mr-text);
  }
}

.hosts-tile-enter-active,
.hosts-tile-leave-active,
.hosts-tile-move {
  transition:
    opacity 0.3s ease,
    transform 0.45s cubic-bezier(0.22, 0.9, 0.3, 1);
}

.hosts-tile-enter-from {
  opacity: 0;
  transform: translateY(24px);
}

.hosts-tile-leave-to {
  opacity: 0;
  transform: scale(0.96);
}

// Out of the flow at once, so that the others move into its place
.hosts-tile-leave-active {
  position: absolute;
  right: 0;
  left: 0;
}

@media (prefers-reduced-motion: reduce) {
  .hosts-tile-enter-active,
  .hosts-tile-leave-active,
  .hosts-tile-move {
    transition: none;
  }
}
</style>
