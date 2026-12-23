<script setup lang="ts">
import { useSite } from "@/composables/useSite";

const { text } = useSite();
</script>

<template>
  <dl class="key-figures">
    <div v-for="figure in text.figures" :key="figure.value">
      <dt class="key-figures__value">{{ figure.value }}</dt>
      <dd class="key-figures__text">{{ figure.text }}</dd>
    </div>
  </dl>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.key-figures {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: clamp(36px, 7vh, 64px) 28px;
}

.key-figures__value {
  margin-bottom: 10px;
  color: variables.$magenta;
  font-size: clamp(34px, 4.6vw, 66px);
  font-weight: 500;
  letter-spacing: -0.03em;
  line-height: 1;
}

.key-figures__text {
  max-width: 17em;
  line-height: 1.4;
}

@media (max-width: variables.$narrow) {
  .key-figures {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}
</style>
