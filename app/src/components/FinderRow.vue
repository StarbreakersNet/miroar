<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HButton from "@/components/c/hButton.vue";

const {
  name,
  note,
  canAdd = true,
  loading = false,
} = defineProps<{
  name: string;
  note: string;
  canAdd?: boolean;
  loading?: boolean;
}>();

const emit = defineEmits<{ added: [] }>();

const { t } = useI18n();
</script>

<template>
  <li class="finder-row">
    <span class="finder-row-dot" :class="{ 'finder-row-dot--off': !canAdd }" />
    <strong>{{ name }}</strong>
    <span class="finder-row-note">{{ note }}</span>
    <h-button
      :disabled="!canAdd"
      :loading="loading"
      secondary
      size="small"
      type="primary"
      @click="emit('added')">
      {{ t("hosts.add") }}
    </h-button>
  </li>
</template>

<style lang="scss" scoped>
.finder-row {
  display: flex;
  gap: 10px;
  align-items: center;
  padding: 9px 0;
  border-bottom: 1px solid var(--mr-border);
}

.finder-row-dot {
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--mr-ready);
}

.finder-row-dot--off {
  background: #d97706;
}

.finder-row-note {
  flex: 1;
  font-size: 13px;
  color: var(--mr-text-2);
}
</style>
