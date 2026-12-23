<script setup lang="ts">
import { useI18n } from "vue-i18n";
import HFlex from "@/components/c/hFlex.vue";
import HText from "@/components/c/hText.vue";
import type { ReleaseNotes } from "@/utils/changelog";

const { notes } = defineProps<{ notes: ReleaseNotes }>();

const { t, te } = useI18n();

// Keep a Changelog headings ("Added", "Fixed"…) are translated, any other is shown as is
function sectionTitle(title: string) {
  const key = `update.notes.sections.${title.toLowerCase()}`;
  return te(key) ? t(key) : title;
}
</script>

<template>
  <h-flex vertical :size="8">
    <h-text strong>{{ t(`update.notes.${notes.kind}`, { version: notes.version }) }}</h-text>
    <div v-for="section in notes.sections" :key="section.title">
      <h-text v-if="section.title" :depth="section.isGroup ? 1 : 2" :strong="section.isGroup">
        {{ sectionTitle(section.title) }}
      </h-text>
      <ul v-if="section.items.length > 0" class="release-notes-list">
        <li v-for="item in section.items" :key="item">{{ item }}</li>
      </ul>
    </div>
  </h-flex>
</template>

<style scoped lang="scss">
.release-notes-list {
  margin: 4px 0 0;
  padding-left: 20px;
  line-height: 1.5;
}
</style>
