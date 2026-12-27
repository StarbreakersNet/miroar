<script setup lang="ts">
import { onMounted, onUnmounted, useTemplateRef } from "vue";
import { useSite } from "@/composables/useSite";
import { halveChroma } from "@/utils/chroma";
import { clamp } from "@/utils/math";

const ZOOM = 9;
const LINE_HEIGHT = 20;
const COLUMN_WIDTH = 460;
const PADDING = 18;
const BACKGROUNDS = ["#17226e", "#1d1466", "#3a0f45"];
const COLORS = ["#ff3b3b", "#35e0f0", "#ff5ad1", "#ffd23f", "#ff8a3b", "#6fe06f"];

const { text } = useSite();
const stripRef = useTemplateRef("stripRef");
const sharpRef = useTemplateRef("sharpRef");
const lensRef = useTemplateRef("lensRef");

let blurred: HTMLCanvasElement | null = null;
let observer: ResizeObserver | null = null;
let width = 0;
let height = 0;
let lensSize = 0;

function drawColumn(context: CanvasRenderingContext2D, column: number, columnWidth: number) {
  const words = text.pixels.sample.split(" ");
  const left = column * columnWidth;
  const spaceWidth = context.measureText(" ").width;
  let x = left + PADDING;
  let y = PADDING + 12;
  context.fillStyle = BACKGROUNDS[column % BACKGROUNDS.length];
  context.fillRect(left, 0, columnWidth + 1, height);
  for (let index = 0; y < height + LINE_HEIGHT; index++) {
    const word = words[index % words.length];
    const wordWidth = context.measureText(word).width;
    if (x + wordWidth > left + columnWidth - PADDING) {
      x = left + PADDING;
      y += LINE_HEIGHT;
    }
    context.fillStyle = COLORS[(index + column) % COLORS.length];
    context.fillText(word, x, y);
    x += wordWidth + spaceWidth;
  }
}

function drawText(canvas: HTMLCanvasElement) {
  const context = canvas.getContext("2d", { willReadFrequently: true })!;
  const columns = Math.max(1, Math.round(width / COLUMN_WIDTH));
  canvas.width = width;
  canvas.height = height;
  context.font = '14px ui-monospace, Menlo, Consolas, "DejaVu Sans Mono", monospace';
  for (let column = 0; column < columns; column++) {
    drawColumn(context, column, Math.ceil(width / columns));
  }
  return context.getImageData(0, 0, width, height);
}

function moveLens(x: number, y: number) {
  const lens = lensRef.value!;
  const context = lens.getContext("2d")!;
  const seen = lensSize / ZOOM;
  const left = Math.round(clamp(x - seen / 2, 0, width - seen));
  const top = Math.round(clamp(y - seen / 2, 0, height - seen));
  const half = lens.width / 2;
  context.imageSmoothingEnabled = false;
  context.drawImage(sharpRef.value!, left, top, seen / 2, seen, 0, 0, half, lens.height);
  context.drawImage(blurred!, left + seen / 2, top, seen / 2, seen, half, 0, half, lens.height);
  const lensX = clamp(x - lensSize / 2, -lensSize * 0.2, width - lensSize * 0.8);
  lens.parentElement!.style.transform = `translate(${lensX}px, ${y - lensSize / 2}px)`;
}

function refresh() {
  const strip = stripRef.value!;
  if (strip.clientWidth !== width) {
    width = strip.clientWidth;
    height = strip.clientHeight;
    // An even number of source pixels, so that both halves of the lens show whole ones
    lensSize = Math.round((Math.min(height * 0.88, width * 0.8) / ZOOM) * 0.5) * 2 * ZOOM;

    const picture = drawText(sharpRef.value!);
    blurred = document.createElement("canvas");
    blurred.width = width;
    blurred.height = height;
    blurred.getContext("2d")!.putImageData(new ImageData(halveChroma(picture), width), 0, 0);

    const lens = lensRef.value!;
    lens.width = lens.height = Math.round(lensSize * devicePixelRatio);
    lens.parentElement!.style.width = `${lensSize}px`;
    moveLens(width * 0.5, height * 0.5);
  }
}

function followPointer(event: PointerEvent) {
  const box = stripRef.value!.getBoundingClientRect();
  moveLens(event.clientX - box.left, event.clientY - box.top);
}

onMounted(() => {
  observer = new ResizeObserver(refresh);
  observer.observe(stripRef.value!);
});

onUnmounted(() => observer?.disconnect());
</script>

<template>
  <section id="picture">
    <h2>{{ text.pixels.title }}</h2>
    <p class="pixel-loupe__text">{{ text.pixels.text }}</p>
    <figure class="pixel-loupe__figure">
      <div
        ref="stripRef"
        class="pixel-loupe__strip"
        role="img"
        :aria-label="text.pixels.alt"
        @pointermove="followPointer($event)">
        <canvas ref="sharpRef" class="pixel-loupe__canvas"></canvas>
        <div class="pixel-loupe__lens">
          <canvas ref="lensRef" class="pixel-loupe__zoom"></canvas>
          <span class="pixel-loupe__label">{{ text.pixels.sharp }}</span>
          <span class="pixel-loupe__label pixel-loupe__label--right">
            {{ text.pixels.blurred }}
          </span>
        </div>
      </div>
      <figcaption class="pixel-loupe__hint">{{ text.pixels.hint }}</figcaption>
    </figure>
  </section>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.pixel-loupe__text {
  margin-top: 16px;
  font-size: 20px;
}

.pixel-loupe__figure {
  margin-top: clamp(28px, 5vh, 48px);
}

.pixel-loupe__strip {
  position: relative;
  height: clamp(340px, 56vh, 480px);
  overflow: hidden;
  border-radius: 14px;
  background: #10181d;
  cursor: none;
  touch-action: pan-y;
}

.pixel-loupe__canvas {
  position: absolute;
  inset: 0 auto auto 0;
}

.pixel-loupe__lens {
  position: absolute;
  top: 0;
  left: 0;
  aspect-ratio: 1;
  overflow: hidden;
  border-radius: 50%;
  box-shadow:
    0 0 0 5px variables.$pink,
    0 20px 50px rgb(0 0 0 / 60%);

  &::after {
    content: "";
    position: absolute;
    inset: 0 auto 0 calc(50% - 1.5px);
    width: 3px;
    background: variables.$pink;
  }
}

.pixel-loupe__zoom {
  display: block;
  width: 100%;
  height: 100%;
}

.pixel-loupe__label {
  position: absolute;
  right: calc(50% + 12px);
  bottom: 13%;
  padding: 1px 10px;
  border-radius: 6px;
  background: variables.$pink;
  color: variables.$ink;
  font-weight: 600;
}

.pixel-loupe__label--right {
  right: auto;
  left: calc(50% + 12px);
}

.pixel-loupe__hint {
  margin-top: 12px;
}
</style>
