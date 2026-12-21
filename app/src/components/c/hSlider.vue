<script setup lang="ts">
import { NSlider, type SliderProps } from "naive-ui";

defineOptions({ inheritAttrs: false });

defineProps</* @vue-ignore */ SliderProps>();
</script>

<template>
  <n-slider v-bind="$attrs">
    <template v-for="(_, name) in $slots" #[name]="slotProps">
      <slot :name="name" v-bind="slotProps ?? {}" />
    </template>
  </n-slider>
</template>
