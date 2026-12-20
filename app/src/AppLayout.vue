<script setup lang="ts">
import { computed, h, onMounted, watch, type Component } from "vue";
import { RouterView, useRoute, useRouter } from "vue-router";
import { useMessage, type MenuOption } from "naive-ui";
import { IconDeviceDesktop, IconLogs, IconScreenShare, IconSettings } from "@tabler/icons-vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HFlex from "@/components/c/hFlex.vue";
import HIcon from "@/components/c/hIcon.vue";
import HLayout from "@/components/c/hLayout.vue";
import HLayoutContent from "@/components/c/hLayoutContent.vue";
import HLayoutSider from "@/components/c/hLayoutSider.vue";
import HMenu from "@/components/c/hMenu.vue";
import HText from "@/components/c/hText.vue";
import HostPinDialog from "@/components/HostPinDialog.vue";
import PinDialog from "@/components/PinDialog.vue";
import logo from "@/assets/logo.svg";
import { registerMessageApi } from "@/composables/useAppMessage";
import { useAppStore } from "@/stores/app";
import { useHostingStore } from "@/stores/hosting";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import { useStreamStore } from "@/stores/stream";
import { useUpdateStore } from "@/stores/update";

registerMessageApi(useMessage());

const appStore = useAppStore();
const updateStore = useUpdateStore();
const sessionStore = useSessionStore();
const route = useRoute();
const router = useRouter();
const { t } = useI18n();

const menuOptions = computed<MenuOption[]>(() => [
  appStore.isHost
    ? { key: "status", label: t("nav.status"), icon: renderIcon(IconScreenShare) }
    : { key: "hosts", label: t("nav.hosts"), icon: renderIcon(IconDeviceDesktop) },
  { key: "settings", label: t("nav.settings"), icon: renderIcon(IconSettings) },
  { key: "logs", label: t("nav.logs"), icon: renderIcon(IconLogs) },
]);

// The watched host's ready version first: its button is beside the stream
const updateShortcut = computed(() => {
  const hostState = sessionStore.hostUpdate?.state;
  if (hostState?.state === "ready") {
    return { page: "hosts", label: t("update.host.readyShort", { version: hostState.version }) };
  }
  if (updateStore.readyVersion) {
    return {
      page: "settings",
      label: t("update.readyShort", { version: updateStore.readyVersion }),
    };
  }
  return undefined;
});

// The page where the wait for the restarting host is shown
watch(
  () => sessionStore.reconnecting,
  reconnecting => {
    if (reconnecting) {
      navigate("hosts");
    }
  }
);

// Empty until the router has resolved the first page
const title = computed(() => (route.meta.title ? t(route.meta.title) : ""));

function renderIcon(icon: Component) {
  return () => h(HIcon, null, { default: () => h(icon, { stroke: 1.75 }) });
}

function navigate(name: string) {
  router.push({ name });
}

// Each mode loads only its own stores: the other mode's commands do not answer
function startMode() {
  if (appStore.isHost) {
    return [useHostingStore().listen()];
  }
  return [
    useStreamStore().load(),
    useStreamStore().listen(),
    useHostsStore().load(),
    useHostsStore().listen(),
    sessionStore.listen(),
  ];
}

onMounted(async () => {
  await Promise.all([...startMode(), updateStore.listen()]);
});
</script>

<template>
  <h-layout has-sider position="absolute">
    <h-layout-sider bordered :width="200">
      <h-flex align="center" class="layout-brand" :size="10" :wrap="false">
        <img alt="" class="layout-logo" :src="logo" />
        <h-text strong>Miroar</h-text>
      </h-flex>
      <h-menu :options="menuOptions" :value="String(route.name)" @update:value="navigate($event)" />
      <transition name="fade">
        <h-button
          v-if="updateShortcut"
          class="layout-update"
          secondary
          size="small"
          type="primary"
          @click="navigate(updateShortcut.page)">
          {{ updateShortcut.label }}
        </h-button>
      </transition>
    </h-layout-sider>
    <h-layout-content content-class="layout-content">
      <h1 class="layout-title">{{ title }}</h1>
      <router-view v-slot="{ Component: page }">
        <transition mode="out-in" name="fade">
          <component :is="page" />
        </transition>
      </router-view>
    </h-layout-content>
    <host-pin-dialog v-if="appStore.isHost" />
    <pin-dialog v-else />
  </h-layout>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.layout-brand {
  padding: variables.$panel-gap 16px;
}

.layout-logo {
  width: 28px;
  height: 28px;
}

.layout-update {
  margin: variables.$panel-gap 16px 0;
}

.layout-title {
  margin: 0 0 variables.$panel-gap;
  font-size: 22px;
  font-weight: 600;
}

:deep(.layout-content) {
  padding: 20px 24px;
}
</style>
