<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HText from "@/components/c/hText.vue";
import HostUpdateLine from "@/components/HostUpdateLine.vue";
import ReleaseNotes from "@/components/ReleaseNotes.vue";
import { useLoader } from "@/composables/useLoader";
import { useAppStore } from "@/stores/app";
import { useSessionStore } from "@/stores/session";
import { useUpdateStore } from "@/stores/update";
import { isUpdateBusy, updateStatus } from "@/utils/updateStatus";

const appStore = useAppStore();
const updateStore = useUpdateStore();
const sessionStore = useSessionStore();
const installing = useLoader();
const { t, locale } = useI18n();

const status = computed(() => (updateStore.info ? updateStatus(updateStore.info) : undefined));
const isBusy = computed(() => (updateStore.info ? isUpdateBusy(updateStore.info) : true));
const checkedAt = computed(() => {
  const time = updateStore.info?.checkedAt;
  return time ? new Date(time).toLocaleString(locale.value) : undefined;
});
const manualUrl = computed(() =>
  updateStore.info?.state === "available" ? updateStore.info.url : undefined
);

async function install() {
  await installing.run(() => updateStore.install());
}
</script>

<template>
  <h-card v-if="updateStore.info && status" size="small" :title="t('update.title')">
    <h-flex vertical :size="4">
      <h-text>{{ t("update.current", { version: updateStore.info.current }) }}</h-text>
      <h-text :type="status.type">{{ t(status.key, status.params) }}</h-text>
      <h-text v-if="manualUrl" class="update-url" depth="3">
        {{ t("update.manual", { url: manualUrl }) }}
      </h-text>
      <h-text v-if="checkedAt" depth="3">
        {{ t("update.checkedAt", { date: checkedAt }) }}
      </h-text>
      <h-text v-if="appStore.isHost" depth="3">{{ t("update.hostHelp") }}</h-text>
      <transition name="fade">
        <div v-if="!appStore.isHost && sessionStore.hostUpdate" class="update-host">
          <host-update-line />
        </div>
      </transition>
      <transition mode="out-in" name="fade">
        <release-notes
          v-if="updateStore.releaseNotes"
          :key="`${updateStore.releaseNotes.kind}-${updateStore.releaseNotes.version}`"
          class="update-notes"
          :notes="updateStore.releaseNotes" />
      </transition>
    </h-flex>
    <template #action>
      <h-flex justify="end">
        <h-button :disabled="isBusy" @click="updateStore.check()">
          {{ t("update.check") }}
        </h-button>
        <h-button
          v-if="updateStore.readyVersion"
          :loading="installing.loading"
          type="primary"
          @click="install()">
          {{ t("update.install") }}
        </h-button>
      </h-flex>
    </template>
  </h-card>
</template>

<style scoped lang="scss">
.update-url {
  user-select: text;
}

.update-notes {
  margin-top: 12px;
}

.update-host {
  padding-top: 8px;
}
</style>
