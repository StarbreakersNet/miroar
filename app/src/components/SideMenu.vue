<script setup lang="ts">
import {
  computed,
  h,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  useTemplateRef,
  watch,
  type Component,
} from "vue";
import { useRoute, useRouter } from "vue-router";
import type { MenuOption, MenuProps } from "naive-ui";
import {
  IconAppWindow,
  IconBroadcast,
  IconDeviceDesktop,
  IconDownload,
  IconLogs,
  IconMovie,
  IconNetwork,
  IconPointer,
  IconScreenShare,
  IconSettings,
} from "@tabler/icons-vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HIcon from "@/components/c/hIcon.vue";
import HMenu from "@/components/c/hMenu.vue";
import HText from "@/components/c/hText.vue";
import StreamMini from "@/components/StreamMini.vue";
import logo from "@/assets/logo.svg";
import { useAppStore } from "@/stores/app";
import { useHostingStore } from "@/stores/hosting";
import { useSessionStore } from "@/stores/session";
import { useUpdateStore } from "@/stores/update";
import { formatFigure } from "@/utils/figure";
import { bitrateLabel } from "@/utils/videoFormat";

const { collapsed, collapsedWidth } = defineProps<{
  collapsed: boolean;
  collapsedWidth: number;
}>();

const ICON_SIZE = 20;

const appStore = useAppStore();
const updateStore = useUpdateStore();
const sessionStore = useSessionStore();
const route = useRoute();
const router = useRouter();
const { t, locale } = useI18n();

const menuRef = useTemplateRef<HTMLElement>("menuRef");
const pillTop = ref<number>();

let resizeObserver: ResizeObserver | undefined;

const home = computed(() => (appStore.isHost ? "status" : "hosts"));

const clientSections = computed<MenuOption[]>(() => [
  { key: "settings-stream", label: t("nav.stream"), icon: renderIcon(IconMovie) },
  { key: "settings-window", label: t("nav.window"), icon: renderIcon(IconAppWindow) },
  { key: "settings-control", label: t("nav.control"), icon: renderIcon(IconPointer) },
  { key: "settings-general", label: t("nav.general"), icon: renderIcon(IconSettings) },
]);

const hostSections = computed<MenuOption[]>(() => [
  { key: "settings-broadcast", label: t("nav.broadcast"), icon: renderIcon(IconBroadcast) },
  { key: "settings-network", label: t("nav.network"), icon: renderIcon(IconNetwork) },
  { key: "settings-general", label: t("nav.general"), icon: renderIcon(IconSettings) },
]);

const menuOptions = computed<MenuOption[]>(() => [
  appStore.isHost
    ? { key: "status", label: t("nav.status"), icon: renderIcon(IconScreenShare) }
    : { key: "hosts", label: t("nav.hosts"), icon: renderIcon(IconDeviceDesktop) },
  { key: "logs", label: t("nav.logs"), icon: renderIcon(IconLogs) },
  {
    key: "settings",
    type: "group",
    label: t("nav.settings"),
    children: appStore.isHost ? hostSections.value : clientSections.value,
  },
]);

// The watched host's ready version first: its button is beside the stream
const updateShortcut = computed(() => {
  const hostState = sessionStore.hostUpdate?.state;
  if (hostState?.state === "ready") {
    return { page: "hosts", label: t("update.host.readyShort", { version: hostState.version }) };
  }
  if (updateStore.readyVersion) {
    return {
      page: "settings-general",
      label: t("update.readyShort", { version: updateStore.readyVersion }),
    };
  }
  return undefined;
});

const clientStream = computed(() => {
  const session = sessionStore.connected;
  const stats = sessionStore.stats;
  if (!session) {
    return undefined;
  }
  const latency = stats?.totalLatencyMs ?? null;
  return {
    name: session.serverName,
    detail:
      latency === null
        ? t("hosts.state.live")
        : `${formatFigure(latency, locale.value)} ms · ${t("settings.fpsValue", {
            fps: Math.round(stats?.fps ?? 0),
          })}`,
  };
});

// Each mode loads only its own stores
const hostStream = computed(() => {
  const session = useHostingStore().status?.session;
  return session
    ? {
        name: session.clientName,
        detail: session.format ? bitrateLabel(session.format.bitrateKbps) : t("hosts.state.live"),
      }
    : undefined;
});

// The home page already shows the stream in full
const mini = computed(() => {
  const stream = appStore.isHost ? hostStream.value : clientStream.value;
  return route.name === home.value ? undefined : stream;
});

// The gliding pill replaces the still background of the chosen entry
const menuTheme = computed<MenuProps["themeOverrides"]>(() => ({
  itemColorActive: "transparent",
  itemColorActiveHover: "transparent",
  itemColorActiveCollapsed: "transparent",
  groupTextColor: collapsed ? "transparent" : undefined,
}));

function renderIcon(icon: Component) {
  return () => h(HIcon, null, { default: () => h(icon, { stroke: 1.75 }) });
}

