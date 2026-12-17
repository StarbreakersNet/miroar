import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { useAppStore } from "@/stores/app";
import { clientCore } from "@/utils/clientCore";
import { pixelRate } from "@/utils/videoFormat";
import type { StreamSettings } from "@/types/Video";

const SAVE_DELAY_MS = 400;

// Réglages du flux, enregistrés par le cœur Rust avec les hôtes connus
export const useStreamStore = defineStore("stream", () => {
  const appStore = useAppStore();

  const settings = ref<StreamSettings>();
  let saveTimer: ReturnType<typeof setTimeout> | undefined;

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

  function resetFormat() {
    if (appStore.info && settings.value) {
      settings.value.format = structuredClone(appStore.info.defaultFormat);
    }
  }

  function scheduleSave(value: StreamSettings) {
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => void clientCore.saveStreamSettings(value), SAVE_DELAY_MS);
  }

  watch(
    settings,
    (value, previous) => {
      if (value && previous) {
        scheduleSave(value);
      }
    },
    { deep: true }
  );

  return { settings, exceedsDecoder, load, resetFormat };
});
