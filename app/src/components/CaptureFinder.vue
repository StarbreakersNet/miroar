<script setup lang="ts">
import { ref } from "vue";
import { useI18n } from "vue-i18n";
import FinderRow from "@/components/FinderRow.vue";
import FinderSection from "@/components/FinderSection.vue";
import { useCaptureModeLabel } from "@/composables/useCaptureModeLabel";
import { useCapturesStore } from "@/stores/captures";
import type { CaptureDevice } from "@/types/Capture";

const capturesStore = useCapturesStore();
const captureModeLabel = useCaptureModeLabel();
const { t } = useI18n();

const addingId = ref<string>();

function bestMode({ modes }: CaptureDevice) {
  return modes.length > 0
    ? t("captures.upTo", { mode: captureModeLabel(modes[0]) })
    : t("captures.noMode");
}

async function addCapture(device: CaptureDevice) {
  addingId.value = device.id;
  try {
    await capturesStore.add(device);
  } finally {
    addingId.value = undefined;
  }
}
</script>

<template>
  <finder-section
    :note="capturesStore.found.length === 0 ? t('captures.none') : t('captures.webcams')"
    show-note
    :title="t('captures.title')">
    <finder-row
      v-for="device in capturesStore.found"
      :key="device.id"
      :can-add="device.modes.length > 0"
      :loading="addingId === device.id"
      :name="device.name"
      :note="bestMode(device)"
      @added="addCapture(device)" />
  </finder-section>
</template>
