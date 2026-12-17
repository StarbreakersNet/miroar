import { createRouter, createWebHashHistory } from "vue-router";
import HostsView from "@/views/HostsView.vue";
import LogsView from "@/views/LogsView.vue";
import SettingsView from "@/views/SettingsView.vue";

declare module "vue-router" {
  interface RouteMeta {
    /** Translation key of the title shown in the header */
    title: string;
  }
}

// "hash" history: Tauri serves the pages without a server
export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: "/", name: "hosts", component: HostsView, meta: { title: "nav.hosts" } },
    {
      path: "/reglages",
      name: "settings",
      component: SettingsView,
      meta: { title: "nav.settings" },
    },
    { path: "/logs", name: "logs", component: LogsView, meta: { title: "nav.logs" } },
    { path: "/:rest(.*)*", redirect: { name: "hosts" } },
  ],
});
