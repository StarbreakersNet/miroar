import { inject, onMounted, provide, ref, type InjectionKey, type Ref } from "vue";

/** `cover` is the first opaque section: under it, the landscape stops being drawn. */
type Mark = "rise" | "lake" | "dawn" | "cover";

interface LandscapeControls {
  sections: Map<Mark, HTMLElement>;
  /** Connection steps already done, 0 to 4 */
  stepsDone: Ref<number>;
  stepsOpacity: Ref<number>;
  sliderOpacity: Ref<number>;
  /** Delay of the boat's reflection, in milliseconds */
  delay: Ref<number>;
}

const LANDSCAPE: InjectionKey<LandscapeControls> = Symbol("landscape");
const DEFAULT_DELAY = 220;

/** What the page's sections and the landscape behind them tell each other. */
export function provideLandscape() {
  const controls: LandscapeControls = {
    sections: new Map(),
    stepsDone: ref(0),
    stepsOpacity: ref(1),
    sliderOpacity: ref(1),
    delay: ref(DEFAULT_DELAY),
  };
  provide(LANDSCAPE, controls);
  return controls;
}

export function useLandscape() {
  return inject(LANDSCAPE)!;
}

export function useLandscapeMark(
  mark: Mark,
  section: Readonly<Ref<HTMLElement | null>>,
  controls = useLandscape()
) {
  onMounted(() => {
    if (section.value) {
      controls.sections.set(mark, section.value);
    }
  });
}
