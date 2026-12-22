<script setup lang="ts">
import { useThemeVars } from "naive-ui";
import HTag from "@/components/c/hTag.vue";
import HText from "@/components/c/hText.vue";

const { label, tag, help } = defineProps<{
  label: string;
  /** Beside the label */
  tag?: string;
  /** Under the label, in smaller text */
  help?: string;
}>();

const themeVars = useThemeVars();
</script>

<template>
  <div class="setting-row">
    <div class="setting-row-grid" :class="{ 'setting-row-grid--help': help }">
      <h-text class="setting-row-label">
        {{ label }}
        <h-tag v-if="tag" :bordered="false" class="setting-row-tag" size="small" type="warning">
          {{ tag }}
        </h-tag>
      </h-text>
      <div class="setting-row-control">
        <slot />
      </div>
      <transition mode="out-in" name="fade">
        <h-text v-if="help" :key="help" class="setting-row-help" depth="3">{{ help }}</h-text>
      </transition>
    </div>
  </div>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.setting-row {
  container-type: inline-size;
  padding: 12px 0;

  &:first-child {
    padding-top: 0;
  }

  &:last-child {
    padding-bottom: 0;
  }

  & + & {
    border-top: 1px solid v-bind("themeVars.dividerColor");
  }
}

.setting-row-grid {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  column-gap: variables.$setting-gap;
}

.setting-row-label {
  grid-row: 1;
  grid-column: 1;
  font-weight: 500;
}

.setting-row-tag {
  margin-left: 6px;
}

.setting-row-control {
  display: flex;
  grid-row: 1;
  grid-column: 2;
  justify-content: flex-end;

  .setting-row-grid--help > & {
    grid-row: 1 / span 2;
  }
}

.setting-row-help {
  grid-row: 2;
  grid-column: 1;
  margin-top: 2px;
  font-size: variables.$font-size-help;
  line-height: 1.45;
}

// Too narrow for the help beside the control: it goes under both, and a wide control under the label
@container (max-width: #{variables.$setting-narrow-width}) {
  .setting-row-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 8px variables.$setting-gap;
  }

  .setting-row-control {
    margin-left: auto;
  }

  .setting-row-help {
    flex-basis: 100%;
    margin-top: 0;
  }
}
</style>
