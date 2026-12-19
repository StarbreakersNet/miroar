<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostingStore } from "@/stores/hosting";
import { formatSummary, hostStatsRows } from "@/utils/sessionStats";
import type { CheckOutcome } from "@/types/Hosting";

const DEFAULT_PORT = 47300;

const hostingStore = useHostingStore();
const checking = useLoader();
const retrying = useLoader();
const forgetting = useLoader();
const { t } = useI18n();

const status = computed(() => hostingStore.status);
const address = computed(() => {
  const ip = status.value?.localAddress;
  const port = status.value?.port;
  if (!ip) {
    return t("hostStatus.addressUnknown");
  }
  return port === DEFAULT_PORT ? ip : `${ip}:${port}`;
});
const listenTag = computed(() => {
  if (status.value?.isServiceUnreachable) {
    return { type: "error" as const, label: t("hostStatus.serviceUnreachable") };
  }
  if (status.value?.isListening) {
    return { type: "success" as const, label: t("hostStatus.listening") };
  }
  return status.value?.listenError
    ? { type: "error" as const, label: t("hostStatus.notListening") }
    : { type: "default" as const, label: t("hostStatus.starting") };
});
const session = computed(() => status.value?.session ?? null);
const summary = computed(() => (session.value?.format ? formatSummary(session.value.format) : ""));
const statsRows = computed(() => (hostingStore.stats ? hostStatsRows(hostingStore.stats) : []));
const checkParts = computed(() => {
  const report = hostingStore.checkReport;
  return report
    ? [
        { key: "video", outcome: report.video },
        { key: "audio", outcome: report.audio },
      ]
    : [];
});

function outcomeLabel(outcome: CheckOutcome) {
  return outcome.isOk ? t("hostCheck.ok") : t("hostCheck.failed");
}

async function runCheck() {
  await checking.run(() => hostingStore.runCheck());
}

async function retryListening() {
  await retrying.run(() => hostingStore.retryListening());
}

async function forgetClient(id: string) {
  await forgetting.run(() => hostingStore.forgetClient(id));
}
</script>

<template>
  <h-flex vertical :size="16">
    <h-card v-if="status" size="small" :title="status.name">
      <template #header-extra>
        <h-flex :size="8">
          <transition name="fade">
            <h-tag v-if="status.isTestPattern" :bordered="false" size="small" type="warning">
              {{ t("hostStatus.testPattern") }}
            </h-tag>
          </transition>
          <h-tag :bordered="false" size="small" :type="listenTag.type">{{ listenTag.label }}</h-tag>
        </h-flex>
      </template>
      <transition name="fade">
        <dl v-if="!status.isServiceUnreachable" class="host-status-grid">
          <dt>{{ t("hostStatus.address") }}</dt>
          <dd class="mono">{{ address }}</dd>
        </dl>
      </transition>
      <transition name="fade">
        <h-text v-if="status.isInterfaceMissing" class="host-status-error" tag="p" type="warning">
          {{ t("hostStatus.interfaceMissing") }}
        </h-text>
      </transition>
      <transition name="fade">
        <h-text
          v-if="status.publicNetworks.length > 0"
          class="host-status-error"
          tag="p"
          type="warning">
          {{ t("hostStatus.publicNetwork", { names: status.publicNetworks.join(", ") }) }}
        </h-text>
      </transition>
      <transition name="fade">
        <div v-if="status.listenError" class="host-status-error">
          <h-text type="error">{{ t("hostStatus.listenError", { port: status.port }) }}</h-text>
          <h-text class="mono" depth="3">{{ status.listenError }}</h-text>
          <h-button :loading="retrying.loading" size="small" @click="retryListening()">
            {{ t("hostStatus.retry") }}
          </h-button>
        </div>
      </transition>
      <transition name="fade">
        <h-text v-if="status.isServiceUnreachable" class="host-status-error" tag="p" type="error">
          {{ t("hostStatus.serviceUnreachableHelp") }}
        </h-text>
      </transition>
      <p class="help-text">
        {{ t(status.isStartedWithWindows ? "hostStatus.trayHelpBoot" : "hostStatus.trayHelp") }}
      </p>
    </h-card>

    <h-card size="small" :title="t('hostStatus.sessionTitle')">
      <template #header-extra>
        <h-text v-if="summary" class="mono" depth="3">{{ summary }}</h-text>
      </template>
      <transition mode="out-in" name="fade">
        <h-text v-if="!session" depth="3">{{ t("hostStatus.noSession") }}</h-text>
        <h-flex v-else vertical :size="12">
          <h-text>
            {{ t("hostStatus.watchedBy", { name: session.clientName }) }}
            <span v-if="session.address" class="mono">({{ session.address }})</span>
          </h-text>
          <transition mode="out-in" name="fade">
            <h-text v-if="statsRows.length === 0" depth="3">
              {{ t("hostStatus.waitingStream") }}
            </h-text>
            <dl v-else class="host-status-grid">
              <template v-for="row in statsRows" :key="row.key">
                <dt>{{ t(`session.stats.${row.key}`) }}</dt>
                <dd class="mono">{{ row.value ?? t("session.stats.unknown") }}</dd>
              </template>
            </dl>
          </transition>
        </h-flex>
      </transition>
    </h-card>

    <h-card v-if="status" size="small" :title="t('hostStatus.clientsTitle')">
      <transition mode="out-in" name="fade">
        <h-text v-if="status.pairedClients.length === 0" depth="3">
          {{ t("hostStatus.noClients") }}
        </h-text>
        <transition-group v-else class="host-status-clients" name="fade" tag="div">
          <h-flex
            v-for="client in status.pairedClients"
            :key="client.id"
            align="center"
            justify="space-between">
            <h-text>{{ client.name }}</h-text>
            <h-button
              :loading="forgetting.loading"
              quaternary
              size="small"
              @click="forgetClient(client.id)">
              {{ t("hostStatus.forget") }}
            </h-button>
          </h-flex>
        </transition-group>
      </transition>
      <p class="help-text">{{ t("hostStatus.forgetHelp") }}</p>
    </h-card>

    <h-card size="small" :title="t('hostCheck.title')">
      <h-text depth="3">{{ t("hostCheck.help") }}</h-text>
      <transition name="fade">
        <dl v-if="checkParts.length" class="host-status-grid host-status-report">
          <template v-for="part in checkParts" :key="part.key">
            <dt>
              <h-tag :bordered="false" size="small" :type="part.outcome.isOk ? 'success' : 'error'">
                {{ t(`hostCheck.${part.key}`) }} · {{ outcomeLabel(part.outcome) }}
              </h-tag>
            </dt>
            <dd class="mono">{{ part.outcome.detail }}</dd>
          </template>
        </dl>
      </transition>
      <template #action>
        <h-flex justify="end">
          <h-button
            :disabled="hostingStore.isWatched"
            :loading="checking.loading"
            @click="runCheck()">
            {{ t("hostCheck.run") }}
          </h-button>
        </h-flex>
      </template>
    </h-card>
  </h-flex>
</template>

<style lang="scss" scoped>
.host-status-grid {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 6px 24px;
  margin: 0;

  dd {
    margin: 0;
    user-select: text;
  }
}

.host-status-error {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  padding-top: 12px;
}

.host-status-clients {
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.host-status-report {
  padding-top: 12px;
}
</style>
