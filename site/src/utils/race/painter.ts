import { css, type Rgb } from "@/utils/landscape/palette";
import { mix } from "@/utils/math";
import {
  chance,
  curvature,
  elevation,
  heading,
  nextRival,
  playerLane,
  RIVAL_GAP,
  rivalLane,
  ROAD_HALF_WIDTH,
  roadOffset,
  SPEED,
} from "@/utils/race/road";

const SEGMENT = 4;
const SEGMENT_COUNT = 78;
const NEAREST = 1.5;
const CAMERA_HEIGHT = 2.5;
/** From the camera to the player's car */
const PLAYER_DISTANCE = 5.4;
const HORIZON = 0.45;
const ZOOM = 0.95;
const SHARP_BEND = 0.0011;
const RIVAL_COLORS = ["#e8505b", "#3ab7bf", "#f7f3e8", "#7a5cc7"];

const HAZE: Rgb = [0.98, 0.8, 0.6];

interface Bands {
  sand: string[];
  road: string[];
  curb: string[];
  line: string[];
}

function faded(color: Rgb) {
  return Array.from({ length: SEGMENT_COUNT + 1 }, (_, index) => {
    const haze = (index / SEGMENT_COUNT) ** 1.5 * 0.92;
    return css([
      mix(color[0], HAZE[0], haze),
      mix(color[1], HAZE[1], haze),
      mix(color[2], HAZE[2], haze),
    ]);
  });
}

const BANDS: Bands[] = [
  {
    sand: faded([0.83, 0.52, 0.28]),
    road: faded([0.27, 0.25, 0.3]),
    curb: faded([0.93, 0.31, 0.29]),
    line: faded([1, 0.92, 0.78]),
  },
  {
    sand: faded([0.79, 0.47, 0.25]),
    road: faded([0.24, 0.22, 0.27]),
    curb: faded([1, 0.95, 0.88]),
    line: faded([0.24, 0.22, 0.27]),
  },
];

/** A point of the road on the picture. `scale`: pixels per meter at this distance. */
interface Spot {
  x: number;
  y: number;
  scale: number;
}

interface View {
  context: CanvasRenderingContext2D;
  width: number;
  height: number;
  seconds: number;
  /** Position of the camera along the road, and across it */
  z: number;
  across: number;
}

function spotAt({ width, height, z: from, across }: View, z: number, lane = 0): Spot {
  const scale = (height * ZOOM) / (z - from);
  const drop = CAMERA_HEIGHT + elevation(from) - elevation(z);
  return {
    x: width / 2 + (roadOffset(from, z) + lane - across) * scale,
    y: height * HORIZON + drop * scale,
    scale,
  };
}

/** On a whole pixel: two pieces of road that share this edge leave no line between them. */
function edgeAt(view: View, z: number): Spot {
  const spot = spotAt(view, z);
  return { ...spot, y: Math.round(spot.y) };
}

function paintSky({ context, width, height, z }: View) {
  const horizon = height * HORIZON;
  const sky = context.createLinearGradient(0, 0, 0, horizon * 1.25);
  sky.addColorStop(0, "#1d5f80");
  sky.addColorStop(0.5, "#6fbcc0");
  sky.addColorStop(0.85, "#ffdf9f");
  sky.addColorStop(1, "#facc99");
  context.fillStyle = sky;
  context.fillRect(0, 0, width, height);

  const turn = heading(z) * height * ZOOM;
  const sunX = width * 0.66 - turn;
  const sunY = horizon * 0.62;
  const glow = context.createRadialGradient(sunX, sunY, 0, sunX, sunY, height * 0.42);
  glow.addColorStop(0, "rgb(255 246 216 / .75)");
  glow.addColorStop(0.35, "rgb(255 246 216 / .28)");
  glow.addColorStop(1, "rgb(255 246 216 / 0)");
  context.fillStyle = glow;
  context.fillRect(0, 0, width, height);
  context.fillStyle = "#fff8e0";
  context.beginPath();
  context.arc(sunX, sunY, height * 0.066, 0, Math.PI * 2);
  context.fill();

  paintRidge(z, 0.2, 5.2, "#5aa5a8");
  paintRidge(z, 0.12, 9.1, "#3a8389");

  function paintRidge(position: number, tall: number, seed: number, color: string) {
    const left = heading(position) * height * ZOOM * (1 + tall);
    const base = height * (HORIZON + 0.12);
    context.fillStyle = color;
    context.beginPath();
    context.moveTo(0, base);
    for (let step = 0; step <= 64; step++) {
      const x = (step / 64) * width;
      const at = (x + left) / height;
      const peaks =
        Math.abs(Math.sin(at * 2.3 + seed)) * 0.6 +
        Math.abs(Math.sin(at * 5.7 + seed * 2)) * 0.3 +
        Math.abs(Math.sin(at * 13.1 + seed * 3)) * 0.1;
      context.lineTo(x, height * (HORIZON - tall * peaks + 0.012));
    }
    context.lineTo(width, base);
    context.fill();
  }
}

