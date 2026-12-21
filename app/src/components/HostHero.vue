<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { IconCopy } from "@tabler/icons-vue";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HIcon from "@/components/c/hIcon.vue";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import HostScene from "@/components/scene/HostScene.vue";
import FactList, { type Fact } from "@/components/session/FactList.vue";
import MeasureList from "@/components/session/MeasureList.vue";
import { useCopy } from "@/composables/useCopy";
import { useHostingStore } from "@/stores/hosting";
import { formatFigure } from "@/utils/figure";
import { shortAddress } from "@/utils/hostDisplay";
import { formatSummary, hostStatsRows } from "@/utils/sessionStats";
import type { HostStatus } from "@/types/Hosting";
import type { SceneScreen, SceneState } from "@/types/Scene";

const { status } = defineProps<{ status: HostStatus }>();

const hostingStore = useHostingStore();
const { copy } = useCopy();
const { t, locale } = useI18n();

const session = computed(() => status.session);
const state = computed<SceneState>(() => {
  if (session.value) {
    return "live";
  }
  return status.isListening && !status.isServiceUnreachable ? "dawn" : "night";
});
const stateLabel = computed(() => {
  if (status.isServiceUnreachable) {
    return t("hostStatus.serviceUnreachable");
  }
  if (session.value) {
    return t("hostStatus.watchedBy", { name: session.value.clientName });
  }
  if (status.isListening) {
    return t("hostStatus.listening");
  }
  return status.listenError ? t("hostStatus.notListening") : t("hostStatus.starting");
});
const screens = computed<SceneScreen[]>(() => {
  const streamed = session.value?.format?.resolution;
  const ratio = streamed?.height ? streamed.width / streamed.height : 16 / 9;
  return [{ id: "host", name: "", ratio, canStream: true }];
});
const address = computed(() =>
  status.localAddress ? shortAddress(`${status.localAddress}:${status.port}`) : null
);
const rows = computed(() => (hostingStore.stats ? hostStatsRows(hostingStore.stats) : []));
const facts = computed<Fact[]>(() => {
  const stats = hostingStore.stats;
  return stats
    ? [
        fact("encodedFps", stats.encodedFps, 0),
        fact("encode", stats.encodeUs / 1000, 1),
        fact("send", stats.sendUs / 1000, 1),
      ]
    : [];
});

function fact(key: string, value: number, digits: number): Fact {
  return {
    key,
    figure: formatFigure(value, locale.value, digits),
    unit: t(`session.facts.${key}`),
  };
}

async function copyAddress() {
  if (address.value) {
    await copy(address.value);
  }
}
</script>

<template>
  <h-card class="host-hero" content-style="padding: 0" size="small">
    <div class="host-hero-stage">
      <host-scene :screens="screens" selected="host" :state="state" />
      <div class="host-hero-head">
        <div>
          <h2>{{ status.name }}</h2>
          <p>
            <span class="host-hero-dot" :class="`host-hero-dot--${state}`" />
            {{ stateLabel }}
          </p>
        </div>
        <transition name="fade">
          <h-tag v-if="status.isTestPattern" :bordered="false" size="small" type="warning">
            {{ t("hostStatus.testPattern") }}
          </h-tag>
        </transition>
      </div>
      <transition name="fade">
        <div v-if="!status.isServiceUnreachable" class="host-hero-foot">
          <div class="host-hero-address">
            <span>{{ t("hostStatus.address") }}</span>
            <strong>{{ address ?? t("hostStatus.addressUnknown") }}</strong>
          </div>
          <h-button v-if="address" secondary strong @click="copyAddress()">
            <template #icon>
              <h-icon><icon-copy /></h-icon>
            </template>
            {{ t("hostStatus.copyAddress") }}
          </h-button>
        </div>
      </transition>
    </div>
    <expand-block :open="session !== null">
      <div v-if="session" class="host-hero-live">
        <transition mode="out-in" name="fade">
          <h-text v-if="facts.length === 0" depth="3">{{ t("hostStatus.waitingStream") }}</h-text>
          <div v-else>
            <fact-list :facts="facts" />
            <measure-list class="host-hero-measures" :rows="rows">
              <div v-if="session.format">
                <dt>{{ t("session.format") }}</dt>
                <dd class="mono">{{ formatSummary(session.format) }}</dd>
              </div>
              <div v-if="session.address">
                <dt>{{ t("hostStatus.clientAddress") }}</dt>
                <dd class="mono">{{ session.address }}</dd>
              </div>
            </measure-list>
          </div>
        </transition>
      </div>
    </expand-block>
  </h-card>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.host-hero {
  overflow: hidden;
  // Keeps the scene inside the rounded corners in WebKit
  isolation: isolate;
}

.host-hero-stage {
  position: relative;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  height: variables.$scene-height;
}

.host-hero-head,
.host-hero-foot {
  position: relative;
  display: flex;
  justify-content: space-between;
  padding: 14px 16px;
}

.host-hero-head {
  h2 {
    margin: 0;
    font-size: 18px;
    font-weight: 600;
    line-height: 1.25;
  }

  p {
    display: flex;
    gap: 7px;
    align-items: center;
    margin: 3px 0 0;
    font-size: variables.$font-size-help;
    color: var(--mr-text-2);
  }
}

.host-hero-dot {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: #dc2626;
}

.host-hero-dot--dawn {
  background: var(--mr-ready);
}

.host-hero-dot--live {
  background: var(--mr-primary);
}

.host-hero-foot {
  align-items: center;
}

.host-hero-address {
  display: grid;
  font-size: variables.$font-size-help;
  color: var(--mr-text-2);

  strong {
    font-size: 16px;
    font-variant-numeric: tabular-nums;
    color: var(--mr-text);
    user-select: text;
  }
}

.host-hero-live {
  padding: 16px;
}

.host-hero-measures {
  margin-top: 14px;
}
</style>
