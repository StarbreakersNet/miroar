<script setup lang="ts">
import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { IconPointerFilled } from "@tabler/icons-vue";
import SunrisePicture from "@/components/scene/SunrisePicture.vue";
import { useStreamSource } from "@/composables/useStreamSource";
import type { TakeTrigger } from "@/types/Action";

const { trigger } = defineProps<{ trigger: TakeTrigger }>();

const { t } = useI18n();
const source = useStreamSource();

const ratio = computed(() => Math.min(16 / 9, source.value.width / source.value.height));
</script>

<template>
  <!-- A new drawing for each trigger: its rings open once, then rest -->
  <div aria-hidden="true" class="trigger-preview" :class="`trigger-preview--${trigger}`">
    <sunrise-picture :ratio="ratio" />
    <span class="trigger-preview-bar">{{ t("streamWindow.menu.takeControl") }}</span>
    <span :key="trigger" class="trigger-preview-spot">
      <i class="trigger-preview-ring" />
      <i
        v-if="trigger === 'doubleClick'"
        class="trigger-preview-ring trigger-preview-ring--second" />
    </span>
    <icon-pointer-filled class="trigger-preview-cursor" :size="22" />
    <kbd v-if="trigger === 'optionClick'" class="trigger-preview-key">⌥</kbd>
  </div>
</template>

<style lang="scss" scoped>
.trigger-preview {
  --x: 58%;
  --y: 52%;

  position: relative;
  flex: none;
  width: 212px;
  overflow: hidden;
  aspect-ratio: 16 / 9;
  border-radius: 8px;
}

.trigger-preview--off {
  --x: 53%;
  --y: 17%;
}

.trigger-preview-bar {
  position: absolute;
  top: 8px;
  left: 50%;
  padding: 1px 10px;
  font-size: 11px;
  color: #fff;
  background: rgb(20 10 18 / 72%);
  border-radius: 9px;
  transform: translateX(-50%);
}

.trigger-preview--off .trigger-preview-bar {
  color: #110b0e;
  background: #f9a8d4;
}

.trigger-preview-spot,
.trigger-preview-cursor {
  position: absolute;
  top: var(--y);
  left: var(--x);
}

.trigger-preview-cursor {
  color: #fff;
  filter: drop-shadow(0 1px 2px rgb(0 0 0 / 60%));
}

.trigger-preview-ring {
  position: absolute;
  width: 30px;
  height: 30px;
  margin: -12px 0 0 -12px;
  border: 2px solid #fff;
  border-radius: 50%;
  opacity: 0.9;
  animation: trigger-ring 0.5s cubic-bezier(0.22, 0.9, 0.3, 1) both;
}

.trigger-preview-ring--second {
  width: 48px;
  height: 48px;
  margin: -21px 0 0 -21px;
  opacity: 0.5;
  animation-delay: 0.16s;
}

.trigger-preview-key {
  position: absolute;
  bottom: 10px;
  left: 12px;
  display: grid;
  place-content: center;
  width: 30px;
  height: 28px;
  font-family: inherit;
  font-size: 15px;
  color: #22171d;
  background: #f3ecf0;
  border-radius: 6px;
  box-shadow: 0 2px 0 #b2a7ad;
}

@keyframes trigger-ring {
  from {
    opacity: 0;
    transform: scale(0.2);
  }
}

@media (prefers-reduced-motion: reduce) {
  .trigger-preview-ring {
    animation: none;
  }
}
</style>
