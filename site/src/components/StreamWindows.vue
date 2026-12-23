<script setup lang="ts">
import { onUnmounted, ref } from "vue";
import ActionButton from "@/components/ActionButton.vue";
import HostDesktop from "@/components/HostDesktop.vue";
import SwapLabel from "@/components/SwapLabel.vue";
import { useSite } from "@/composables/useSite";

const MESSAGE_MS = 3200;

const { text } = useSite();
const { place, bars, desk } = text.windows;
const isNarrowed = ref(false);
const isBare = ref(false);
const hasMessage = ref(false);
let messageTimer = 0;

function toggleBars() {
  isNarrowed.value = !isNarrowed.value;
}

function toggleDesk() {
  isBare.value = !isBare.value;
}

function hideMessage() {
  hasMessage.value = false;
}

function sendMessage() {
  isNarrowed.value = true;
  hasMessage.value = true;
  clearTimeout(messageTimer);
  messageTimer = window.setTimeout(hideMessage, MESSAGE_MS);
}

onUnmounted(() => clearTimeout(messageTimer));
</script>

<template>
  <section class="stream-windows">
    <h2>{{ text.windows.title }}</h2>

    <div class="stream-windows__row">
      <div>
        <h3>{{ place.title }}</h3>
        <p class="stream-windows__text">{{ place.text }}</p>
      </div>
      <div class="stream-windows__screen" aria-hidden="true">
        <div class="stream-windows__desktop">
          <div class="stream-windows__paper stream-windows__paper--left">
            <i></i>
            <i></i>
            <i></i>
          </div>
          <div class="stream-windows__paper stream-windows__paper--right">
            <i></i>
            <i></i>
            <i></i>
          </div>
          <host-desktop class="stream-windows__stream stream-windows__stream--low" />
        </div>
      </div>
    </div>

    <div class="stream-windows__row">
      <div>
        <h3>{{ bars.title }}</h3>
        <p class="stream-windows__text">{{ bars.text }}</p>
        <div class="stream-windows__actions">
          <action-button tone="magenta" @click="toggleBars()">
            <swap-label :labels="[bars.close, bars.open]" :current="Number(isNarrowed)" />
          </action-button>
          <action-button tone="outline" @click="sendMessage()">{{ bars.message }}</action-button>
        </div>
      </div>
      <div class="stream-windows__screen" aria-hidden="true">
        <div class="stream-windows__desktop">
          <host-desktop
            is-game
            class="stream-windows__stream"
            :class="{ 'stream-windows__stream--narrowed': isNarrowed && !hasMessage }"
            :has-message="hasMessage" />
        </div>
      </div>
    </div>

    <div class="stream-windows__row">
      <div>
        <h3>{{ desk.title }}</h3>
        <p class="stream-windows__text">{{ desk.text }}</p>
        <div class="stream-windows__actions">
          <action-button tone="magenta" @click="toggleDesk()">
            <swap-label :labels="[desk.hide, desk.show]" :current="Number(isBare)" />
          </action-button>
        </div>
      </div>
      <div class="stream-windows__screen" aria-hidden="true">
        <div class="stream-windows__desktop">
          <div class="stream-windows__paper stream-windows__paper--behind">
            <i v-for="line in 9" :key="line"></i>
          </div>
          <host-desktop class="stream-windows__stream" :is-bare="isBare" />
        </div>
      </div>
    </div>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.stream-windows {
  display: grid;
  gap: clamp(60px, 11vh, 120px);
}

.stream-windows__row {
  display: grid;
  grid-template-columns: minmax(0, 5fr) minmax(0, 8fr);
  gap: clamp(28px, 5vw, 80px);
  align-items: center;
}

.stream-windows__text {
  max-width: 30em;
  margin-top: 14px;
}

.stream-windows__actions {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
  margin-top: 22px;
}

.stream-windows__screen {
  aspect-ratio: 16 / 9.6;
  padding: 1.4%;
  border-radius: 14px;
  background: #1a1417;
  box-shadow: 0 26px 60px -20px rgb(107 34 90 / 53%);
}

.stream-windows__desktop {
  position: relative;
  height: 100%;
  overflow: hidden;
  border-radius: 8px;
  background: linear-gradient(160deg, #f7c9df, #d9a2d6 55%, #8f79c4);
}

.stream-windows__stream {
  position: absolute;
  inset: 25% 0 auto;
  clip-path: inset(0);
  transition: clip-path variables.$curtain;
}

.stream-windows__stream--low {
  inset: auto 0 0;
}

.stream-windows__stream--narrowed {
  clip-path: inset(0 25%);
}

.stream-windows__paper {
  position: absolute;
  overflow: hidden;
  padding: 2.4% 3%;
  border-radius: 8px;
  background: #fff;
  box-shadow: 0 6px 24px rgb(80 32 80 / 20%);

  i {
    display: block;
    height: 5px;
    margin-bottom: 9px;
    border-radius: 3px;
    background: variables.$pink-line;

    &:first-child {
      width: 44%;
      height: 11px;
      background: variables.$magenta;
    }

    &:last-child {
      width: 62%;
    }
  }
}

.stream-windows__paper--left {
  top: 6%;
  left: 5%;
  width: 42%;
  height: 36%;
}

.stream-windows__paper--right {
  top: 10%;
  left: 51%;
  width: 44%;
  height: 32%;
}

.stream-windows__paper--behind {
  top: 12%;
  left: 22%;
  width: 56%;
  height: 74%;
}

@media (max-width: variables.$narrow) {
  .stream-windows__row {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
