import { css } from "@/utils/landscape/palette";
import type { Scene } from "@/utils/landscape/renderer";

const PINK = "#f9a8d4";
const MAGENTA = "#c026d3";

function paintBoat(context: CanvasRenderingContext2D, x: number, scale: number) {
  context.save();
  context.translate(x, 0);
  context.scale(scale, scale);
  context.fillStyle = "#260a24";
  context.fill(new Path2D("M-.42 0h.84l.08.17h-1zM-.016 0h.032v1.3h-.032z"));
  context.fillStyle = "#ffedf5";
  context.fill(new Path2D("M.03 .24H.48L.03 1.19z"));
  context.fillStyle = PINK;
  context.fill(new Path2D("M-.03 .24H-.32L-.03 .93z"));
  context.restore();
}

function paintAboveWater(context: CanvasRenderingContext2D, scene: Scene, boatX: number) {
  const { landscape, width, height } = scene;
  const { palette, horizon, sunX, sunY, sunRadius } = landscape;
  const sky = context.createLinearGradient(0, 0, 0, horizon);
  sky.addColorStop(0, css(palette.skyLow));
  sky.addColorStop(0.42, css(palette.skyMiddle));
  sky.addColorStop(1, css(palette.skyTop));
  context.fillStyle = sky;
  context.fillRect(0, 0, width, horizon);

  const disc = context.createLinearGradient(0, sunY - sunRadius, 0, sunY + sunRadius);
  disc.addColorStop(0, landscape.day > 0.5 ? "#fff" : MAGENTA);
  disc.addColorStop(1, landscape.day > 0.5 ? "#fff" : PINK);
  context.fillStyle = disc;
  context.beginPath();
  context.arc(sunX, sunY, sunRadius, 0, Math.PI * 2);
  context.fill();

  context.globalAlpha = landscape.frameAlpha;
  context.strokeStyle = PINK;
  context.lineWidth = Math.max(4, landscape.frameHeight * 0.022);
  context.beginPath();
  const left = sunX - landscape.frameHalfWidth;
  const right = sunX + landscape.frameHalfWidth;
  const radius = Math.min(26, landscape.frameHeight * 0.12);
  context.moveTo(left, 0);
  context.arcTo(left, landscape.frameHeight, sunX, landscape.frameHeight, radius);
  context.arcTo(right, landscape.frameHeight, right, 0, radius);
  context.lineTo(right, 0);
  context.stroke();

  context.globalAlpha = landscape.boatAlpha;
  paintBoat(context, boatX, Math.min(width / 9, height / 7));
  context.globalAlpha = 1;
}

/** The landscape without its ridges, stars and ripples, for browsers without WebGL. */
export function paintLandscape(context: CanvasRenderingContext2D, scene: Scene) {
  const { landscape, width, height, pixelRatio } = scene;
  const { horizon, day } = landscape;

  context.setTransform(pixelRatio, 0, 0, pixelRatio, 0, horizon * pixelRatio);
  context.save();
  context.beginPath();
  context.rect(0, 0, width, height - horizon);
  context.clip();
  paintAboveWater(context, scene, scene.reflectionX);
  context.fillStyle = day > 0.5 ? "rgb(250 219 237 / .5)" : "rgb(23 8 23 / .45)";
  context.fillRect(0, 0, width, height - horizon);
  context.restore();

  context.save();
  context.scale(1, -1);
  context.beginPath();
  context.rect(0, 0, width, horizon);
  context.clip();
  paintAboveWater(context, scene, scene.boatX);
  context.restore();
}
