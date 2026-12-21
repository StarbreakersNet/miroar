<script setup lang="ts">
import type { HorizonStep } from "@/types/Scene";

const selected = defineModel<string>({ required: true });

const { steps, label } = defineProps<{
  steps: HorizonStep[];
  /** What is being chosen, for screen readers */
  label: string;
}>();
</script>

<template>
  <div :aria-label="label" class="horizon" role="group">
    <button
      v-for="step in steps"
      :key="step.key"
      :aria-pressed="step.key === selected"
      class="horizon-step"
      :class="{ 'horizon-step--lit': step.isLit, 'horizon-step--on': step.key === selected }"
      type="button"
      @click="selected = step.key">
      <span class="horizon-sky">
        <span class="horizon-sun" />
      </span>
      <span class="horizon-label">{{ step.label }}</span>
      <span v-if="step.note" class="horizon-note">{{ step.note }}</span>
    </button>
  </div>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.horizon {
  display: grid;
  grid-auto-columns: minmax(0, 1fr);
  grid-auto-flow: column;
  padding: 4px 0 16px;
}

.horizon-step {
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 0 4px 8px;
  font: inherit;
  color: var(--mr-text-2);
  text-align: center;
  cursor: pointer;
  background: none;
  border: 0;
  border-radius: 10px;

  &:hover {
    color: var(--mr-text);
  }

  &:focus-visible {
    outline: 2px solid var(--mr-primary);
    outline-offset: -2px;
  }
}

.horizon-sky {
  position: relative;
  align-self: stretch;
  height: 46px;
  margin: 0 -4px 9px;
  overflow: hidden;

  // The line is lit step by step
  &::after {
    content: "";
    position: absolute;
    right: 0;
    bottom: 0;
    left: 0;
    height: 2px;
    background: var(--mr-border);
    transition: background-color 0.3s ease;
  }
}

.horizon-sun {
  position: absolute;
  bottom: 0;
  left: 50%;
  width: 34px;
  height: 34px;
  margin-left: -17px;
  background: linear-gradient(180deg, #f9a8d4, #c026d3);
  border-radius: 50%;
  transform: translateY(102%);
  transition: transform 0.5s cubic-bezier(0.22, 0.9, 0.3, 1);
}

// Where the sun would rise
.horizon-sky::before {
  content: "";
  position: absolute;
  bottom: -17px;
  left: 50%;
  width: 34px;
  height: 34px;
  margin-left: -17px;
  border: 1.5px dashed var(--mr-text-3);
  border-radius: 50%;
  opacity: 0.6;
  transition: opacity 0.3s ease;
}

.horizon-step--lit .horizon-sky::before {
  opacity: 0;
}

.horizon-step--lit {
  .horizon-sun {
    transform: translateY(50%);
  }

  .horizon-sky::after {
    background: #d946ef;
  }
}

.horizon-label {
  font-weight: 500;
  line-height: 1.35;
}

.horizon-step--on {
  color: var(--mr-text);

  .horizon-label {
    padding: 2px 10px;
    margin: -2px 0;
    background: color-mix(in srgb, var(--mr-primary) 18%, transparent);
    border-radius: 7px;
  }

  &.horizon-step--lit .horizon-sun {
    transform: translateY(0);
  }
}

.horizon-note {
  margin-top: 2px;
  font-size: 12px;
  color: var(--mr-text-2);
}

@media (prefers-reduced-motion: reduce) {
  .horizon-sun,
  .horizon-sky::before,
  .horizon-sky::after {
    transition: none;
  }
}
</style>