function paintBand(
  context: CanvasRenderingContext2D,
  near: Spot,
  far: Spot,
  from: number,
  to: number
) {
  context.beginPath();
  context.moveTo(near.x + from * near.scale, near.y);
  context.lineTo(near.x + to * near.scale, near.y);
  context.lineTo(far.x + to * far.scale, far.y);
  context.lineTo(far.x + from * far.scale, far.y);
  context.fill();
}

function paintGround(view: View, index: number, near: Spot, far: Spot) {
  const { context, width } = view;
  const distance = index - Math.floor(view.z / SEGMENT);
  const colors = BANDS[Math.floor(index / 2) % 2];
  const edge = ROAD_HALF_WIDTH;
  context.fillStyle = BANDS[Math.floor(index / 3) % 2].sand[distance];
  context.fillRect(0, far.y, width, Math.max(0, near.y - far.y) + 1);
  context.fillStyle = colors.curb[distance];
  paintBand(context, near, far, -edge - 0.75, edge + 0.75);
  context.fillStyle = colors.road[distance];
  paintBand(context, near, far, -edge, edge);
  context.fillStyle = BANDS[0].line[distance];
  paintBand(context, near, far, -edge + 0.3, -edge + 0.5);
  paintBand(context, near, far, edge - 0.5, edge - 0.3);
  context.fillStyle = colors.line[distance];
  paintBand(context, near, far, -0.13, 0.13);
}

function paintCactus(context: CanvasRenderingContext2D) {
  context.strokeStyle = "#2f6b4f";
  context.lineCap = "round";
  context.lineJoin = "round";
  context.lineWidth = 0.55;
  context.stroke(new Path2D("M0 0V-3.6M0-1.3H-1.1V-2.5M0-1.8H1.1V-3"));
}

function paintRock(context: CanvasRenderingContext2D) {
  context.fillStyle = "#9c4f2c";
  context.fill(new Path2D("M-1.7 0l.5-1.1 1-.6 1.2.5.8 1.2z"));
  context.fillStyle = "#c26a3b";
  context.fill(new Path2D("M-1.7 0l.5-1.1 1-.6.2 1-.6.7z"));
}

function paintArrows(context: CanvasRenderingContext2D, direction: number) {
  context.scale(direction, 1);
  context.fillStyle = "#4a3a3a";
  context.fillRect(-0.9, -1, 0.16, 1);
  context.fillRect(0.74, -1, 0.16, 1);
  context.fillStyle = "#b9303a";
  context.fillRect(-1.3, -2.3, 2.6, 1.4);
  context.fillStyle = "#fff4e2";
  context.fill(new Path2D("M-.95-2.1h.4l.5.5-.5.5h-.4l.5-.5zM-.1-2.1h.4l.5.5-.5.5h-.4l.5-.5z"));
}

/** Draws with `paint` in meters, the feet of the object at 0, y going down. */
function stand(context: CanvasRenderingContext2D, { x, y, scale }: Spot, paint: () => void) {
  context.save();
  context.translate(x, y);
  context.scale(scale, scale);
  paint();
  context.restore();
}

