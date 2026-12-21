import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { clientCore } from "@/utils/clientCore";
import type { AppInfo } from "@/types/App";

export const useAppStore = defineStore("app", () => {
  const info = ref<AppInfo>();

  const isHost = computed(() => info.value?.mode === "host");

  const hasBackdrop = computed(() => info.value?.hasBackdrop === true);
  const hasTitleBar = computed(() => info.value?.hasTitleBar !== false);

  /** Called once, before the router: returns the mode, which decides the pages */
  async function init() {
    info.value = await clientCore.appInfo();
    return info.value.mode;
  }

  return { info, isHost, hasBackdrop, hasTitleBar, init };
});
