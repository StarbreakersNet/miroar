<script setup lang="ts">
import { NVirtualList, type VirtualListInst, type VirtualListProps } from "naive-ui";
import { useTemplateRef } from "vue";

interface Props extends /* @vue-ignore */ VirtualListProps {
  // Required by NVirtualList: redeclared so that it is checked here and passed explicitly
  itemSize: number;
}

defineOptions({ inheritAttrs: false });

const { itemSize } = defineProps<Props>();

const listRef = useTemplateRef<VirtualListInst>("listRef");

function scrollToBottom() {
  listRef.value?.scrollTo({ position: "bottom" });
}

defineExpose({ scrollToBottom });
</script>

<template>
  <n-virtual-list ref="listRef" :item-size="itemSize" v-bind="$attrs">
    <template v-for="(_, name) in $slots" #[name]="slotProps">
      <slot :name="name" v-bind="slotProps ?? {}" />
    </template>
  </n-virtual-list>
</template>
