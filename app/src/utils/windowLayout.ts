import type { Resolution, Scaling, WindowOptions, WindowPlacement } from "@/types/Video";

/** In fractions of what contains it */
export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

// Part of the screen's height, larger than life to stay visible in a small drawing
const TITLE_BAR = 0.05;
const FREE_WIDTH = 0.62;
const FULL: Box = { x: 0, y: 0, width: 1, height: 1 };

function ratioOf({ width, height }: Resolution) {
  return width / height;
}

function keepsRatio(scaling: Scaling) {
  return scaling !== "fill" && scaling !== "stretch";
}

function top(placement: WindowPlacement, height: number) {
  const free = 1 - height;
  return { topHalf: 0, bottomHalf: free, center: free / 2, remembered: free * 0.4 }[placement];
}

export function titleBarHeight({ mode }: WindowOptions) {
  return mode === "windowed" ? TITLE_BAR : 0;
}

/** Where the stream window opens on the client's screen */
export function windowBox(options: WindowOptions, stream: Resolution, screen: Resolution): Box {
  if (options.mode === "fullscreen") {
    return FULL;
  }
  const bar = titleBarHeight(options);
  const toHeight = ratioOf(screen) / ratioOf(stream);
  const isHalf = options.placement === "topHalf" || options.placement === "bottomHalf";
  let width = FREE_WIDTH;
  let height = width * toHeight + bar;
  if (isHalf) {
    width = keepsRatio(options.scaling) ? Math.min(1, (0.5 - bar) / toHeight) : 1;
    height = keepsRatio(options.scaling) ? width * toHeight + bar : 0.5;
  }
  const x = options.placement === "remembered" ? (1 - width) * 0.7 : (1 - width) / 2;
  return { x, y: top(options.placement, height), width, height };
}

/** The picture inside the window's content; larger than 1 when its edges are cut */
export function pictureBox(
  options: WindowOptions,
  window: Box,
  stream: Resolution,
  screen: Resolution
): Box {
  const content = {
    width: window.width * screen.width,
    height: (window.height - titleBarHeight(options)) * screen.height,
  };
  if (options.scaling === "stretch") {
    return FULL;
  }
  const across = content.width / stream.width;
  const down = content.height / stream.height;
  const fit = Math.min(across, down);
  const zoom = {
    fit,
    fill: Math.max(across, down),
    // Below 1:1, no whole multiple fits: the picture is reduced
    integer: fit >= 1 ? Math.floor(fit + 0.001) : fit,
    native: 1,
  }[options.scaling];
  const width = (stream.width * zoom) / content.width;
  const height = (stream.height * zoom) / content.height;
  return { x: (1 - width) / 2, y: (1 - height) / 2, width, height };
}
