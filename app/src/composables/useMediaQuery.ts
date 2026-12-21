import { onBeforeUnmount, onMounted, ref } from "vue";

export function useMediaQuery(query: string) {
  const list = window.matchMedia(query);
  const matches = ref(list.matches);

  function update() {
    matches.value = list.matches;
  }

  onMounted(() => list.addEventListener("change", update));
  onBeforeUnmount(() => list.removeEventListener("change", update));
  return matches;
}
