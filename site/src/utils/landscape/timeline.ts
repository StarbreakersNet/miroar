import { paletteAt, type Palette } from "@/utils/landscape/palette";
import { clamp, ease, mix } from "@/utils/math";

export const STEP_COUNT = 4;
export const NARROW_WIDTH = 1000; // $narrow in variables.scss

/** Where the sections that drive the landscape start, in pixels from the top of the page. */
export interface ScrollMarks {
  rise: number;
  lake: number;
  dawn: number;
}

export interface Viewport {
  width: number;
  /** What scrolls: shorter than the canvas on a phone whose address bar shows */
  height: number;
  canvasHeight: number;
}

/** One moment of the landscape. Lengths in CSS pixels, heights measured up from the horizon. */
export interface Landscape {
  palette: Palette;
  night: number;
  day: number;
  /** From the top of the canvas */
  horizon: number;
  sunRadius: number;
  sunX: number;
  sunY: number;
  frameAlpha: number;
  frameHalfWidth: number;
  frameHeight: number;
  pictureAlpha: number;
  boatAlpha: number;
  /** Morning mist over the shore, once texts pass in front of it */
  mist: number;
  /** Pinned texts leave before the page carries them over the sun */
  stepsOpacity: number;
  sliderOpacity: number;
  /** 0 to 4: connection steps already done */
  steps: number;
}

export function landscapeAt(scroll: number, marks: ScrollMarks, viewport: Viewport): Landscape {
  const { width, height, canvasHeight } = viewport;
  const isNarrow = width <= NARROW_WIDTH;

  function progress(from: number, to: number) {
    return clamp((scroll - from) / (to - from));
  }

  const entering = ease(progress(0, marks.rise));
  const rising = progress(marks.rise, marks.lake - height);
  const toLake = ease(progress(marks.lake - height, marks.lake));
  const day = ease(progress(marks.dawn - height, marks.dawn - height * 0.05));
  const steps = clamp(rising * 4.6, 0, STEP_COUNT);
  const pictureGrowth = ease(clamp((rising - 0.72) / 0.16));
  const frameLeaving = 1 - clamp(toLake * 2.5);

  const nightTone = mix(mix(mix(0, 0.1, entering), 0.36, ease(rising)), 0.6, toLake);
  const nightHorizon = mix(isNarrow ? 0.74 : 0.7, isNarrow ? 0.62 : 0.66, entering);
  const horizon = mix(mix(nightHorizon, 0.64, toLake), 0.86, day) * canvasHeight;

  const baseRadius = Math.min(width * 0.15, canvasHeight * 0.2, 170);
  const sunRadius = mix(baseRadius * (isNarrow ? 0.85 : 1.12), baseRadius * 0.9, entering);
  const nightSunX = mix(
    mix(width * (isNarrow ? 0.5 : 0.74), width * 0.5, entering),
    width * 0.78,
    toLake
  );
  const risen = 1.05 * ease(steps / STEP_COUNT);
  const nightSunY = sunRadius * mix(risen, isNarrow ? 2.7 : 2.3, toLake);

  const pictureHeight = Math.min(
    horizon * (isNarrow ? 0.5 : 0.62),
    (width * (isNarrow ? 0.86 : 0.5) * 9) / 16
  );

  return {
    palette: paletteAt(mix(nightTone, 1, day)),
    night: 1 - clamp(nightTone / 0.28),
    day,
    horizon,
    sunRadius,
    sunX: mix(nightSunX, width * 0.84, day),
    sunY: mix(nightSunY, horizon * 0.86, day),
    frameAlpha: frameLeaving,
    frameHalfWidth: mix(sunRadius * 1.62, (pictureHeight * 8) / 9, pictureGrowth),
    frameHeight: mix(sunRadius * 2.42, pictureHeight, pictureGrowth),
    pictureAlpha: clamp((rising - 0.8) / 0.12) * frameLeaving,
    boatAlpha: clamp(toLake * 2 - 1) * (1 - clamp(day * 2)),
    mist: ease(progress(marks.dawn - height * 0.1, marks.dawn + height * 0.35)),
    stepsOpacity: 1 - clamp(toLake * 6),
    sliderOpacity: 1 - clamp(day * 6),
    steps,
  };
}
