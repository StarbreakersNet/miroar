<script setup lang="ts">
import { onMounted } from "vue";
import { RouterView } from "vue-router";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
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
      <h-button quaternary :loading="resetting.loading" @click="loadDefaults()">
        {{ t("hostSettings.defaults") }}
      </h-button>
      <transition name="fade">
        <div v-if="hostingStore.hasChanges" class="host-settings-changes" role="status">
          <span>{{ t("hostSettings.unsaved") }}</span>
          <h-button quaternary @click="hostingStore.discardChanges()">
            {{ t("hostSettings.discard") }}
          </h-button>
          <h-button :loading="saving.loading" type="primary" @click="saveSettings()">
            {{ t("hostSettings.save") }}
          </h-button>
        </div>
      </transition>
    </div>
  </div>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.host-settings {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 12px;
}

// One floating bar at the bottom of the window, over a long page as well as under a short one
.host-settings-actions {
  position: sticky;
  bottom: variables.$page-padding;
  z-index: 1;
  display: flex;
  align-items: center;
  justify-content: space-between;
  min-height: 52px;
  padding: 0 8px;
  margin-top: auto;
  background: var(--mr-elevated);
  border: 1px solid var(--mr-border);
  border-radius: 14px;
  box-shadow: 0 8px 24px rgb(0 0 0 / 22%);
}

.host-settings-changes {
  display: flex;
  gap: 8px;
  align-items: center;

  span {
    margin-right: 8px;
  }
}
</style>
