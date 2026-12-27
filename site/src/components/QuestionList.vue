<script setup lang="ts">
import { useSite } from "@/composables/useSite";

const { text } = useSite();
</script>

<template>
  <section class="question-list">
    <div class="question-list__content">
      <h2>{{ text.questions.title }}</h2>
      <dl class="question-list__items">
        <div v-for="item in text.questions.items" :key="item.question">
          <dt class="question-list__question">{{ item.question }}</dt>
          <dd>{{ item.answer }}</dd>
        </div>
      </dl>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.question-list {
  padding: clamp(70px, 13vh, 140px) variables.$gutter;
  background: #fbe3ef;
  color: variables.$ink;
}

.question-list__content {
  display: grid;
  grid-template-columns: minmax(0, 5fr) minmax(0, 8fr);
  gap: 40px clamp(28px, 5vw, 80px);
  max-width: variables.$page-width;
  margin: 0 auto;
}

.question-list__items {
  display: grid;
  gap: 32px;
  max-width: 40em;
}

.question-list__question {
  margin-bottom: 6px;
  font-size: 24px;
  font-weight: 500;
  line-height: 1.25;
}

@media (max-width: variables.$narrow) {
  .question-list__content {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
