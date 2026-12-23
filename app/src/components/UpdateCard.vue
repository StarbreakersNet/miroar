<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HCollapse from "@/components/c/hCollapse.vue";
import HCollapseItem from "@/components/c/hCollapseItem.vue";
import HText from "@/components/c/hText.vue";
import ReleaseNotes from "@/components/ReleaseNotes.vue";
import SceneTile from "@/components/scene/SceneTile.vue";
import UpdateChannelRow from "@/components/UpdateChannelRow.vue";
import { useLoader } from "@/composables/useLoader";
import { useAppStore } from "@/stores/app";
import { useSessionStore } from "@/stores/session";
import { useUpdateStore } from "@/stores/update";
import { hostOffer, versionNumber, versionTag } from "@/utils/channel";
import { hostUpdateStatus, isUpdateBusy, updateStatus } from "@/utils/updateStatus";
import type { SceneState } from "@/types/Scene";
import type { HostUpdateState, UpdateState } from "@/types/Update";

// The sun already stands on the horizon when the download starts
const FIRST_LIGHT = 0.4;

const appStore = useAppStore();
const updateStore = useUpdateStore();
const sessionStore = useSessionStore();
const installing = useLoader();
const updatingHost = useLoader();
const { t, locale } = useI18n();

const status = computed(() => (updateStore.info ? updateStatus(updateStore.info) : undefined));
const isBusy = computed(() => (updateStore.info ? isUpdateBusy(updateStore.info) : true));
const progress = computed(() => {
  const info = updateStore.info;
  return info?.state === "downloading" && info.total > 0
    ? risen(info.done / info.total)
    : undefined;
});
const note = computed(() => {
  const info = updateStore.info;
  if (info?.state === "available") {
    return t("update.manual", { url: info.url });
  }
  return info?.checkedAt
    ? t("update.checkedAt", { date: new Date(info.checkedAt).toLocaleString(locale.value) })
    : undefined;
});

const host = computed(() => (appStore.isHost ? undefined : sessionStore.hostUpdate));
const offer = computed(() =>
  host.value && updateStore.info ? hostOffer(host.value, updateStore.info) : undefined
);
const hostStatus = computed(() => {
  if (offer.value) {
    const { version } = offer.value;
    return { key: "update.hostChannel.offer", params: { version }, type: "success" as const };
  }
  return host.value ? hostUpdateStatus(host.value) : undefined;
});
const hostChannelNote = computed(() => {
  const hostChannel = host.value?.channel;
  const clientChannel = updateStore.info?.channel;
  return hostChannel && clientChannel && hostChannel !== clientChannel
    ? t(offer.value ? "update.hostChannel.follows" : "update.hostChannel.ahead", {
        host: t(`update.channel.names.${hostChannel}`).toLowerCase(),
        client: t(`update.channel.names.${clientChannel}`).toLowerCase(),
      })
    : undefined;
});
const hostProgress = computed(() =>
  host.value?.state.state === "downloading" ? risen(host.value.state.percent / 100) : undefined
);
const canUpdateHost = computed(
  () => offer.value !== undefined || host.value?.state.state === "ready"
);
const canUpdateBoth = computed(() => canUpdateHost.value && updateStore.readyVersion !== undefined);

function risen(share: number) {
  return FIRST_LIGHT + (1 - FIRST_LIGHT) * share;
}

function sceneState(state: UpdateState["state"] | HostUpdateState["state"]): SceneState {
  if (["ready", "installing"].includes(state)) {
    return "live";
  }
  return ["failed", "available"].includes(state) ? "night" : "dawn";
}

async function install() {
  await installing.run(() => updateStore.install());
}

async function updateHost(withClient: boolean) {
  await updatingHost.run(() => sessionStore.updateHost(withClient, offer.value?.channel));
}
</script>

<template>
  <h-card
    v-if="updateStore.info && status"
    class="update-card"
    content-style="padding: 0"
    size="small">
    <scene-tile
      :label="t(appStore.isHost ? 'update.thisHost' : 'update.thisClient')"
      :progress="progress"
      :state="sceneState(updateStore.info.state)"
      :tag="versionTag(updateStore.info.current)"
      :title="versionNumber(updateStore.info.current)">
      <h-text class="update-card-line" tag="p" :type="status.type">
        {{ t(status.key, status.params) }}
      </h-text>
      <h-text v-if="note" class="update-card-line update-card-note" depth="3" tag="p">
        {{ note }}
      </h-text>
      <template #actions>
        <h-button :disabled="isBusy" secondary @click="updateStore.check()">
          {{ t("update.check") }}
        </h-button>
        <h-button
          v-if="updateStore.readyVersion"
          :loading="installing.loading"
          :secondary="canUpdateBoth"
          :type="canUpdateBoth ? 'default' : 'primary'"
          @click="install()">
          {{ t("update.install") }}
        </h-button>
      </template>
    </scene-tile>
    <transition name="fade">
      <scene-tile
        v-if="host && hostStatus"
        class="update-card-host"
        :label="t('update.host.title', { name: sessionStore.connected?.serverName ?? '' })"
        :progress="hostProgress"
        :state="offer ? 'live' : sceneState(host.state.state)"
        :tag="versionTag(host.current)"
        :title="versionNumber(host.current)">
        <h-text class="update-card-line" tag="p" :type="hostStatus.type">
          {{ t(hostStatus.key, hostStatus.params) }}
        </h-text>
        <h-text v-if="hostChannelNote" class="update-card-line" tag="p">
          {{ hostChannelNote }}
        </h-text>
        <h-text v-if="canUpdateHost" class="update-card-line update-card-note" depth="3" tag="p">
          {{ t(canUpdateBoth ? "update.host.bothHelp" : "update.host.help") }}
        </h-text>
        <template v-if="canUpdateHost" #actions>
          <h-button
            :disabled="updatingHost.loading"
            :secondary="canUpdateBoth"
            :type="canUpdateBoth ? 'default' : 'primary'"
            @click="updateHost(false)">
            {{ t("update.host.updateHost") }}
          </h-button>
          <h-button
            v-if="canUpdateBoth"
            :loading="updatingHost.loading"
            type="primary"
            @click="updateHost(true)">
            {{ t("update.host.updateBoth") }}
          </h-button>
        </template>
      </scene-tile>
    </transition>
    <div class="update-card-rest">
      <div>
        <update-channel-row />
        <slot />
      </div>
      <h-collapse v-if="updateStore.releaseNotes">
        <h-collapse-item
          name="notes"
          :title="
            t(`update.notes.${updateStore.releaseNotes.kind}`, {
              version: updateStore.releaseNotes.version,
            })
          ">
          <release-notes class="update-card-notes" :notes="updateStore.releaseNotes" />
        </h-collapse-item>
      </h-collapse>
    </div>
  </h-card>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.update-card {
  overflow: hidden;
}

.update-card-line {
  margin: 4px 0 0;
}

.update-card-note {
  font-size: variables.$font-size-help;
  user-select: text;
}

.update-card-host {
  border-top: 1px solid var(--mr-border);
}

.update-card-rest {
  display: grid;
  gap: 12px;
  padding: 14px 16px;
  border-top: 1px solid var(--mr-border);
}

// The fold already carries the title
.update-card-notes :deep(> :first-child:not(div:has(ul))) {
  display: none;
}
</style>
