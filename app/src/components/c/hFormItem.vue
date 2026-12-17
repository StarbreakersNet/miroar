<script setup lang="ts">
import { NFormItem, type FormItemProps } from "naive-ui";

defineOptions({ inheritAttrs: false });

defineProps</* @vue-ignore */ FormItemProps>();
</script>

<template>
  <n-form-item v-bind="$attrs">
    <template v-for="(_, name) in $slots" #[name]="slotProps">
      <slot :name="name" v-bind="slotProps ?? {}" />
    </template>
  </n-form-item>
</template>
