<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCollapse from "@/components/c/hCollapse.vue";
import HCollapseItem from "@/components/c/hCollapseItem.vue";
import HInputNumber from "@/components/c/hInputNumber.vue";
import SettingRow from "@/components/SettingRow.vue";
import { DESKTOP_TUNING_FIELDS, type DesktopTuningField } from "@/models/DesktopTuning";
import type { DesktopTuning } from "@/types/Video";

const tuning = defineModel<DesktopTuning>({ required: true });

const emit = defineEmits<{ resetAsked: [] }>();

const { t } = useI18n();

function setValue({ name, perUnit }: DesktopTuningField, value: number | null) {
  if (value !== null) {
    tuning.value[name] = Math.round(value * perUnit);
  }
}
</script>

<template>
  <h-collapse class="desktop-tuning-fields">
    <h-collapse-item name="tuning" :title="t('settings.desktopTuning.title')">
      <p class="desktop-tuning-fields-intro">{{ t("settings.desktopTuning.intro") }}</p>
      <setting-row
        v-for="field in DESKTOP_TUNING_FIELDS"
        :key="field.name"
        :help="t(`settings.desktopTuning.${field.name}Help`)"
        :label="t(`settings.desktopTuning.${field.name}`)">
        <h-input-number
          class="desktop-tuning-fields-input"
          :max="field.max"
          :min="field.min"
          :step="field.step"
          :value="tuning[field.name] / field.perUnit"
          @update:value="setValue(field, $event)">
          <template #suffix>{{ field.unit }}</template>
        </h-input-number>
      </setting-row>
      <setting-row :label="t('settings.desktopTuning.reset')">
        <h-button @click="emit('resetAsked')">{{ t("settings.reset") }}</h-button>
      </setting-row>
    </h-collapse-item>
  </h-collapse>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.desktop-tuning-fields {
  padding: 12px 0;
}

.desktop-tuning-fields-intro {
  margin: 0 0 16px;
  font-size: variables.$font-size-help;
  opacity: 0.75;
}

.desktop-tuning-fields-input {
  width: variables.$setting-field-width;
}
</style>
