import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { useAppStore } from "@/stores/app";
import { pixelRate } from "@/utils/videoFormat";
import type { VideoFormat, WindowMode } from "@/types/Video";

// Réglages du flux demandés au serveur. Gardés en mémoire pour l'instant : l'enregistrement
// arrivera avec la connexion (étape 2)
export const useStreamStore = defineStore("stream", () => {
  const appStore = useAppStore();

  const format = ref<VideoFormat>();
  const windowMode = ref<WindowMode>("borderless");

  const exceedsDecoder = computed(() => {
    const capabilities = appStore.info?.capabilities;
    if (format.value && capabilities) {
      return (
        pixelRate(format.value.resolution, format.value.fps) > capabilities.maxPixelRate ||
        format.value.fps > capabilities.maxFps
      );
    }
    return false;
  });

  function resetFormat() {
    if (appStore.info) {
      format.value = structuredClone(appStore.info.defaultFormat);
    }
  }

  return { format, windowMode, exceedsDecoder, resetFormat };
});
