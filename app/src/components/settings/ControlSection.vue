<script setup lang="ts">
import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import ActionCommandField from "@/components/ActionCommandField.vue";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HCollapse from "@/components/c/hCollapse.vue";
import HCollapseItem from "@/components/c/hCollapseItem.vue";
import HFlex from "@/components/c/hFlex.vue";
import HInput from "@/components/c/hInput.vue";
import HRadioButton from "@/components/c/hRadioButton.vue";
import HRadioGroup from "@/components/c/hRadioGroup.vue";
import ExpandBlock from "@/components/ExpandBlock.vue";
import HorizonSteps from "@/components/scene/HorizonSteps.vue";
import TriggerPreview from "@/components/settings/TriggerPreview.vue";
import SettingRow from "@/components/SettingRow.vue";
import { useLoader } from "@/composables/useLoader";
import { ACTION_VARIABLES, BASKUL_COMMANDS, TAKE_TRIGGERS } from "@/models/StreamAction";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import { useStreamStore } from "@/stores/stream";
import type { ActionEvent, ActionResult } from "@/types/Action";
import type { HostEntry } from "@/types/Host";

const streamStore = useStreamStore();
const hostsStore = useHostsStore();
const sessionStore = useSessionStore();
const { t } = useI18n();

const testing = useLoader();
const testedEvent = ref<ActionEvent>();
const results = ref<Partial<Record<ActionEvent, ActionResult>>>({});

// In the order of a stream's life
const EVENTS: ActionEvent[] = ["started", "take", "release", "stopped"];

const chosen = ref<ActionEvent>("take");

const steps = computed(() =>
  EVENTS.map(key => ({
    key,
    label: t(`settings.actions.moments.${key}`),
    isLit: Boolean(streamStore.settings?.actions[key].trim()),
    note: stepNote(key),
  }))
);

const testAddress = computed(
  () => sessionStore.connected?.address ?? hostsStore.hosts[0]?.address ?? null
);

function stepNote(event: ActionEvent) {
  if (!streamStore.settings?.actions[event].trim()) {
    return t("settings.actions.noCommand");
  }
  const result = results.value[event];
  const tested = result?.status === "succeeded" ? "tested" : "failed";
  return t(`settings.actions.commandState.${result ? tested : "ready"}`);
}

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
  <h-flex v-if="streamStore.settings" vertical :size="16">
    <h-card size="small" :title="t('settings.actions.title')">
      <template #header-extra>
        <h-button size="small" @click="fillForBaskul()">
          {{ t("settings.actions.fillForBaskul") }}
        </h-button>
      </template>
      <p class="help-text control-section-intro">{{ t("settings.actions.intro") }}</p>
      <horizon-steps v-model="chosen" :label="t('settings.actions.moment')" :steps="steps" />
      <div class="control-section-moment">
        <transition mode="out-in" name="fade">
          <div :key="chosen">
            <strong class="control-section-label">
              {{ t(`settings.actions.events.${chosen}.label`) }}
            </strong>
            <p class="control-section-help">{{ t(`settings.actions.events.${chosen}.help`) }}</p>
            <action-command-field
              v-model="streamStore.settings.actions[chosen]"
              :can-test="testAddress !== null"
              class="control-section-command"
              :is-testing="testing.loading && testedEvent === chosen"
              :result="results[chosen]"
              @tested="test(chosen)" />
          </div>
        </transition>
        <expand-block :open="chosen === 'take'">
          <div class="control-section-trigger">
            <trigger-preview :trigger="streamStore.settings.actions.takeTrigger" />
            <div class="control-section-trigger-text">
              <strong>{{ t("settings.actions.trigger") }}</strong>
              <h-radio-group v-model:value="streamStore.settings.actions.takeTrigger">
                <h-radio-button v-for="trigger in TAKE_TRIGGERS" :key="trigger" :value="trigger">
                  {{ t(`settings.actions.triggers.${trigger}`) }}
                </h-radio-button>
              </h-radio-group>
              <transition mode="out-in" name="fade">
                <p :key="streamStore.settings.actions.takeTrigger">
                  {{
                    t(`settings.actions.triggerHelp.${streamStore.settings.actions.takeTrigger}`)
                  }}
                </p>
              </transition>
            </div>
          </div>
        </expand-block>
      </div>
    </h-card>
    <h-card size="small">
      <h-collapse>
        <h-collapse-item name="aliases" :title="t('settings.actions.aliasTitle')">
          <p class="help-text control-section-intro">{{ t("settings.actions.aliasHelp") }}</p>
          <transition mode="out-in" name="fade">
            <div v-if="hostsStore.hosts.length" :key="hostsStore.hosts.length">
              <setting-row v-for="host in hostsStore.hosts" :key="host.address" :label="host.name">
                <h-input
                  class="control-section-alias"
                  :default-value="host.actionName ?? ''"
                  :placeholder="host.name"
                  @change="saveActionName(host, $event)" />
              </setting-row>
            </div>
            <p v-else class="help-text">{{ t("settings.actions.noHosts") }}</p>
          </transition>
        </h-collapse-item>
        <h-collapse-item name="variables" :title="t('settings.actions.variables')">
          <p class="help-text">{{ t("settings.actions.variablesHelp") }}</p>
          <dl class="control-section-variable-list">
            <template v-for="variable in ACTION_VARIABLES" :key="variable.name">
              <dt>
                <code>{{ variable.name }}</code>
              </dt>
              <dd>{{ t(`settings.actions.variable.${variable.key}`) }}</dd>
            </template>
          </dl>
        </h-collapse-item>
      </h-collapse>
    </h-card>
  </h-flex>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.control-section-intro {
  margin: 0 0 12px;
}

.control-section-moment {
  padding-top: 14px;
  border-top: 1px solid var(--mr-border);
}

.control-section-label {
  font-weight: 500;
}

.control-section-help {
  margin: 2px 0 10px;
  font-size: variables.$font-size-help;
  color: var(--mr-text-2);
}

// The whole width: a command is long
.control-section-command {
  width: 100%;
}

.control-section-trigger {
  display: flex;
  flex-wrap: wrap;
  gap: 16px 20px;
  align-items: center;
  padding-top: 16px;
  margin-top: 14px;
  border-top: 1px solid var(--mr-border);
}

.control-section-trigger-text {
  display: grid;
  flex: 1 1 300px;
  gap: 8px;
  justify-items: start;

  strong {
    font-weight: 500;
  }

  // Room for the longest text: the page does not move from one trigger to the next
  p {
    min-height: 3em;
    margin: 0;
    font-size: variables.$font-size-help;
    line-height: 1.45;
    color: var(--mr-text-2);
  }
}

.control-section-alias {
  width: variables.$setting-field-width;
}

.control-section-variable-list {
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
