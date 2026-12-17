import { defineStore } from "pinia";
import { ref } from "vue";
import { clientCore } from "@/utils/clientCore";
import type { AppInfo } from "@/types/App";

export const useAppStore = defineStore("app", () => {
  const info = ref<AppInfo>();

  async function init() {
    info.value = await clientCore.appInfo();
  }

  return { info, init };
});
