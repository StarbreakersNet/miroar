import { onBeforeUnmount, ref, watch } from "vue";

const DURATION_MS = 350;

/** A number that glides to each new value, then rests: nothing runs between two values. */
export function useTween(source: () => number) {
  const shown = ref(source());
  let frame = 0;

  function glide(from: number, target: number) {
    const start = performance.now();
    function step(now: number) {
      const progress = Math.min(1, (now - start) / DURATION_MS);
      shown.value = from + (target - from) * (1 - (1 - progress) ** 3);
      if (progress < 1) {
        frame = requestAnimationFrame(step);
      }
    }
    frame = requestAnimationFrame(step);
  }

  watch(source, target => {
    cancelAnimationFrame(frame);
    const isStill = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (isStill || shown.value === 0) {
      shown.value = target;
    } else {
      glide(shown.value, target);
    }
  });

  onBeforeUnmount(() => cancelAnimationFrame(frame));
  return shown;
}
