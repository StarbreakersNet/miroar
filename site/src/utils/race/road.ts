import { mix, ease } from "@/utils/math";

/** Lengths in meters, speeds in meters per second. */
export const SPEED = 58;
export const ROAD_HALF_WIDTH = 5.4;
/** Between two rivals, and between the one being passed and the next */
export const RIVAL_GAP = 95;
const RIVAL_SPEED = 38;
const LANE = 2.7;

interface Wave {
  height: number;
  length: number;
  shift: number;
}

const BENDS: Wave[] = [
  { height: 46, length: 175, shift: 0 },
  { height: 7, length: 71, shift: 1.3 },
];
const HILLS: Wave[] = [
  { height: 3.4, length: 128, shift: 0.6 },
  { height: 1.1, length: 53, shift: 2.1 },
];

function sum(waves: Wave[], of: (wave: Wave) => number) {
  return waves.reduce((total, wave) => total + of(wave), 0);
}

/** Sideways position of the road, `z` meters after the start. */
function bend(z: number) {
  return sum(BENDS, ({ height, length, shift }) => height * Math.sin(z / length + shift));
}

/** Direction of the road: the landscape turns with it. */
export function heading(z: number) {
  return sum(
    BENDS,
    ({ height, length, shift }) => (height / length) * Math.cos(z / length + shift)
  );
}

/** Positive when the road turns right. */
export function curvature(z: number) {
  return sum(
    BENDS,
    ({ height, length, shift }) => (-height / length ** 2) * Math.sin(z / length + shift)
  );
}

export function elevation(z: number) {
  return sum(HILLS, ({ height, length, shift }) => height * Math.sin(z / length + shift));
}

/** Sideways position of the road at `z`, for someone at `from` who looks along it. */
export function roadOffset(from: number, z: number) {
  return bend(z) - bend(from) - heading(from) * (z - from);
}

/** Always the same number from 0 to 1 for an index. */
export function chance(index: number, seed = 0) {
  const value = Math.sin(index * 127.1 + seed * 311.7) * 43758.5453;
  return value - Math.floor(value);
}

export function rivalLane(rival: number) {
  return chance(rival, 5) < 0.5 ? -LANE : LANE;
}

/** The next rival to pass, and its distance from the player's car. */
export function nextRival(seconds: number) {
  const passed = ((SPEED - RIVAL_SPEED) * seconds) / RIVAL_GAP;
  const rival = Math.floor(passed) + 1;
  return { rival, distance: (rival - passed) * RIVAL_GAP };
}

/** The player's car takes the lane that the next rival leaves free. */
export function playerLane(seconds: number) {
  const { rival, distance } = nextRival(seconds);
  const sinceLast = 1 - distance / RIVAL_GAP;
  const change = Math.min(1, Math.max(0, (sinceLast - 0.12) / 0.38));
  return mix(-rivalLane(rival - 1), -rivalLane(rival), ease(change));
}
