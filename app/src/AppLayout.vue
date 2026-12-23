<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from "vue";
import { RouterView, useRoute, useRouter } from "vue-router";
import { useMessage, type GlobalThemeOverrides } from "naive-ui";
import { IconCheck } from "@tabler/icons-vue";
import { useI18n } from "vue-i18n";
import HIcon from "@/components/c/hIcon.vue";
import HLayout from "@/components/c/hLayout.vue";
import HLayoutContent from "@/components/c/hLayoutContent.vue";
import HLayoutSider from "@/components/c/hLayoutSider.vue";
import HostPinDialog from "@/components/HostPinDialog.vue";
import PinDialog from "@/components/PinDialog.vue";
import SideMenu from "@/components/SideMenu.vue";
import { registerMessageApi } from "@/composables/useAppMessage";
import { useMediaQuery } from "@/composables/useMediaQuery";
import { useAppStore } from "@/stores/app";
import { useHostingStore } from "@/stores/hosting";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import { useStreamStore } from "@/stores/stream";
import { useUpdateStore } from "@/stores/update";
import type { HLayoutContentInst } from "@/types/components/c/hLayoutContent";

registerMessageApi(useMessage());

const SIDER_WIDTH = 200;
const SIDER_COLLAPSED_WIDTH = 64;
// Room for the window's three buttons above the icons
const SIDER_BUTTONS_WIDTH = 80;
const SAVED_MS = 1600;

const appStore = useAppStore();
const sessionStore = useSessionStore();
const streamStore = useStreamStore();
const route = useRoute();
const router = useRouter();
const { t } = useI18n();
const isNarrow = useMediaQuery("(max-width: 859px)");

const contentRef = useTemplateRef<HLayoutContentInst>("contentRef");
const showSaved = ref(false);

let savedTimer: ReturnType<typeof setTimeout> | undefined;

const collapsedWidth = computed(() =>
  appStore.hasTitleBar ? SIDER_COLLAPSED_WIDTH : SIDER_BUTTONS_WIDTH
);

const layoutTheme = computed<GlobalThemeOverrides["Layout"]>(() =>
  appStore.hasBackdrop ? { color: "transparent", siderColor: "transparent" } : undefined
);

// Empty until the router has resolved the first page
const title = computed(() => (route.meta.title ? t(route.meta.title) : ""));

// The page where the wait for the restarting host is shown
watch(
  () => sessionStore.reconnecting,
  reconnecting => {
    if (reconnecting) {
      router.push({ name: "hosts" });
    }
  }
);

watch(
  () => sessionStore.settingsAskedAt,
  () => {
    if (!route.path.startsWith("/reglages")) {
      router.push({ name: "settings-stream" });
    }
  }
);

watch(
  () => route.name,
  () => contentRef.value?.scrollToTop()
);

watch(
  () => streamStore.savedAt,
  () => {
    clearTimeout(savedTimer);
    showSaved.value = true;
    savedTimer = setTimeout(() => {
      showSaved.value = false;
    }, SAVED_MS);
  }
);

// Each mode loads only its own stores: the other mode's commands do not answer
function startMode() {
  if (appStore.isHost) {
    return [useHostingStore().listen()];
  }
  return [
    streamStore.load(),
    streamStore.listen(),
    useHostsStore().load(),
    useHostsStore().listen(),
    sessionStore.listen(),
  ];
}

onMounted(async () => {
  await Promise.all([...startMode(), useUpdateStore().listen()]);
});

onBeforeUnmount(() => clearTimeout(savedTimer));
</script>

<template>
  <h-layout
    content-class="layout-root"
    has-sider
    :native-scrollbar="false"
    position="absolute"
    :theme-overrides="layoutTheme">
    <h-layout-sider
      bordered
      collapse-mode="width"
      :collapsed="isNarrow"
      :collapsed-width="collapsedWidth"
      content-class="layout-sider-content"
      :native-scrollbar="false"
      :theme-overrides="layoutTheme"
      :width="SIDER_WIDTH">
      <side-menu :collapsed="isNarrow" :collapsed-width="collapsedWidth" />
    </h-layout-sider>
    <div class="layout-main" :class="{ 'layout-main--bare': !appStore.hasTitleBar }">
      <div v-if="!appStore.hasTitleBar" class="layout-grip" data-tauri-drag-region />
      <h-layout-content
        ref="contentRef"
        class="layout-scroll"
        :class="{ 'layout-scroll--filled': route.meta.fillsPage }"
        content-class="layout-content"
        :native-scrollbar="false">
        <div class="layout-page">
          <div class="layout-head">
            <h1 class="layout-title">{{ title }}</h1>
            <transition name="fade">
              <span v-if="showSaved" class="layout-saved" role="status">
                <h-icon><icon-check /></h-icon>
                {{ t("common.saved") }}
              </span>
            </transition>
          </div>
          <router-view v-slot="{ Component: page }">
            <transition mode="out-in" name="page">
              <component :is="page" />
            </transition>
          </router-view>
        </div>
      </h-layout-content>
    </div>
    <host-pin-dialog v-if="appStore.isHost" />
    <pin-dialog v-else />
  </h-layout>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.layout-main {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
  background: var(--mr-bg);
}

.layout-grip {
  flex: none;
  height: variables.$title-bar-height;
}

.layout-scroll {
  flex: 1;
  min-height: 0;
}

.layout-page {
  display: flex;
  flex: 1 0 auto;
  flex-direction: column;
  width: 100%;
  max-width: variables.$page-max-width;
  margin: 0 auto;
}

.layout-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
}

.layout-title {
  margin: 0 0 variables.$panel-gap;
  font-size: 22px;
  font-weight: 600;
}

.layout-saved {
  display: inline-flex;
  gap: 5px;
  align-items: center;
  font-size: variables.$font-size-help;
  color: var(--mr-ready);
}

:deep(.layout-root) {
  height: 100%;
}

// At least the window's height: a page or the menu can pin something at its bottom
:deep(.layout-sider-content),
:deep(.layout-content) {
  display: flex;
  flex-direction: column;
  min-height: 100%;
}

:deep(.layout-content) {
  padding: variables.$page-padding 24px;
}

// The page itself never scrolls: only what it holds does
.layout-scroll--filled {
  :deep(.layout-content) {
    height: 100%;
  }

  .layout-page {
    flex: 1;
    min-height: 0;
  }
}

.layout-main--bare :deep(.layout-content) {
  padding-top: 0;
}
</style>
