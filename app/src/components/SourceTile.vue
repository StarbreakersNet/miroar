<script setup lang="ts">
import { computed, h } from "vue";
import { useI18n } from "vue-i18n";
import { IconDots, IconPlayerPlayFilled, IconPlayerStopFilled, IconTrash } from "@tabler/icons-vue";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HDropdown from "@/components/c/hDropdown.vue";
import HIcon from "@/components/c/hIcon.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import HostScene from "@/components/scene/HostScene.vue";
import { useLoader } from "@/composables/useLoader";
import { useSessionStore } from "@/stores/session";
import type { SceneScreen, SceneState } from "@/types/Scene";

const {
  name,
  state,
  stateLabel,
  stateHelp,
  watchLabel,
  screens,
  selected,
  canChoose = false,
  canWatch = true,
  compact = false,
} = defineProps<{
  name: string;
  state: SceneState;
  stateLabel: string;
  /** Tooltip of the state */
  stateHelp?: string;
  watchLabel: string;
  screens: SceneScreen[];
  selected: string;
  /** The screens are buttons that choose the one to watch */
  canChoose?: boolean;
  canWatch?: boolean;
  compact?: boolean;
}>();

const emit = defineEmits<{ chosen: [id: string]; watched: []; removed: [] }>();

defineSlots<{
  /** What is watched: a display, a mode */
  display?: () => unknown;
  /** Shown while the source is watched */
  default?: () => unknown;
}>();

const sessionStore = useSessionStore();
const stopping = useLoader();
const { t } = useI18n();

const isWatching = computed(() => state === "live");
const isOpening = computed(() => state === "rising");

const menuOptions = computed(() => [
  {
    key: "remove",
    label: t("hosts.remove"),
    disabled: isWatching.value || isOpening.value,
    icon: () => h(HIcon, null, { default: () => h(IconTrash, { stroke: 1.75 }) }),
  },
]);

async function stopWatching() {
  await stopping.run(() => sessionStore.disconnect());
}
</script>

<template>
  <h-card
    class="source-tile"
    :class="{ 'source-tile--compact': compact }"
    content-style="padding: 0"
    size="small">
    <div class="source-tile-stage">
      <div class="source-tile-scene">
        <host-scene
          :can-choose="canChoose"
          :screens="screens"
          :selected="selected"
          :state="state"
          @chosen="emit('chosen', $event)" />
      </div>
      <div class="source-tile-head">
        <div>
          <h2>{{ name }}</h2>
          <p :title="stateHelp">
            <span class="source-tile-dot" :class="`source-tile-dot--${state}`" />
            {{ stateLabel }}
          </p>
        </div>
        <h-dropdown :options="menuOptions" trigger="click" @select="emit('removed')">
          <h-button :aria-label="t('hosts.more')" circle quaternary size="small">
            <template #icon>
              <h-icon><icon-dots /></h-icon>
            </template>
          </h-button>
        </h-dropdown>
      </div>
      <div class="source-tile-foot">
        <div class="source-tile-display"><slot name="display" /></div>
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
          :disabled="!canWatch || (sessionStore.isBusy && !isOpening)"
          :loading="isOpening"
          type="primary"
          @click="emit('watched')">
          <template #icon>
            <h-icon><icon-player-play-filled /></h-icon>
          </template>
          {{ watchLabel }}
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

.source-tile {
  overflow: hidden;
  // Keeps the scene inside the rounded corners in WebKit
  isolation: isolate;
  transition: border-color 0.25s ease;

  &:hover {
    border-color: color-mix(in srgb, var(--mr-primary) 45%, var(--mr-border));
  }
}

.source-tile-stage {
  position: relative;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  height: variables.$scene-height;
}

.source-tile-scene {
  position: absolute;
  inset: 0;
}

.source-tile-head,
.source-tile-foot {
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

.source-tile-head {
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

.source-tile-foot {
  align-items: center;
}

.source-tile-dot {
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--mr-text-3);
  transition: background-color 0.4s ease;
}

.source-tile-dot--dawn {
  background: var(--mr-ready);
}

.source-tile-dot--rising,
.source-tile-dot--live {
  background: var(--mr-primary);
}

.source-tile-display {
  display: flex;
  flex-direction: column;
  min-width: 0;
  font-size: variables.$font-size-help;
  line-height: 1.4;

  :slotted(strong) {
    font-weight: 600;
  }

  :slotted(span) {
    color: var(--mr-text-2);
    font-variant-numeric: tabular-nums;
  }
}

.source-tile--compact {
  .source-tile-stage {
    height: variables.$scene-height-compact;
    padding-left: variables.$scene-width-compact;
  }

  .source-tile-scene {
    right: auto;
    width: variables.$scene-width-compact;
  }

  .source-tile-foot {
    padding-top: 0;
  }

  .source-tile-display {
    flex: 1;
    max-width: 380px;
  }
}

@media (prefers-reduced-motion: reduce) {
  .source-tile,
  .source-tile-dot {
    transition: none;
  }
}
</style>
