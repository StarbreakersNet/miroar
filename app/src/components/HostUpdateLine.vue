<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HFlex from "@/components/c/hFlex.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useSessionStore } from "@/stores/session";
import { useUpdateStore } from "@/stores/update";
import { hostUpdateStatus } from "@/utils/updateStatus";

const sessionStore = useSessionStore();
const updateStore = useUpdateStore();
const updating = useLoader();
const { t } = useI18n();

const hostName = computed(() => sessionStore.connected?.serverName ?? "");
const status = computed(() =>
  sessionStore.hostUpdate ? hostUpdateStatus(sessionStore.hostUpdate) : undefined
);
const isHostReady = computed(() => sessionStore.hostUpdate?.state.state === "ready");
const canUpdateBoth = computed(() => isHostReady.value && updateStore.readyVersion !== undefined);

async function updateHost(withClient: boolean) {
  await updating.run(() => sessionStore.updateHost(withClient));
}
</script>

<template>
  <h-flex v-if="sessionStore.hostUpdate && status" vertical :size="4">
    <h-text>
      {{ t("update.host.current", { name: hostName, version: sessionStore.hostUpdate.current }) }}
    </h-text>
    <h-text :type="status.type">{{ t(status.key, status.params) }}</h-text>
    <transition name="fade">
      <h-flex v-if="isHostReady" align="center" justify="space-between" :wrap="false">
        <h-text depth="3">
          {{ t(canUpdateBoth ? "update.host.bothHelp" : "update.host.help") }}
        </h-text>
        <h-flex :wrap="false">
          <h-button
            :disabled="updating.loading"
            :secondary="canUpdateBoth"
            :type="canUpdateBoth ? 'default' : 'primary'"
            @click="updateHost(false)">
            {{ t("update.host.updateHost") }}
          </h-button>
          <h-button
            v-if="canUpdateBoth"
            :loading="updating.loading"
            type="primary"
            @click="updateHost(true)">
            {{ t("update.host.updateBoth") }}
          </h-button>
        </h-flex>
      </h-flex>
    </transition>
  </h-flex>
</template>
