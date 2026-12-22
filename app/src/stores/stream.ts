import { defineStore } from "pinia";
import { computed, ref, toRaw, watch } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { useAppStore } from "@/stores/app";
import { baskulCommands, DEFAULT_BASKUL_PATH } from "@/utils/baskul";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import { pixelRate } from "@/utils/videoFormat";
import type { ActionEvent, ActionResult } from "@/types/Action";
import type { NetworkInterface } from "@/types/Network";
import type { StreamSettings } from "@/types/Video";

const SAVE_DELAY_MS = 400;

// Stream settings, saved by the Rust core with the known hosts
export const useStreamStore = defineStore("stream", () => {
  const appStore = useAppStore();
  const message = useAppMessage();

  const settings = ref<StreamSettings>();
  const networkInterfaces = ref<NetworkInterface[]>([]);
  /** Set by each save, for the window to say so */
  const savedAt = ref<number>();
  let saveTimer: ReturnType<typeof setTimeout> | undefined;
  // Settings changed by the stream window's menu, already saved by the core
  let isReceiving = false;

  const exceedsDecoder = computed(() => {
    const format = settings.value?.format;
    const capabilities = appStore.info?.capabilities;
    if (format && capabilities) {
      return (
        pixelRate(format.resolution, format.fps) > capabilities.maxPixelRate ||
        format.fps > capabilities.maxFps
      );
    }
    return false;
  });

  async function load() {
    settings.value = await clientCore.streamSettings();
  }

  async function listen() {
    await clientCore.listenStreamSettings(received => {
      clearTimeout(saveTimer);
      isReceiving = true;
      settings.value = received;
    });
  }

  async function loadNetworkInterfaces() {
    networkInterfaces.value = await clientCore.networkInterfaces();
  }

  // structuredClone refuses Vue's proxies
  function resetFormat() {
    if (appStore.info && settings.value) {
      settings.value.format = structuredClone(toRaw(appStore.info.defaultSettings.format));
    }
  }

  function resetDesktopTuning() {
    if (appStore.info && settings.value) {
      settings.value.window.desktopTuning = structuredClone(
        toRaw(appStore.info.defaultSettings.window.desktopTuning)
      );
    }
  }

  // The commands are the user's own, like the hosts: kept
  function resetAll() {
    if (appStore.info && settings.value) {
      settings.value = {
        ...structuredClone(toRaw(appStore.info.defaultSettings)),
        actions: settings.value.actions,
      };
    }
  }

  async function save(value: StreamSettings) {
    await clientCore.saveStreamSettings(value);
    savedAt.value = Date.now();
  }

  function scheduleSave(value: StreamSettings) {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => void save(value), SAVE_DELAY_MS);
  }

  // The command is read from the saved settings: the one being typed is saved first
  async function testAction(event: ActionEvent, address: string): Promise<ActionResult | null> {
    try {
      if (settings.value) {
        clearTimeout(saveTimer);
        await clientCore.saveStreamSettings(settings.value);
      }
      return await clientCore.testAction(event, address);
    } catch (error) {
      const key = isCommandError(error) ? `errors.${error.kind}` : "errors.unknown";
      message.error(i18n.global.t(key, { address }));
      return null;
    }
  }

  async function fillForBaskul() {
    const path = await clientCore.findBaskul();
    if (settings.value) {
      const commands = baskulCommands(path ?? DEFAULT_BASKUL_PATH);
      settings.value.actions = { ...settings.value.actions, ...commands };
    }
    if (!path) {
      message.warning(
        i18n.global.t("settings.actions.baskulNotFound", { path: DEFAULT_BASKUL_PATH })
      );
    }
  }

  watch(
    settings,
    (value, previous) => {
      if (isReceiving) {
        isReceiving = false;
      } else if (value && previous) {
        scheduleSave(value);
      }
    },
    { deep: true }
  );

  return {
    settings,
    savedAt,
    networkInterfaces,
    exceedsDecoder,
    load,
    listen,
    loadNetworkInterfaces,
    resetFormat,
    resetDesktopTuning,
    resetAll,
    testAction,
    fillForBaskul,
  };
});