function paintRoadside(view: View, index: number) {
  const { context, z } = view;
  const at = index * SEGMENT;
  const turn = curvature(at);
  if (at - z > NEAREST) {
    if (Math.abs(turn) > SHARP_BEND && index % 4 === 0) {
      const direction = Math.sign(turn);
      const spot = spotAt(view, at, -direction * (ROAD_HALF_WIDTH + 2.6));
      stand(context, spot, () => paintArrows(context, direction));
    }
    [-1, 1].forEach((side, seed) => {
      if (chance(index, seed) < 0.3) {
        const lane = side * (ROAD_HALF_WIDTH + 6 + chance(index, seed + 2) * 26);
        const isCactus = chance(index, seed + 4) < 0.6;
        const spot = spotAt(view, at, lane);
        spot.scale *= 0.8 + chance(index, seed + 6) * 0.7;
        stand(context, spot, () => (isCactus ? paintCactus(context) : paintRock(context)));
      }
    });
  }
}

const CAR_BODY = new Map<string, Path2D>();

function shape(path: string) {
  const known = CAR_BODY.get(path) ?? new Path2D(path);
  CAR_BODY.set(path, known);
  return known;
}

/** Seen from behind, 128 units wide for 2.1 meters. */
function paintCar(
  context: CanvasRenderingContext2D,
  color: string,
  lean: number,
  isBraking = false
) {
  context.scale(2.1 / 128, 2.1 / 128);
  context.fillStyle = "rgb(20 8 20 / .42)";
  context.beginPath();
  context.ellipse(0, 1, 76, 9, 0, 0, Math.PI * 2);
  context.fill();

  context.fillStyle = "#17141a";
  context.fill(shape("M-61-24h25V1q0 4-4 4h-17q-4 0-4-4zM36-24h25V1q0 4-4 4H40q-4 0-4-4z"));

  context.rotate(lean);
  context.fillStyle = color;
  context.fill(shape("M-66-14q-2-27 13-34l15-27q38-9 76 0l15 27q15 7 13 34z"));
  // Light on the roof and the bonnet, shade at the bottom
  const light = context.createLinearGradient(0, -80, 0, -8);
  light.addColorStop(0, "rgb(255 255 255 / .45)");
  light.addColorStop(0.45, "rgb(255 255 255 / 0)");
  light.addColorStop(1, "rgb(60 0 20 / .5)");
  context.fillStyle = light;
  context.fill(shape("M-66-14q-2-27 13-34l15-27q38-9 76 0l15 27q15 7 13 34z"));
  context.fillStyle = "#14303a";
  context.fill(shape("M-42-49l10-20q32-6 64 0l10 20z"));
  context.fillStyle = "rgb(160 230 235 / .4)";
  context.fill(shape("M-38-50l9-17q10-2 18-2.500l-12 19.500z"));
  context.fillStyle = color;
  context.fill(shape("M-64-58h128v7H-64zM-50-52h6v8h-6zM44-52h6v8h-6z"));
  context.fillStyle = "rgb(30 0 20 / .3)";
  context.fill(shape("M-64-53h128v2H-64z"));
  context.fillStyle = "#231820";
  context.fill(shape("M-64-16H64v8q0 4-4 4H-60q-4 0-4-4zM-30-34h60v12h-60z"));
  context.fillStyle = isBraking ? "#ff5a4d" : "#d92b34";
  context.fill(shape("M-60-38h26v9h-24zM60-38H34v9h24z"));
  context.fillStyle = "#ffd6c8";
  context.fill(shape("M-56-36h9v4h-9zM47-36h9v4h-9z"));
  context.fillStyle = "#8c8790";
  context.fill(shape("M-26-10h12v5h-12zM14-10h12v5H14z"));
}

