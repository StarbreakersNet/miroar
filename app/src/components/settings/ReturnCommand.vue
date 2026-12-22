<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import HCard from "@/components/c/hCard.vue";
import HCollapse from "@/components/c/hCollapse.vue";
import HCollapseItem from "@/components/c/hCollapseItem.vue";
import HText from "@/components/c/hText.vue";
import CopyCommand from "@/components/settings/CopyCommand.vue";
import ValueList from "@/components/settings/ValueList.vue";
import { useAppStore } from "@/stores/app";
import { BASKUL_RETURN_ARGUMENTS } from "@/utils/baskul";
import { DEFAULT_MIROAR_PATH, locateCommand } from "@/utils/locate";

const appStore = useAppStore();
const { t } = useI18n();

const path = computed(() => appStore.info?.executable ?? DEFAULT_MIROAR_PATH);
const host = computed(() => t("settings.actions.back.host"));
const display = computed(() => t("settings.actions.back.display"));

const command = computed(() =>
  locateCommand(path.value, { host: host.value, x: "X", y: "Y", display: display.value })
);
const baskulCommand = computed(() => locateCommand(path.value, BASKUL_RETURN_ARGUMENTS));

const values = computed(() => [
  { name: host.value, text: t("settings.actions.back.values.host") },
  { name: "X,Y", text: t("settings.actions.back.values.position") },
  { name: display.value, text: t("settings.actions.back.values.display") },
  {
    name: t("settings.actions.back.values.answerName"),
    text: t("settings.actions.back.values.answer"),
  },
]);
</script>

<template>
  <h-card size="small" :title="t('settings.actions.back.title')">
    <p class="help-text return-command-help">{{ t("settings.actions.back.help") }}</p>
    <h-text v-if="!appStore.info?.executable" class="return-command-warning" type="warning">
      {{ t("settings.actions.back.notInstalled", { path: DEFAULT_MIROAR_PATH }) }}
    </h-text>
    <div class="return-command-example">
      <strong>{{ t("settings.actions.back.baskul.title") }}</strong>
      <p class="help-text return-command-help">{{ t("settings.actions.back.baskul.help") }}</p>
      <copy-command :command="baskulCommand" />
    </div>
    <h-collapse class="return-command-generic">
      <h-collapse-item name="generic" :title="t('settings.actions.back.generic.title')">
        <p class="help-text return-command-help">{{ t("settings.actions.back.generic.help") }}</p>
        <copy-command :command="command" />
        <value-list :values="values" />
      </h-collapse-item>
    </h-collapse>
  </h-card>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.return-command-help {
  margin: 0;
}

.return-command-warning {
  display: block;
  margin-top: 10px;
  font-size: variables.$font-size-help;
}

.return-command-example {
  margin-top: 12px;

  strong {
    font-weight: 500;
  }
}

.return-command-generic {
  margin-top: 14px;
}
</style>
