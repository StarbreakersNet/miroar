<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import HostHero from "@/components/HostHero.vue";
import { useLoader } from "@/composables/useLoader";
import { useHostingStore } from "@/stores/hosting";
import type { CheckOutcome } from "@/types/Hosting";

const hostingStore = useHostingStore();
const checking = useLoader();
const retrying = useLoader();
const forgetting = useLoader();
const { t } = useI18n();

const status = computed(() => hostingStore.status);
const hasProblem = computed(
  () =>
    status.value !== undefined &&
    (status.value.isInterfaceMissing ||
      status.value.publicNetworks.length > 0 ||
      status.value.listenError !== null ||
      status.value.isServiceUnreachable)
);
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
  <h-flex v-if="status" vertical :size="16">
    <div>
      <host-hero :status="status" />
      <expand-block :open="hasProblem">
        <div class="host-status-problems">
          <h-text v-if="status.isInterfaceMissing" tag="p" type="warning">
            {{ t("hostStatus.interfaceMissing") }}
          </h-text>
          <h-text v-if="status.publicNetworks.length > 0" tag="p" type="warning">
            {{ t("hostStatus.publicNetwork", { names: status.publicNetworks.join(", ") }) }}
          </h-text>
          <template v-if="status.listenError">
            <h-text tag="p" type="error">
              {{ t("hostStatus.listenError", { port: status.port }) }}
            </h-text>
            <h-text class="mono" depth="3">{{ status.listenError }}</h-text>
            <h-button :loading="retrying.loading" size="small" @click="retryListening()">
              {{ t("hostStatus.retry") }}
            </h-button>
          </template>
          <h-text v-if="status.isServiceUnreachable" tag="p" type="error">
            {{ t("hostStatus.serviceUnreachableHelp") }}
          </h-text>
        </div>
      </expand-block>
      <p class="help-text">
        {{ t(status.isStartedWithWindows ? "hostStatus.trayHelpBoot" : "hostStatus.trayHelp") }}
      </p>
    </div>

    <div class="host-status-pair">
      <h-card size="small" :title="t('hostStatus.clientsTitle')">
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
                <h-tag
                  :bordered="false"
                  size="small"
                  :type="part.outcome.isOk ? 'success' : 'error'">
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
    </div>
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

.host-status-problems {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 6px;
  padding-top: 12px;

  p {
    margin: 0;
  }
}

.host-status-pair {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
  gap: 16px;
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
