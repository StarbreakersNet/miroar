import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { releaseNotes as selectReleaseNotes } from "@/utils/changelog";
import { i18n } from "@/utils/locale";
import french from "@root/CHANGELOG.fr.md?raw";
import english from "@root/CHANGELOG.md?raw";
import type { UpdateChannel, UpdateInfo } from "@/types/Update";

// The Rust core looks for updates on its own (at startup, then every six hours)
export const useUpdateStore = defineStore("update", () => {
  const message = useAppMessage();
  const info = ref<UpdateInfo>();

  const readyVersion = computed(() =>
    info.value?.state === "ready" ? info.value.version : undefined
  );
  const releaseNotes = computed(() =>
    info.value
      ? selectReleaseNotes(info.value, { en: english, fr: french }, i18n.global.locale.value)
      : undefined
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

  async function setChannel(channel: UpdateChannel) {
    try {
      info.value = await clientCore.setUpdateChannel(channel);
    } catch (error) {
      showError(error);
    }
  }

  async function goBack() {
    try {
      await clientCore.goBack();
    } catch (error) {
      showError(error);
    }
  }

  async function install() {
    try {
      await clientCore.installUpdate();
    } catch (error) {
      showError(error);
    }
  }

  function showError(error: unknown) {
    const detail = isCommandError(error) ? error.message : String(error);
    const isExpected = isCommandError(error) && ["hostBusy", "saveFailed"].includes(error.kind);
    message.error(i18n.global.t(`errors.${isExpected ? error.kind : "updateFailed"}`, { detail }));
  }

  return { info, readyVersion, releaseNotes, listen, check, setChannel, goBack, install };
});
