<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { IconPlayerStopFilled } from "@tabler/icons-vue";
import HButton from "@/components/c/hButton.vue";
import HIcon from "@/components/c/hIcon.vue";
import HostScene from "@/components/scene/HostScene.vue";
import type { SceneScreen } from "@/types/Scene";

const {
  name,
  detail,
  collapsed = false,
  canStop = false,
} = defineProps<{
  /** Who is watched, or who watches */
  name: string;
  detail: string;
  /** Only the picture, in the narrow side menu */
  collapsed?: boolean;
  canStop?: boolean;
}>();

const emit = defineEmits<{ opened: []; stopped: [] }>();

const SCREENS: SceneScreen[] = [{ id: "stream", name: "", ratio: 16 / 9, canStream: true }];

const { t } = useI18n();

const label = computed(() => `${name}, ${detail}`);
</script>

<template>
  <div class="stream-mini" :class="{ 'stream-mini--collapsed': collapsed }">
    <button
      :aria-label="label"
      class="stream-mini-open"
      :title="collapsed ? label : undefined"
      type="button"
      @click="emit('opened')">
      <span class="stream-mini-scene">
        <host-scene :screens="SCREENS" selected="stream" state="live" />
      </span>
      <span v-if="!collapsed" class="stream-mini-text">
        <strong>{{ name }}</strong>
        <span>{{ detail }}</span>
      </span>
    </button>
    <h-button
      v-if="canStop && !collapsed"
      :aria-label="t('session.stop')"
      circle
      quaternary
      size="small"
      :title="t('session.stop')"
      @click="emit('stopped')">
      <template #icon>
        <h-icon><icon-player-stop-filled /></h-icon>
      </template>
    </h-button>
  </div>
</template>

<style lang="scss" scoped>
.stream-mini {
  display: flex;
  align-items: center;
  padding: 6px;
  background: var(--mr-elevated);
  border: 1px solid var(--mr-border);
  border-radius: 12px;
}

.stream-mini-open {
  display: flex;
  flex: 1;
  gap: 10px;
  align-items: center;
  min-width: 0;
  padding: 0;
  font: inherit;
  color: inherit;
  text-align: left;
  cursor: pointer;
  background: none;
  border: 0;
  border-radius: 8px;
}

.stream-mini-scene {
  position: relative;
  flex: none;
  width: 46px;
  height: 36px;
  overflow: hidden;
  border-radius: 7px;
}

.stream-mini-text {
  display: grid;
  min-width: 0;
  font-size: 12px;
  line-height: 1.35;
  color: var(--mr-text-2);
  font-variant-numeric: tabular-nums;

  strong {
    overflow: hidden;
    font-size: 13px;
    font-weight: 600;
    color: var(--mr-text);
    text-overflow: ellipsis;
  }
}

.stream-mini-text > * {
  white-space: nowrap;
}

.stream-mini--collapsed {
  padding: 4px;

  .stream-mini-scene {
    width: 100%;
  }
}
</style>