function paintDust({ context, seconds }: View, spot: Spot, lean: number) {
  for (let puff = 0; puff < 14; puff++) {
    const age = (seconds * 2.6 + chance(puff, 8)) % 1;
    const side = puff % 2 ? 1 : -1;
    const x = spot.x + (side * (0.75 + age * 0.5) - lean * 9 * age) * spot.scale;
    context.fillStyle = `rgb(246 205 160 / ${0.2 * (1 - age)})`;
    context.beginPath();
    context.arc(x, spot.y + age * 0.16 * spot.scale, (0.05 + age * 0.24) * spot.scale, 0, 7);
    context.fill();
  }
}

function paintSpeed({ context, width, height, seconds }: View, turn: number) {
  const radius = height * 0.085;
  const speed = 214 - Math.abs(turn) * 14000 + Math.sin(seconds * 1.7) * 3;
  const start = Math.PI * 0.8;
  const sweep = Math.PI * 1.4;
  context.save();
  context.translate(width - radius * 1.55, height - radius * 1.45);
  context.fillStyle = "rgb(24 14 30 / .55)";
  context.beginPath();
  context.arc(0, 0, radius * 1.3, 0, Math.PI * 2);
  context.fill();
  context.lineWidth = radius * 0.16;
  context.lineCap = "round";
  context.strokeStyle = "rgb(255 255 255 / .22)";
  context.beginPath();
  context.arc(0, 0, radius, start, start + sweep);
  context.stroke();
  context.strokeStyle = "#ffe08a";
  context.beginPath();
  context.arc(0, 0, radius, start, start + sweep * (speed / 260));
  context.stroke();
  context.fillStyle = "#fff";
  context.font = `600 ${radius * 0.72}px "Jost Variable", sans-serif`;
  context.textAlign = "center";
  context.fillText(String(Math.round(speed)), 0, radius * 0.26);
  context.restore();
}

/** One picture of the game. The same moment always gives the same picture, on every canvas. */
export function paintRace(
  context: CanvasRenderingContext2D,
  width: number,
  height: number,
  seconds: number
) {
  const lane = playerLane(seconds);
  const z = seconds * SPEED;
  const view: View = { context, width, height, seconds, z, across: lane * 0.62 };
  const { rival, distance } = nextRival(seconds);
  const first = Math.floor(z / SEGMENT);
  const playerZ = z + PLAYER_DISTANCE;

  paintSky(view);
  let far = edgeAt(view, (first + SEGMENT_COUNT) * SEGMENT);
  context.fillStyle = css(HAZE);
  context.fillRect(0, far.y, width, height - far.y);
  for (let index = first + SEGMENT_COUNT - 1; index >= first; index--) {
    const near = edgeAt(view, Math.max(index * SEGMENT, z + NEAREST));
    paintGround(view, index, near, far);
    paintRoadside(view, index);
    far = near;
    // -1: the rival just passed is still beside the player's car
    for (let ahead = -1; ahead < 4; ahead++) {
      const at = playerZ + distance + ahead * RIVAL_GAP;
      if (Math.floor(at / SEGMENT) === index && at > playerZ) {
        paintRival(rival + ahead, at);
      }
    }
  }

  const turn = curvature(playerZ);
  const steering = (playerLane(seconds + 0.12) - playerLane(seconds - 0.12)) / 0.24;
  const lean = turn * -18 - steering * 0.008;
  const spot = spotAt(view, playerZ, lane);
  spot.y += Math.sin(seconds * 31) * spot.scale * 0.008;
  paintDust(view, spot, lean);
  stand(context, spot, () => paintCar(context, "#ffb52e", lean));
  const passing = playerZ + distance - RIVAL_GAP;
  if (passing > z + NEAREST) {
    paintRival(rival - 1, passing);
  }
  paintSpeed(view, turn);

  function paintRival(number: number, at: number) {
    const color = RIVAL_COLORS[((number % 4) + 4) % 4];
    stand(context, spotAt(view, at, rivalLane(number)), () =>
      paintCar(context, color, curvature(at) * -14, Math.abs(curvature(at)) > SHARP_BEND)
    );
  }
}
