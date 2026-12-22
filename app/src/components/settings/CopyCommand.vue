<script setup lang="ts">
import { useI18n } from "vue-i18n";
import { IconCopy } from "@tabler/icons-vue";
import HButton from "@/components/c/hButton.vue";
import HIcon from "@/components/c/hIcon.vue";
import { useCopy } from "@/composables/useCopy";

const { command } = defineProps<{ command: string }>();

const { copy } = useCopy();
const { t } = useI18n();

async function copyCommand() {
  await copy(command);
}
</script>

<template>
  <div class="copy-command">
    <code class="copy-command-text">{{ command }}</code>
    <h-button size="small" @click="copyCommand()">
      <template #icon>
        <h-icon><icon-copy /></h-icon>
      </template>
      {{ t("settings.actions.back.copy") }}
    </h-button>
  </div>
</template>

<style lang="scss" scoped>
.copy-command {
  display: flex;
  gap: 10px;
  align-items: center;
  padding: 8px 10px;
  margin-top: 10px;
  border: 1px solid var(--mr-border);
  border-radius: 6px;
}

.copy-command-text {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
  user-select: text;
}
</style>
