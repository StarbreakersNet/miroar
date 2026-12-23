export const COLUMNS = 20;
export const ROWS = 14;
export const PACKET_COUNT = COLUMNS * ROWS;
/** 10% of the packets, the host's default */
export const SPARE_COUNT = 28;

export type Outcome = "whole" | "repaired" | "broken";

export function outcomeOf(lostCount: number): Outcome {
  if (lostCount === 0) {
    return "whole";
  }
  return lostCount <= SPARE_COUNT ? "repaired" : "broken";
}

/** `count` packets among those that are not lost yet. */
export function pickLosses(lost: number[], count: number, random = Math.random) {
  const remaining = Array.from({ length: PACKET_COUNT }, (_, packet) => packet).filter(
    packet => !lost.includes(packet)
  );
  return Array.from(
    { length: Math.min(count, remaining.length) },
    () => remaining.splice(Math.floor(random() * remaining.length), 1)[0]
  );
}
