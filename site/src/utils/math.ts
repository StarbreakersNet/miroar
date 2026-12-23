export function mix(from: number, to: number, amount: number) {
  return from + (to - from) * amount;
}

export function clamp(value: number, min = 0, max = 1) {
  return Math.min(max, Math.max(min, value));
}

export function ease(amount: number) {
  return amount * amount * (3 - 2 * amount);
}
