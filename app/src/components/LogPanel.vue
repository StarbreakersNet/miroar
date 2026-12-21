<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from "vue";
import { IconCopy, IconHistory, IconSearch } from "@tabler/icons-vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HEmpty from "@/components/c/hEmpty.vue";
import HFlex from "@/components/c/hFlex.vue";
import HIcon from "@/components/c/hIcon.vue";
import HInput from "@/components/c/hInput.vue";
import HSwitch from "@/components/c/hSwitch.vue";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import HVirtualList from "@/components/c/hVirtualList.vue";
import { useCopy } from "@/composables/useCopy";
import { useLoader } from "@/composables/useLoader";
import { useAppStore } from "@/stores/app";
import { useLogsStore } from "@/stores/logs";
import { useSessionStore } from "@/stores/session";
import { countByLevel, filterLogEntries, LOG_LEVELS, logEntryText } from "@/utils/logs";
import type { LogEntry, LogLevel, LogSide } from "@/types/Log";
import type { HVirtualListInst } from "@/types/components/c/hVirtualList";

const { side } = defineProps<{ side: LogSide }>();

const POLL_MS = 1000;
const ROW_HEIGHT = 22;
const LEVEL_TYPES: Record<LogLevel, "error" | "warning" | "info" | "default"> = {
  error: "error",
  warn: "warning",
  info: "info",
  debug: "default",
  trace: "default",
};

const logsStore = useLogsStore();
const appStore = useAppStore();
const sessionStore = useSessionStore();
const { copy } = useCopy();
const { t } = useI18n();
const loadingOlder = useLoader();

const isFollowing = ref(true);
const search = ref("");
const levels = ref<LogLevel[]>([...LOG_LEVELS]);
const listRef = useTemplateRef<HVirtualListInst>("listRef");

const tab = computed(() => logsStore.tabs[side]);
// This app's own logs: the client's in client mode, the host's in host mode
const isOwn = computed(() => side === (appStore.info?.mode ?? "client"));
const canRead = computed(() => isOwn.value || sessionStore.connected !== undefined);
const visibleEntries = computed(() =>
  filterLogEntries(tab.value.entries, levels.value, search.value)
);
const items = computed(() => visibleEntries.value.map((entry, index) => ({ key: index, entry })));
const levelCounts = computed(() => countByLevel(tab.value.entries));
const isFiltered = computed(() => !!search.value.trim() || levels.value.length < LOG_LEVELS.length);
const source = computed(() =>
  isOwn.value
    ? (appStore.info?.logDir ?? "")
    : (sessionStore.connected?.serverName ?? t("logs.hostOffline"))
);
const emptyText = computed(() => {
  if (!canRead.value && !tab.value.entries.length) {
    return t("logs.hostNotConnected");
  }
  if (tab.value.error && !tab.value.entries.length) {
    return t(`logs.errors.${tab.value.error === "hostLogsUnavailable" ? "host" : "read"}`);
  }
  return tab.value.entries.length ? t("logs.noMatch") : t("logs.empty");
});

let pollTimer: ReturnType<typeof setInterval> | undefined;
let isPolling = false;

function toggleLevel(level: LogLevel, isChecked: boolean) {
  levels.value = isChecked
    ? LOG_LEVELS.filter(item => item === level || levels.value.includes(item))
    : levels.value.filter(item => item !== level);
}

async function scrollToEnd() {
  if (isFollowing.value) {
    await nextTick();
    listRef.value?.scrollToBottom();
  }
}

async function refresh() {
  if (canRead.value && !isPolling) {
    isPolling = true;
    try {
      if (await logsStore.poll(side)) {
        await scrollToEnd();
      }
    } finally {
      isPolling = false;
    }
  }
}

async function loadOlder() {
  isFollowing.value = false;
  await loadingOlder.run(() => logsStore.loadOlder(side));
}

function copyVisible() {
  void copy(visibleEntries.value.map(logEntryText).join("\n"), "logs.copied");
}

function levelLabel(entry: LogEntry) {
  return entry.level.toUpperCase();
}

watch(
  () => sessionStore.connected?.address,
  (address, previous) => {
    if (!isOwn.value && address && address !== previous) {
      logsStore.reset("host");
      void refresh();
    }
  }
);

watch([levels, search], scrollToEnd, { deep: true });

watch(isFollowing, scrollToEnd);

