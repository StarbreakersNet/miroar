<script setup lang="ts">
import { onMounted } from "vue";
import { RouterView } from "vue-router";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HFlex from "@/components/c/hFlex.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostingStore } from "@/stores/hosting";

const hostingStore = useHostingStore();
const saving = useLoader();
const resetting = useLoader();
const { t } = useI18n();

async function saveSettings() {
  await saving.run(() => hostingStore.saveSettings());
}

// Shown in the form; saved only with Save, like any other change
async function loadDefaults() {
  await resetting.run(() => hostingStore.loadDefaultSettings());
}

// Loaded here and not in the sections: going from one to another keeps the unsaved changes
onMounted(() => {
  void hostingStore.loadSettings();
  void hostingStore.loadNetworkInterfaces();
});
</script>

<template>
  <div class="host-settings">
    <router-view v-slot="{ Component: section }">
      <transition mode="out-in" name="page">
        <component :is="section" />
      </transition>
    </router-view>
    <div class="host-settings-actions">
      <transition name="fade">
        <h-text v-if="hostingStore.hasChanges" type="warning">
          {{ t("hostSettings.unsaved") }}
        </h-text>
      </transition>
      <h-flex class="host-settings-buttons" justify="end">
        <h-button quaternary :loading="resetting.loading" @click="loadDefaults()">
          {{ t("hostSettings.defaults") }}
        </h-button>
        <h-button :disabled="!hostingStore.hasChanges" @click="hostingStore.discardChanges()">
          {{ t("hostSettings.discard") }}
        </h-button>
        <h-button
          :disabled="!hostingStore.hasChanges"
          :loading="saving.loading"
          type="primary"
          @click="saveSettings()">
          {{ t("hostSettings.save") }}
        </h-button>
      </h-flex>
    </div>
  </div>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.host-settings {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.host-settings-actions {
  display: flex;
  position: sticky;
  // Down to the window edge, over the page padding
  bottom: -(variables.$page-padding);
  align-items: center;
  margin-bottom: -(variables.$page-padding);
  padding: variables.$panel-gap 0 variables.$page-padding;
  background: var(--mr-bg);
}

.host-settings-buttons {
  margin-left: auto;
}
</style>
