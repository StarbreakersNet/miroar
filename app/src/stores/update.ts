import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import type { UpdateInfo } from "@/types/Update";

// Le cœur Rust cherche les mises à jour seul (au démarrage, puis toutes les six heures)
export const useUpdateStore = defineStore("update", () => {
  const message = useAppMessage();
  const info = ref<UpdateInfo>();

  const readyVersion = computed(() =>
    info.value?.state === "ready" ? info.value.version : undefined
  );

  async function listen() {
    await clientCore.listenUpdates(next => {
      info.value = next;
    });
    info.value = await clientCore.updateInfo();
  }

  async function check() {
    info.value = await clientCore.checkUpdate();
  }

  async function install() {
    try {
      await clientCore.installUpdate();
    } catch (error) {
      const detail = isCommandError(error) ? error.message : String(error);
      message.error(i18n.global.t("errors.updateFailed", { detail }));
    }
  }

  return { info, readyVersion, listen, check, install };
});