onMounted(() => {
  void refresh();
  pollTimer = setInterval(refresh, POLL_MS);
});

onBeforeUnmount(() => clearInterval(pollTimer));
</script>

<template>
  <div class="log-panel">
    <h-flex align="center" justify="space-between" :size="12">
      <h-flex align="center" :size="6">
        <h-tag
          v-for="level in LOG_LEVELS"
          :key="level"
          checkable
          :checked="levels.includes(level)"
          class="log-level"
          :type="LEVEL_TYPES[level]"
          @update:checked="toggleLevel(level, $event)">
          {{ t(`logs.level.${level}`) }}
          <span class="log-level-count">{{ levelCounts[level] }}</span>
        </h-tag>
      </h-flex>
      <h-flex align="center" :size="12">
        <h-flex align="center" :size="6">
          <h-switch v-model:value="isFollowing" size="small" />
          <h-text depth="3">{{ t("logs.follow") }}</h-text>
        </h-flex>
        <h-input
          v-model:value="search"
          class="log-search"
          clearable
          :placeholder="t('logs.search')"
          size="small">
          <template #prefix>
            <h-icon :component="IconSearch" />
          </template>
        </h-input>
      </h-flex>
    </h-flex>

    <div class="log-frame">
      <transition mode="out-in" name="fade">
        <h-empty v-if="tab.isLoaded && !items.length" class="log-empty" :description="emptyText" />
        <h-virtual-list
          v-else
          ref="listRef"
          class="log-list"
          :item-size="ROW_HEIGHT"
          :items="items">
          <template #default="{ item }">
            <div class="log-row" :title="item.entry.message">
              <span class="log-time">{{ item.entry.time }}</span>
              <h-text class="log-level-name" :type="LEVEL_TYPES[item.entry.level as LogLevel]">
                {{ levelLabel(item.entry) }}
              </h-text>
              <span class="log-target">{{ item.entry.target }}</span>
              <span class="log-message">{{ item.entry.message }}</span>
            </div>
          </template>
        </h-virtual-list>
      </transition>
    </div>

    <h-flex align="center" justify="space-between" :size="12" :wrap="false">
      <h-flex align="center" :size="12" :wrap="false">
        <h-button
          :disabled="!tab.older"
          :loading="loadingOlder.loading"
          size="small"
          @click="loadOlder()">
          <template #icon>
            <h-icon :component="IconHistory" />
          </template>
          {{ t("logs.loadOlder") }}
        </h-button>
        <h-text class="log-source" depth="3">{{ source }}</h-text>
      </h-flex>
      <h-flex align="center" :size="8" :wrap="false">
        <h-text class="log-count" depth="3">
          {{
            isFiltered
              ? t("logs.lineCountFiltered", { n: items.length, total: tab.entries.length })
              : t("logs.lineCount", { n: tab.entries.length }, tab.entries.length)
          }}
        </h-text>
        <h-button :disabled="!items.length" size="small" @click="copyVisible()">
          <template #icon>
            <h-icon :component="IconCopy" />
          </template>
          {{ t("logs.copyVisible") }}
        </h-button>
      </h-flex>
    </h-flex>
  </div>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.log-panel {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
}

.log-level {
  font-variant-numeric: tabular-nums;
}

.log-level-count {
  margin-left: 6px;
  opacity: 0.65;
}

.log-search {
  width: 220px;
}

.log-frame {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  border: 1px solid var(--mr-border);
  border-radius: 6px;
}

.log-list {
  height: 100%;
}

.log-empty {
  padding-top: 64px;
}

.log-row {
  display: flex;
  gap: 10px;
  height: 22px;
  padding: 0 10px;
  font-family: variables.$font-mono;
  font-size: 12px;
  line-height: 22px;
  white-space: nowrap;
}

.log-time {
  flex: none;
  color: var(--mr-text-3);
  font-variant-numeric: tabular-nums;
}

.log-level-name {
  flex: none;
  width: 5ch;
  font-family: inherit;
  font-size: inherit;
}

.log-target {
  flex: none;
  width: 10ch;
  overflow: hidden;
  color: var(--mr-text-2);
  text-overflow: ellipsis;
}

.log-message {
  overflow: hidden;
  text-overflow: ellipsis;
}

.log-source {
  overflow: hidden;
  font-size: variables.$font-size-help;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.log-count {
  font-size: variables.$font-size-help;
  white-space: nowrap;
}
</style>
