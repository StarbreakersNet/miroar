import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "@/App.vue";
import { createAppRouter } from "@/router";
import { useAppStore } from "@/stores/app";
import { i18n } from "@/utils/locale";
import "@/assets/tokens.css";
import "@/assets/main.scss";

async function start() {
  // yarn dev:mock (client) or dev:mock-host: fake Rust core, to run the front end alone in a browser
  if (import.meta.env.MODE.startsWith("mock")) {
    const { installTauriMock } = await import("@/mocks/tauri");
    installTauriMock(import.meta.env.MODE === "mock-host" ? "host" : "client");
  }
  // The pages depend on the mode: the app information comes before the router
  const pinia = createPinia();
  const app = createApp(App).use(pinia).use(i18n);
  const mode = await useAppStore(pinia).init();
  app.use(createAppRouter(mode)).mount("#app");
}

void start();
