<script setup lang="ts">
export interface Fact {
  key: string;
  figure: string;
  unit: string;
}

const { facts } = defineProps<{ facts: Fact[] }>();
</script>

<template>
  <ul class="fact-list">
    <li v-for="fact in facts" :key="fact.key">
      <strong>{{ fact.figure }}</strong>
      {{ fact.unit }}
    </li>
  </ul>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.fact-list {
  display: flex;
  flex-wrap: wrap;
  gap: 6px 28px;
  margin: 0;
  padding: 0;
  font-size: variables.$font-size-help;
  font-variant-numeric: tabular-nums;
  color: var(--mr-text-2);
  list-style: none;

  strong {
    font-size: 16px;
    font-weight: 600;
    color: var(--mr-text);
  }
}
</style>
