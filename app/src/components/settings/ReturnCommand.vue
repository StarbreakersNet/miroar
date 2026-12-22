<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { IconCopy } from "@tabler/icons-vue";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HIcon from "@/components/c/hIcon.vue";
import HText from "@/components/c/hText.vue";
import { useCopy } from "@/composables/useCopy";
import { useAppStore } from "@/stores/app";
import { baskulReturnCommand, DEFAULT_MIROAR_PATH } from "@/utils/baskul";

const appStore = useAppStore();
const { copy } = useCopy();
const { t } = useI18n();

const command = computed(() =>
  baskulReturnCommand(appStore.info?.executable ?? DEFAULT_MIROAR_PATH)
);

async function copyCommand() {
  await copy(command.value);
}
</script>

<template>
  <h-card size="small" :title="t('settings.actions.back.title')">
    <template #header-extra>
      <h-button size="small" @click="copyCommand()">
        <template #icon>
          <h-icon><icon-copy /></h-icon>
        </template>
        {{ t("settings.actions.back.copy") }}
      </h-button>
    </template>
    <p class="help-text return-command-text">{{ t("settings.actions.back.help") }}</p>
    <code class="return-command-code">{{ command }}</code>
    <h-text v-if="!appStore.info?.executable" class="return-command-warning" type="warning">
      {{ t("settings.actions.back.notInstalled", { path: DEFAULT_MIROAR_PATH }) }}
    </h-text>
    <p class="help-text return-command-text">
      {{ t("settings.actions.back.where") }}
      {{ t("settings.actions.back.version") }}
    </p>
  </h-card>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.return-command-text {
  margin: 0;
}

.return-command-code {
  display: block;
  padding: 8px 10px;
  margin: 10px 0;
  overflow-wrap: anywhere;
  user-select: text;
  border: 1px solid var(--mr-border);
  border-radius: 6px;
}

.return-command-warning {
  display: block;
  margin-bottom: 10px;
  font-size: variables.$font-size-help;
}
</style>
