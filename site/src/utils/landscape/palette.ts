import { clamp, mix } from "@/utils/math";

export type Rgb = [number, number, number];

export interface Palette {
  skyTop: Rgb;
  skyMiddle: Rgb;
  skyLow: Rgb;
  farRidge: Rgb;
  nearRidge: Rgb;
}

interface PaletteStop {
  at: number;
  colors: Palette;
}

function rgb(hex: string): Rgb {
  const value = parseInt(hex.slice(1), 16);
  return [(value >> 16) / 255, ((value >> 8) & 255) / 255, (value & 255) / 255];
}

function palette(top: string, middle: string, low: string, far: string, near: string): Palette {
  return {
    skyTop: rgb(top),
    skyMiddle: rgb(middle),
    skyLow: rgb(low),
    farRidge: rgb(far),
    nearRidge: rgb(near),
  };
}

const STOPS: PaletteStop[] = [
  { at: 0, colors: palette("#0c0610", "#230b28", "#7a1f70", "#43154a", "#14081a") },
  { at: 0.35, colors: palette("#170822", "#5a1760", "#d944b0", "#7d2478", "#200b26") },
  { at: 0.62, colors: palette("#3a0f45", "#a82f96", "#f9a8d4", "#b0479c", "#3d1240") },
  { at: 1, colors: palette("#f8dcea", "#fdeaf4", "#fff8fc", "#efc4dc", "#c98bb4") },
];

function mixRgb(from: Rgb, to: Rgb, amount: number): Rgb {
  return [mix(from[0], to[0], amount), mix(from[1], to[1], amount), mix(from[2], to[2], amount)];
}

/** Colors of the landscape, from 0 (night) to 1 (full daylight). */
export function paletteAt(tone: number): Palette {
  const next = STOPS.findIndex((stop, index) => index > 0 && tone <= stop.at);
  const to = STOPS[next === -1 ? STOPS.length - 1 : next];
  const from = STOPS[STOPS.indexOf(to) - 1];
  const amount = clamp((tone - from.at) / (to.at - from.at));
  return {
    skyTop: mixRgb(from.colors.skyTop, to.colors.skyTop, amount),
    skyMiddle: mixRgb(from.colors.skyMiddle, to.colors.skyMiddle, amount),
    skyLow: mixRgb(from.colors.skyLow, to.colors.skyLow, amount),
    farRidge: mixRgb(from.colors.farRidge, to.colors.farRidge, amount),
    nearRidge: mixRgb(from.colors.nearRidge, to.colors.nearRidge, amount),
  };
}

export function css(color: Rgb, alpha = 1) {
  return `rgb(${color.map(channel => Math.round(channel * 255)).join(" ")} / ${alpha})`;
}
