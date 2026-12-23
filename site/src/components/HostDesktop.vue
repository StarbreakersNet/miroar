<script setup lang="ts">
import RaceGame from "@/components/RaceGame.vue";

const {
  isGame = false,
  isBare = false,
  hasMessage = false,
} = defineProps<{
  /** A 16:9 game fills the height, between two black bars */
  isGame?: boolean;
  isBare?: boolean;
  hasMessage?: boolean;
}>();
</script>

<template>
  <div
    class="host-desktop"
    :class="{ 'host-desktop--bare': isBare, 'host-desktop--message': hasMessage }"
    aria-hidden="true">
    <template v-if="isGame">
      <div class="host-desktop__game"><race-game /></div>
    </template>
    <template v-else>
      <svg class="host-desktop__wallpaper" viewBox="0 0 320 90" preserveAspectRatio="none">
        <rect width="320" height="90" fill="#114b57" />
        <path d="M0 60C50 20 90 80 150 46S250 6 320 38v52H0z" fill="#1c7c84" />
        <path d="M0 78C60 46 110 92 180 66s90-26 140-8v32H0z" fill="#3aa89a" />
        <path d="M120 90c40-26 80-10 110-18s60-8 90 0v18z" fill="#f4b860" />
      </svg>
      <div class="host-desktop__taskbar">
        <i></i>
        <i></i>
        <i></i>
        <i></i>
      </div>
      <div class="host-desktop__window host-desktop__window--code">
        <svg viewBox="0 0 330 200" preserveAspectRatio="xMinYMin meet">
          <g fill="none" stroke-width="7" stroke-linecap="round">
            <path stroke="#ff8f6b" d="M14 24h26M34 62h22M34 84h30M34 122h42" />
            <path stroke="#58d6c9" d="M54 24h58M70 62h34M116 84h64M90 122h72" />
            <path stroke="#c9d7dc" d="M126 24h70M118 62h118M78 84h24M194 84h40M176 122h20" />
            <path stroke="#6d828b" d="M34 43h150" />
            <path stroke="#f4d35e" d="M250 62h22M54 141h36M54 160h52" />
            <path stroke="#c9d7dc" d="M104 141h96M120 160h52M34 179h12" />
          </g>
        </svg>
      </div>
      <div class="host-desktop__window host-desktop__window--game"><race-game /></div>
      <div class="host-desktop__window host-desktop__window--chat">
        <b></b>
        <b></b>
        <b></b>
        <b></b>
        <b></b>
      </div>
    </template>
    <div class="host-desktop__message">
      <i></i>
      <i></i>
    </div>
  </div>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

// Every size is in cqw: the 32:9 desktop scales with its box
.host-desktop {
  position: relative;
  container-type: inline-size;
  width: 100%;
  aspect-ratio: 32 / 9;
  overflow: hidden;
}

.host-desktop__wallpaper {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  clip-path: inset(0);
  transition: clip-path variables.$curtain;
}

.host-desktop--bare .host-desktop__wallpaper {
  clip-path: inset(0 50%);
}

.host-desktop__taskbar {
  position: absolute;
  inset: 0 auto 0 0;
  display: flex;
  flex-direction: column;
  gap: 0.75cqw;
  align-items: center;
  width: 2.6cqw;
  padding: 0.9cqw 0;
  background: #0c2229;

  i {
    width: 1.25cqw;
    height: 1.25cqw;
    border-radius: 0.3cqw;
    background: #f4b860;

    &:nth-child(2) {
      background: #58d6c9;
    }

    &:nth-child(3) {
      background: #ff8f6b;
    }

    &:nth-child(4) {
      background: #c9d7dc;
    }
  }
}

.host-desktop__window {
  position: absolute;
  overflow: hidden;
  border-radius: 0.6cqw;
  box-shadow: 0 0.5cqw 1.6cqw rgb(0 0 0 / 45%);

  :deep(svg) {
    display: block;
    width: 100%;
    height: 100%;
  }
}

.host-desktop__window--code {
  top: 2.6cqw;
  left: 5.2cqw;
  width: 32cqw;
  height: 21cqw;
  background: #10181d;
}

.host-desktop__window--game {
  top: 3.6cqw;
  left: 40.5cqw;
  width: 34cqw;
  height: 19.2cqw;
}

.host-desktop__window--chat {
  top: 2.2cqw;
  left: 77.8cqw;
  display: flex;
  flex-direction: column;
  gap: 1cqw;
  width: 19.6cqw;
  height: 19cqw;
  padding: 1.6cqw 1.2cqw;
  background: #f5f8f8;

  b {
    width: 62%;
    height: 2.2cqw;
    border-radius: 0.8cqw;
    background: #dfe9ea;

    &:nth-child(even) {
      align-self: end;
      width: 70%;
      background: #1c7c84;
    }

    &:nth-child(4) {
      width: 44%;
    }
  }
}

.host-desktop__game {
  display: flex;
  justify-content: center;
  height: 100%;
  background: #000;

  :deep(svg) {
    height: 100%;
    aspect-ratio: 16 / 9;
  }
}

.host-desktop__message {
  position: absolute;
  right: 1cqw;
  bottom: 1.2cqw;
  display: grid;
  gap: 0.9cqw;
  width: 17cqw;
  padding: 1.3cqw;
  border-radius: 0.8cqw;
  background: #f5f8f8;
  transform: translateX(120%);
  transition: transform 0.45s cubic-bezier(0.2, 0.8, 0.2, 1);

  i {
    width: 50%;
    height: 0.9cqw;
    border-radius: 0.5cqw;
    background: #1c7c84;

    &:last-child {
      width: 85%;
      background: #b9c9cc;
    }
  }
}

.host-desktop--message .host-desktop__message {
  transform: none;
}
</style>
