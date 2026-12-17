<script setup lang="ts">
import { NModal, type ModalProps, type ModalSlots } from "naive-ui";

defineOptions({ inheritAttrs: false });

defineProps</* @vue-ignore */ ModalProps>();

defineSlots<ModalSlots>();
</script>

<template>
  <n-modal v-bind="$attrs">
    <template v-for="(_, name) in $slots" #[name]="slotProps">
      <slot :name="name as keyof ModalSlots" v-bind="slotProps ?? {}" />
    </template>
  </n-modal>
</template>
