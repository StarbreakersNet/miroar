<script setup lang="ts">
import { useThemeVars } from "naive-ui";
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import ActionCommandField from "@/components/ActionCommandField.vue";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HInput from "@/components/c/hInput.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import HText from "@/components/c/hText.vue";
import SettingRow from "@/components/SettingRow.vue";
import { useLoader } from "@/composables/useLoader";
import {
  ACTION_VARIABLES,
  BASKUL_COMMANDS,
  STREAM_EVENTS,
  TAKE_EVENTS,
  TAKE_TRIGGERS,
} from "@/models/StreamAction";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import { useStreamStore } from "@/stores/stream";
import type { ActionEvent, ActionResult } from "@/types/Action";
import type { HostEntry } from "@/types/Host";

const streamStore = useStreamStore();
const hostsStore = useHostsStore();
const sessionStore = useSessionStore();
const themeVars = useThemeVars();
const { t } = useI18n();

const testing = useLoader();
const testedEvent = ref<ActionEvent>();
const results = ref<Partial<Record<ActionEvent, ActionResult>>>({});

const testAddress = computed(
  () => sessionStore.connected?.address ?? hostsStore.hosts[0]?.address ?? null
);

async function test(event: ActionEvent) {
  if (testAddress.value) {
    testedEvent.value = event;
    const result = await testing.run(() => streamStore.testAction(event, testAddress.value!));
    if (result) {
      results.value = { ...results.value, [event]: result };
    }
  }
}

function fillForBaskul() {
  if (streamStore.settings) {
    streamStore.settings.actions = { ...streamStore.settings.actions, ...BASKUL_COMMANDS };
  }
}

function saveActionName(host: HostEntry, name: string) {
  if (name.trim() !== (host.actionName ?? "")) {
    void hostsStore.setActionName(host.address, name);
  }
}
</script>

<template>
  <template v-if="streamStore.settings">
    <h-card size="small" :title="t('settings.actions.title')">
      <p class="help-text stream-actions-intro">{{ t("settings.actions.intro") }}</p>
      <setting-row
        :help="t(`settings.actions.triggerHelp.${streamStore.settings.actions.takeTrigger}`)"
        :label="t('settings.actions.trigger')">
        <h-radio-group v-model:value="streamStore.settings.actions.takeTrigger">
          <h-radio-button v-for="trigger in TAKE_TRIGGERS" :key="trigger" :value="trigger">
            {{ t(`settings.actions.triggers.${trigger}`) }}
          </h-radio-button>
        </h-radio-group>
      </setting-row>
      <setting-row
        v-for="event in TAKE_EVENTS"
        :key="event"
        :help="t(`settings.actions.events.${event}.help`)"
        :label="t(`settings.actions.events.${event}.label`)">
        <action-command-field
          v-model="streamStore.settings.actions[event]"
          :can-test="testAddress !== null"
          :is-testing="testing.loading && testedEvent === event"
          :result="results[event]"
          @tested="test(event)" />
      </setting-row>
      <div class="stream-actions-variables">
        <h-text strong>{{ t("settings.actions.variables") }}</h-text>
        <p class="help-text">{{ t("settings.actions.variablesHelp") }}</p>
        <dl class="stream-actions-variable-list">
          <template v-for="variable in ACTION_VARIABLES" :key="variable.name">
            <dt>
              <code>{{ variable.name }}</code>
            </dt>
            <dd>{{ t(`settings.actions.variable.${variable.key}`) }}</dd>
          </template>
        </dl>
      </div>
      <template #action>
        <h-flex justify="end">
          <h-button @click="fillForBaskul()">{{ t("settings.actions.fillForBaskul") }}</h-button>
        </h-flex>
      </template>
    </h-card>
    <h-card size="small" :title="t('settings.actions.aliasTitle')">
      <p class="help-text stream-actions-intro">{{ t("settings.actions.aliasHelp") }}</p>
      <transition mode="out-in" name="fade">
        <div v-if="hostsStore.hosts.length" :key="hostsStore.hosts.length">
          <setting-row v-for="host in hostsStore.hosts" :key="host.address" :label="host.name">
            <h-input
              class="stream-actions-alias"
              :default-value="host.actionName ?? ''"
              :placeholder="host.name"
              @change="saveActionName(host, $event)" />
          </setting-row>
        </div>
        <p v-else class="help-text">{{ t("settings.actions.noHosts") }}</p>
      </transition>
    </h-card>
    <h-card size="small" :title="t('settings.actions.otherTitle')">
      <setting-row
        v-for="event in STREAM_EVENTS"
        :key="event"
        :help="t(`settings.actions.events.${event}.help`)"
        :label="t(`settings.actions.events.${event}.label`)">
        <action-command-field
          v-model="streamStore.settings.actions[event]"
          :can-test="testAddress !== null"
          :is-testing="testing.loading && testedEvent === event"
          :result="results[event]"
          @tested="test(event)" />
      </setting-row>
    </h-card>
  </template>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.stream-actions-intro {
  margin: 0 0 12px;
}

.stream-actions-alias {
  width: variables.$setting-field-width;
}

.stream-actions-variables {
  padding-top: 12px;
  border-top: 1px solid v-bind("themeVars.dividerColor");
}

.stream-actions-variable-list {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 4px 12px;
  margin: 12px 0 0;
  font-size: variables.$font-size-help;

  dd {
    margin: 0;
    opacity: 0.75;
  }
}
</style>
