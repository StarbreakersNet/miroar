import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { i18n, systemLocale, type Locale } from "@/utils/locale";

export type LanguagePreference = "system" | Locale;

interface StoredPreferences {
  language?: LanguagePreference;
}

const STORAGE_KEY = "miroar.ui";
const LANGUAGES: LanguagePreference[] = ["system", "fr", "en"];

function readStored(): StoredPreferences {
  try {
    return JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as StoredPreferences;
  } catch {
    return {};
  }
}

function writeStored(preferences: StoredPreferences) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(preferences));
  } catch {
    // Storage unavailable: the choice lasts until the window closes
  }
}

// Window preferences, kept by the WebView: the Rust core never displays text
export const usePreferencesStore = defineStore("preferences", () => {
  const stored = readStored().language;
  const language = ref<LanguagePreference>(
    stored && LANGUAGES.includes(stored) ? stored : "system"
  );

  const locale = computed<Locale>(() =>
    language.value === "system" ? systemLocale() : language.value
  );

  watch(
    locale,
    value => {
      i18n.global.locale.value = value;
      document.documentElement.lang = value;
    },
    { immediate: true }
  );

  watch(language, value => writeStored({ language: value }));

  return { language, locale };
});
