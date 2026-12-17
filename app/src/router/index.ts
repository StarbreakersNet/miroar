import { createRouter, createWebHashHistory, type RouteRecordRaw } from "vue-router";
import HostSettingsView from "@/views/HostSettingsView.vue";
import HostStatusView from "@/views/HostStatusView.vue";
import HostsView from "@/views/HostsView.vue";
import LogsView from "@/views/LogsView.vue";
import SettingsView from "@/views/SettingsView.vue";
import type { AppMode } from "@/types/App";

declare module "vue-router" {
  interface RouteMeta {
    /** Translation key of the title shown in the header */
    title: string;
  }
}

const CLIENT_ROUTES: RouteRecordRaw[] = [
  { path: "/", name: "hosts", component: HostsView, meta: { title: "nav.hosts" } },
  { path: "/reglages", name: "settings", component: SettingsView, meta: { title: "nav.settings" } },
];

const HOST_ROUTES: RouteRecordRaw[] = [
  { path: "/", name: "status", component: HostStatusView, meta: { title: "nav.status" } },
  {
    path: "/reglages",
    name: "settings",
    component: HostSettingsView,
    meta: { title: "nav.settings" },
  },
];

/** The pages of the app's mode; "settings" and "logs" exist in both */
export function createAppRouter(mode: AppMode) {
  const home = mode === "host" ? "status" : "hosts";
  // "hash" history: Tauri serves the pages without a server
  return createRouter({
    history: createWebHashHistory(),
    routes: [
      ...(mode === "host" ? HOST_ROUTES : CLIENT_ROUTES),
      { path: "/logs", name: "logs", component: LogsView, meta: { title: "nav.logs" } },
      { path: "/:rest(.*)*", redirect: { name: home } },
    ],
  });
}
