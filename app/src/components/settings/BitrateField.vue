<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HInputNumber from "@/components/c/hInputNumber.vue";
import HSlider from "@/components/c/hSlider.vue";
import { BITRATE_MAX_MBPS, BITRATE_MIN_MBPS } from "@/models/VideoPreset";

const kbps = defineModel<number>({ required: true });

const STEP_MBPS = 10;

const { t } = useI18n();

const mbps = computed({
  get: () => kbps.value / 1000,
  set: (value: number | null) => {
    if (value !== null) {
      kbps.value = Math.round(value * 1000);
    }
  },
});
</script>

<template>
  <div class="bitrate-field">
    <h-slider
      v-model:value="mbps"
      :aria-label="t('settings.bitrate')"
      :max="BITRATE_MAX_MBPS"
      :min="BITRATE_MIN_MBPS"
      :step="STEP_MBPS"
      :tooltip="false" />
    <h-input-number
      v-model:value="mbps"
      class="bitrate-field-number"
      :max="BITRATE_MAX_MBPS"
      :min="BITRATE_MIN_MBPS"
      :show-button="false">
      <template #suffix>Mbit/s</template>
    </h-input-number>
  </div>
</template>

<style lang="scss" scoped>
.bitrate-field {
  display: flex;
  gap: 16px;
  align-items: center;
  width: 340px;
  max-width: 100%;
}

.bitrate-field-number {
  flex: none;
  width: 124px;
}
</style>
