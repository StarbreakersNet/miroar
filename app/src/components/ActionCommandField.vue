<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";
import HFlex from "@/components/c/hFlex.vue";
import HInput from "@/components/c/hInput.vue";
import HText from "@/components/c/hText.vue";
import type { ActionResult } from "@/types/Action";

const command = defineModel<string>({ required: true });

const {
  result,
  canTest = true,
  isTesting = false,
} = defineProps<{
  result?: ActionResult;
  canTest?: boolean;
  isTesting?: boolean;
}>();

const emit = defineEmits<{ tested: [] }>();

const { t } = useI18n();

function resultText(shown: ActionResult) {
  const text = t(`settings.actions.result.${shown.status}`, {
    code: shown.code ?? "?",
    millis: shown.millis,
  });
  return shown.message && shown.status !== "notStarted" ? `${text} · ${shown.message}` : text;
}

function test() {
  emit("tested");
}
</script>

<template>
  <div class="action-command-field">
    <h-flex :size="8" :wrap="false">
      <h-input
        v-model:value="command"
        class="mono"
        clearable
        :placeholder="t('settings.actions.noCommand')" />
      <h-button :disabled="!command.trim() || !canTest" :loading="isTesting" @click="test()">
        {{ t("settings.actions.test") }}
      </h-button>
    </h-flex>
    <transition mode="out-in" name="fade">
      <h-text
        v-if="result"
        :key="`${result.status}-${result.millis}`"
        class="action-command-field-result"
        :type="result.status === 'succeeded' ? 'success' : 'error'">
        {{ resultText(result) }}
      </h-text>
    </transition>
  </div>
</template>

<style scoped lang="scss">
@use "@/assets/variables";

.action-command-field {
  display: flex;
  flex-direction: column;
  gap: 4px;
  width: 420px;
  max-width: 100%;
}

.action-command-field-result {
  font-size: variables.$font-size-help;
}
</style>
