<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HSelect from "@/components/c/hSelect.vue";
import SourceTile from "@/components/SourceTile.vue";
import { useCaptureModeLabel } from "@/composables/useCaptureModeLabel";
import { useCapturesStore } from "@/stores/captures";
import { useSessionStore } from "@/stores/session";
import { captureModeKey } from "@/utils/captureMode";
import type { CaptureEntry } from "@/types/Capture";
import type { SceneScreen, SceneState } from "@/types/Scene";

const { capture, compact = false } = defineProps<{
  capture: CaptureEntry;
  compact?: boolean;
}>();

const capturesStore = useCapturesStore();
const sessionStore = useSessionStore();
const captureModeLabel = useCaptureModeLabel();
const { t } = useI18n();

const isWatching = computed(() => sessionStore.capture?.id === capture.id);

const state = computed<SceneState>(() => {
  if (sessionStore.openingCapture === capture.id) {
    return "rising";
  }
  if (isWatching.value) {
    return "live";
  }
  return capture.isPlugged ? "dawn" : "night";
});

const screens = computed<SceneScreen[]>(() => {
  const size = capture.mode?.resolution ?? { width: 16, height: 9 };
  return [{ id: capture.id, name: "", ratio: size.width / size.height, canStream: true }];
});

const modeOptions = computed(() =>
  capture.modes.map(mode => ({ value: captureModeKey(mode), label: captureModeLabel(mode) }))
);
const isLocked = computed(() => sessionStore.isBusy && !isWatching.value);

// Watching this box: it opens again in the chosen mode
async function chooseMode(key: string) {
  const mode = capture.modes.find(item => captureModeKey(item) === key);
  if (mode && (await capturesStore.chooseMode(capture, mode)) && isWatching.value) {
    await sessionStore.watchCapture(capture);
  }
}

function watchCapture() {
  void sessionStore.watchCapture(capture);
}

function removeCapture() {
  void capturesStore.remove(capture);
}
</script>

<template>
  <source-tile
    :can-watch="capture.isPlugged && capture.mode !== null"
    :compact="compact"
    :name="capture.name"
    :screens="screens"
    :selected="capture.id"
    :state="state"
    :state-label="t(`captures.state.${state}`)"
    :watch-label="t('hosts.watch')"
    @removed="removeCapture()"
    @watched="watchCapture()">
    <template #display>
      <h-select
        v-if="modeOptions.length > 1"
        :aria-label="t('captures.mode')"
        class="capture-tile-mode"
        :disabled="isLocked"
        :options="modeOptions"
        size="small"
        :value="capture.mode ? captureModeKey(capture.mode) : null"
        @update:value="chooseMode($event)" />
      <span v-else-if="capture.mode">{{ captureModeLabel(capture.mode) }}</span>
      <span v-else>{{ t("captures.plugAgain") }}</span>
    </template>
    <slot />
  </source-tile>
</template>

<style lang="scss" scoped>
.capture-tile-mode {
  width: 260px;
  max-width: 100%;
}
</style>
