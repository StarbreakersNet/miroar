import { createPinia } from "pinia";
import { createApp } from "vue";
import App from "@/App.vue";
import { router } from "@/router";
import { i18n } from "@/utils/locale";
import "@/assets/tokens.css";
import "@/assets/main.scss";

async function start() {
  // yarn dev:mock: fake Rust core, to run the front end alone in a browser
  if (import.meta.env.MODE === "mock") {
    const { installTauriMock } = await import("@/mocks/tauri");
    installTauriMock();
  }
  createApp(App).use(createPinia()).use(i18n).use(router).mount("#app");
}

void start();
