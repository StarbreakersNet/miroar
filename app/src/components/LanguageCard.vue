<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HForm from "@/components/c/hForm.vue";
import HFormItem from "@/components/c/hFormItem.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import { usePreferencesStore, type LanguagePreference } from "@/stores/preferences";

// Each language is written in itself, whatever the current language
const LANGUAGE_NAMES: Record<Exclude<LanguagePreference, "system">, string> = {
  fr: "Français",
  en: "English",
};

const preferencesStore = usePreferencesStore();
const { t } = useI18n();
</script>

<template>
  <h-card size="small" :title="t('settings.interfaceTitle')">
    <h-form label-placement="left" label-width="auto">
      <h-form-item :label="t('settings.language')">
        <h-radio-group v-model:value="preferencesStore.language">
          <h-radio-button value="system">{{ t("settings.systemLanguage") }}</h-radio-button>
          <h-radio-button v-for="(name, code) in LANGUAGE_NAMES" :key="code" :value="code">
            {{ name }}
          </h-radio-button>
        </h-radio-group>
      </h-form-item>
    </h-form>
  </h-card>
</template>
