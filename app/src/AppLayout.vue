<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from "vue";
import { RouterView, useRoute, useRouter } from "vue-router";
import { useMessage } from "naive-ui";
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
  <h-layout has-sider position="absolute">
    <h-layout-sider
      bordered
      collapse-mode="width"
      :collapsed="isNarrow"
      :collapsed-width="SIDER_COLLAPSED_WIDTH"
      :width="SIDER_WIDTH">
      <side-menu :collapsed="isNarrow" :collapsed-width="SIDER_COLLAPSED_WIDTH" />
    </h-layout-sider>
    <h-layout-content ref="contentRef" content-class="layout-content">
      <div class="layout-page" :class="{ 'layout-page--filled': route.meta.fillsPage }">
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
    <host-pin-dialog v-if="appStore.isHost" />
    <pin-dialog v-else />
  </h-layout>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

// At least the window's height: a page can pin something at its bottom
.layout-page {
  display: flex;
  flex-direction: column;
  max-width: variables.$page-max-width;
  min-height: 100%;
  margin: 0 auto;
}

// The page itself never scrolls: only what it holds does
.layout-page--filled {
  height: 100%;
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

:deep(.layout-content) {
  padding: variables.$page-padding 24px;
}
</style>
