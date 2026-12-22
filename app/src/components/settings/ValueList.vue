<script setup lang="ts">
const { values } = defineProps<{ values: { name: string; text: string }[] }>();
</script>

<template>
  <dl class="value-list">
    <template v-for="value in values" :key="value.name">
      <dt>
        <code>{{ value.name }}</code>
      </dt>
      <dd>{{ value.text }}</dd>
    </template>
  </dl>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.value-list {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 4px 12px;
  margin: 12px 0 0;
  font-size: variables.$font-size-help;

  dd {
    margin: 0;
    opacity: 0.75;
  }
}
</style>
