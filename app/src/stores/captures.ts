import { defineStore } from "pinia";
import { ref } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { clientCore } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import type { CaptureDevice, CaptureEntry, CaptureMode, Captures } from "@/types/Capture";

export const useCapturesStore = defineStore("captures", () => {
  const message = useAppMessage();
  const isSupported = ref(false);
  const captures = ref<CaptureEntry[]>([]);
  /** Plugged in and not added yet */
  const found = ref<CaptureDevice[]>([]);

  function apply(next: Captures) {
    isSupported.value = next.isSupported;
    captures.value = next.saved;
    found.value = next.found;
  }

  async function load() {
    apply(await clientCore.listCaptures());
  }

  async function listen() {
    await clientCore.listenCaptures(apply);
  }

  async function change(name: string, task: Promise<Captures>) {
    try {
      apply(await task);
      return true;
    } catch {
      message.error(i18n.global.t("errors.unknown", { address: name }));
      return false;
    }
  }

  function add(device: CaptureDevice) {
    return change(device.name, clientCore.addCapture(device.id));
  }

  function remove(capture: CaptureEntry) {
    return change(capture.name, clientCore.removeCapture(capture.id));
  }

  function chooseMode(capture: CaptureEntry, mode: CaptureMode) {
    return change(capture.name, clientCore.chooseCaptureMode(capture.id, mode));
  }

  return { isSupported, captures, found, load, listen, add, remove, chooseMode };
});
