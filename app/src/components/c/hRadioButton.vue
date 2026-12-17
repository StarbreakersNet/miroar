<script setup lang="ts">
import { NRadioButton, type RadioButtonProps } from "naive-ui";

// NRadioGroup recognizes its buttons by this name: separators and border of the selected button
defineOptions({ name: "RadioButton", inheritAttrs: false });

defineProps</* @vue-ignore */ RadioButtonProps>();
</script>

<template>
  <n-radio-button v-bind="$attrs">
    <template v-for="(_, name) in $slots" #[name]="slotProps">
      <slot :name="name" v-bind="slotProps ?? {}" />
    </template>
  </n-radio-button>
</template>