function navigate(name: string) {
  router.push({ name });
}

function stopWatching() {
  void sessionStore.disconnect();
}

async function movePill() {
  await nextTick();
  const item = menuRef.value?.querySelector<HTMLElement>(".n-menu-item-content--selected");
  if (item && menuRef.value) {
    pillTop.value = item.getBoundingClientRect().top - menuRef.value.getBoundingClientRect().top;
  }
}

watch(() => route.name, movePill, { flush: "post" });

onMounted(() => {
  // The entries move when the menu folds to its icons
  resizeObserver = new ResizeObserver(() => void movePill());
  resizeObserver.observe(menuRef.value!);
});

onBeforeUnmount(() => resizeObserver?.disconnect());
</script>

<template>
  <div
    class="side-menu"
    :class="{ 'side-menu--collapsed': collapsed, 'side-menu--bare': !appStore.hasTitleBar }">
    <div class="side-menu-brand" :data-tauri-drag-region="appStore.hasTitleBar ? undefined : ''">
      <img alt="" class="side-menu-logo" :src="logo" />
      <h-text v-if="!collapsed" strong>Miroar</h-text>
    </div>
    <div ref="menuRef" class="side-menu-entries">
      <span
        v-if="pillTop !== undefined"
        class="side-menu-pill"
        :style="{ transform: `translateY(${pillTop}px)` }" />
      <h-menu
        :collapsed="collapsed"
        :collapsed-icon-size="ICON_SIZE"
        :collapsed-width="collapsedWidth"
        :options="menuOptions"
        :theme-overrides="menuTheme"
        :value="String(route.name)"
        @update:value="navigate($event)" />
    </div>
    <transition name="fade">
      <h-button
        v-if="updateShortcut"
        :aria-label="updateShortcut.label"
        class="side-menu-update"
        :circle="collapsed"
        secondary
        :size="collapsed ? 'medium' : 'small'"
        :title="collapsed ? updateShortcut.label : undefined"
        type="primary"
        @click="navigate(updateShortcut.page)">
        <template v-if="collapsed" #icon>
          <h-icon><icon-download /></h-icon>
        </template>
        <template v-if="!collapsed" #default>{{ updateShortcut.label }}</template>
      </h-button>
    </transition>
    <transition name="side-menu-mini">
      <div v-if="mini" class="side-menu-mini">
        <stream-mini
          :can-stop="!appStore.isHost"
          :collapsed="collapsed"
          :detail="mini.detail"
          :name="mini.name"
          @opened="navigate(home)"
          @stopped="stopWatching()" />
      </div>
    </transition>
  </div>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.side-menu {
  display: flex;
  flex: 1 0 auto;
  flex-direction: column;
}

.side-menu-brand {
  display: flex;
  gap: 10px;
  align-items: center;
  padding: variables.$panel-gap 16px;
}

.side-menu--bare .side-menu-brand {
  padding-top: variables.$title-bar-height + variables.$panel-gap;
}

// The drag starts on the brand itself, never on what it holds
.side-menu-brand > * {
  pointer-events: none;
}

.side-menu-logo {
  width: 28px;
  height: 28px;
}

.side-menu-entries {
  position: relative;
}

.side-menu-pill {
  position: absolute;
  top: 0;
  right: 8px;
  left: 8px;
  height: 42px;
  background: color-mix(in srgb, var(--mr-primary) 16%, transparent);
  border-radius: 10px;
  transition: transform 0.38s cubic-bezier(0.22, 0.9, 0.3, 1);
}

.side-menu-update {
  margin: variables.$panel-gap 16px 0;
}

// The number of a beta takes two lines
.side-menu:not(.side-menu--collapsed) .side-menu-update {
  height: auto;
  min-height: 28px;
  padding-block: 5px;
  line-height: 1.35;
  white-space: normal;
}

.side-menu-mini {
  margin-top: auto;
  padding: variables.$panel-gap 8px 10px;
}

.side-menu--collapsed {
  .side-menu-brand {
    justify-content: center;
    padding-inline: 0;
  }

  .side-menu-update {
    align-self: center;
    margin-inline: 0;
  }

  // Icons only: a line keeps the settings apart from the pages
  :deep(.n-menu-item-group-title) {
    height: 1px;
    margin: 10px 16px;
    padding: 0 !important;
    overflow: hidden;
    background: var(--mr-border);
  }
}

.side-menu-mini-enter-active,
.side-menu-mini-leave-active {
  transition:
    opacity 0.25s ease,
    transform 0.35s cubic-bezier(0.22, 0.9, 0.3, 1);
}

.side-menu-mini-enter-from,
.side-menu-mini-leave-to {
  opacity: 0;
  transform: translateY(16px);
}

@media (prefers-reduced-motion: reduce) {
  .side-menu-pill,
  .side-menu-mini-enter-active,
  .side-menu-mini-leave-active {
    transition: none;
  }
}
</style>
