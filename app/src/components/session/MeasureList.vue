<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HCollapse from "@/components/c/hCollapse.vue";
import HCollapseItem from "@/components/c/hCollapseItem.vue";
import type { StatsRow } from "@/utils/sessionStats";

const { rows } = defineProps<{ rows: StatsRow[] }>();

const { t } = useI18n();
</script>

<template>
  <h-collapse>
    <h-collapse-item name="all" :title="t('session.allMeasures')">
      <dl class="measure-list">
        <div v-for="row in rows" :key="row.key">
          <dt>{{ t(`session.stats.${row.key}`) }}</dt>
          <dd class="mono">{{ row.value ?? t("session.stats.unknown") }}</dd>
        </div>
        <slot />
      </dl>
    </h-collapse-item>
  </h-collapse>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.measure-list {
  margin: 0;
  font-size: variables.$font-size-help;

  > :deep(div) {
    display: flex;
    gap: 16px;
    justify-content: space-between;
    padding: 4px 0;
  }

  :deep(dt) {
    color: var(--mr-text-2);
  }

  :deep(dd) {
    margin: 0;
    text-align: right;
    user-select: text;
  }
}
</style>
