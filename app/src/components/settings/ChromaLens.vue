<script setup lang="ts">
import { onMounted, useTemplateRef, watch } from "vue";
import type { ChromaSampling } from "@/types/Video";

const { chroma } = defineProps<{ chroma: ChromaSampling }>();

const SIZE = 38;
const LINES = [
  { text: "let", x: 7, y: 14, color: "#ff5fa8" },
  { text: "x", x: 28, y: 14, color: "#5fe3ff" },
  { text: "= 42", x: 6, y: 25, color: "#ffd166" },
];

const canvasRef = useTemplateRef<HTMLCanvasElement>("canvasRef");

// One color for four pixels, as 4:2:0 does: the brightness stays sharp, the colors spill over
function shareColors({ data }: ImageData) {
  for (let y = 0; y < SIZE; y += 2) {
    for (let x = 0; x < SIZE; x += 2) {
      const block = [0, 4, SIZE * 4, SIZE * 4 + 4].map(offset => (y * SIZE + x) * 4 + offset);
      const lights = block.map(
        at => 0.2126 * data[at] + 0.7152 * data[at + 1] + 0.0722 * data[at + 2]
      );
      const blue = block.reduce((sum, at, index) => sum + data[at + 2] - lights[index], 0) / 4;
      const red = block.reduce((sum, at, index) => sum + data[at] - lights[index], 0) / 4;
      block.forEach((at, index) => {
        data[at] = lights[index] + red;
        data[at + 1] = lights[index] - (0.2126 * red + 0.0722 * blue) / 0.7152;
        data[at + 2] = lights[index] + blue;
      });
    }
  }
}

function draw() {
  const context = canvasRef.value?.getContext("2d", { willReadFrequently: true });
  if (context) {
    context.fillStyle = "#1c1030";
    context.fillRect(0, 0, SIZE, SIZE);
    context.font = "600 10px ui-monospace, Menlo, Consolas, monospace";
    for (const { text, x, y, color } of LINES) {
      context.fillStyle = color;
      context.fillText(text, x, y);
    }
    if (chroma === "yuv420") {
      const pixels = context.getImageData(0, 0, SIZE, SIZE);
      shareColors(pixels);
      context.putImageData(pixels, 0, 0);
    }
  }
}

onMounted(draw);
watch(() => chroma, draw);
</script>

<template>
  <canvas ref="canvasRef" class="chroma-lens" :height="SIZE" :width="SIZE" />
</template>

<style lang="scss" scoped>
.chroma-lens {
  display: block;
  width: 100%;
  height: 100%;
  image-rendering: pixelated;
}
</style>
