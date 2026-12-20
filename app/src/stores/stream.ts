import { defineStore } from "pinia";
import { computed, ref, toRaw, watch } from "vue";
import { useAppStore } from "@/stores/app";
import { clientCore } from "@/utils/clientCore";
import { pixelRate } from "@/utils/videoFormat";
import type { NetworkInterface } from "@/types/Network";
import type { StreamSettings } from "@/types/Video";

const SAVE_DELAY_MS = 400;

// Stream settings, saved by the Rust core with the known hosts
export const useStreamStore = defineStore("stream", () => {
  const appStore = useAppStore();

  const settings = ref<StreamSettings>();
  const networkInterfaces = ref<NetworkInterface[]>([]);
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

  function resetAll() {
    if (appStore.info) {
      settings.value = structuredClone(toRaw(appStore.info.defaultSettings));
    }
  }

  function scheduleSave(value: StreamSettings) {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => void clientCore.saveStreamSettings(value), SAVE_DELAY_MS);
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
    networkInterfaces,
    exceedsDecoder,
    load,
    listen,
    loadNetworkInterfaces,
    resetFormat,
    resetAll,
  };
});
