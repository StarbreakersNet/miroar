<script setup lang="ts">
import { NCollapse, type CollapseProps } from "naive-ui";

defineOptions({ inheritAttrs: false });

defineProps</* @vue-ignore */ CollapseProps>();
</script>

<template>
  <n-collapse v-bind="$attrs">
    <template v-for="(_, name) in $slots" #[name]="slotProps">
      <slot :name="name" v-bind="slotProps ?? {}" />
    </template>
  </n-collapse>
</template>
