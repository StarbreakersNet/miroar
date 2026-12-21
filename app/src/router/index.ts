import { createRouter, createWebHashHistory, type RouteRecordRaw } from "vue-router";
import ControlSection from "@/components/settings/ControlSection.vue";
import GeneralSection from "@/components/settings/GeneralSection.vue";
import HostBroadcastSection from "@/components/settings/HostBroadcastSection.vue";
import HostGeneralSection from "@/components/settings/HostGeneralSection.vue";
import HostNetworkSection from "@/components/settings/HostNetworkSection.vue";
import StreamSection from "@/components/settings/StreamSection.vue";
import WindowSection from "@/components/settings/WindowSection.vue";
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
    /** Settings read when a stream starts: the running one keeps the old values */
    appliesNextTime?: boolean;
    /** The page takes the window's height and never scrolls: only a list inside it does */
    fillsPage?: boolean;
  }
}

const CLIENT_ROUTES: RouteRecordRaw[] = [
  { path: "/", name: "hosts", component: HostsView, meta: { title: "nav.hosts" } },
  {
    path: "/reglages",
    component: SettingsView,
    redirect: { name: "settings-stream" },
    children: [
      {
        path: "flux",
        name: "settings-stream",
        component: StreamSection,
        meta: { title: "nav.stream", appliesNextTime: true },
      },
      {
        path: "fenetre",
        name: "settings-window",
        component: WindowSection,
        meta: { title: "nav.window", appliesNextTime: true },
      },
      {
        path: "controle",
        name: "settings-control",
        component: ControlSection,
        meta: { title: "nav.control", appliesNextTime: true },
      },
      {
        path: "general",
        name: "settings-general",
        component: GeneralSection,
        meta: { title: "nav.general" },
      },
    ],
  },
];

const HOST_ROUTES: RouteRecordRaw[] = [
  { path: "/", name: "status", component: HostStatusView, meta: { title: "nav.status" } },
  {
    path: "/reglages",
    component: HostSettingsView,
    redirect: { name: "settings-broadcast" },
    children: [
      {
        path: "diffusion",
        name: "settings-broadcast",
        component: HostBroadcastSection,
        meta: { title: "nav.broadcast" },
      },
      {
        path: "reseau",
        name: "settings-network",
        component: HostNetworkSection,
        meta: { title: "nav.network" },
      },
      {
        path: "general",
        name: "settings-general",
        component: HostGeneralSection,
        meta: { title: "nav.general" },
      },
    ],
  },
];

/** The pages of the app's mode; "settings-general" and "logs" exist in both */
export function createAppRouter(mode: AppMode) {
  const home = mode === "host" ? "status" : "hosts";
  // "hash" history: Tauri serves the pages without a server
  return createRouter({
    history: createWebHashHistory(),
    routes: [
      ...(mode === "host" ? HOST_ROUTES : CLIENT_ROUTES),
      {
        path: "/logs",
        name: "logs",
        component: LogsView,
        meta: { title: "nav.logs", fillsPage: true },
      },
      { path: "/:rest(.*)*", redirect: { name: home } },
    ],
  });
}
