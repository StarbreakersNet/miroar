<script setup lang="ts">
const COLORS = ["#f3ecf0", "#e8d44d", "#4dd4e8", "#4dc76a", "#d946ef", "#e0453a", "#3f4fd8"];
</script>

<template>
  <svg class="test-pattern" preserveAspectRatio="none" viewBox="0 0 70 40">
    <rect
      v-for="(color, index) in COLORS"
      :key="color"
      :fill="color"
      height="30"
      width="10.2"
      :x="index * 10"
      y="0" />
    <rect fill="#1e0c1b" height="10" width="70" y="30" />
    <rect fill="#f3ecf0" height="4" width="10" x="30" y="33" />
  </svg>
</template>

<style lang="scss" scoped>
.test-pattern {
  display: block;
  width: 100%;
  height: 100%;
}
</style>
