import { describe, expect, it } from "vitest";
import { nextRival, playerLane, RIVAL_GAP, rivalLane, roadOffset } from "@/utils/race/road";

const MOMENTS = Array.from({ length: 4000 }, (_, index) => index / 20);

describe("race", () => {
  it("never drives through a rival", () => {
    MOMENTS.forEach(seconds => {
      const { rival, distance } = nextRival(seconds);
      if (distance < 12) {
        expect(playerLane(seconds)).toBeCloseTo(-rivalLane(rival));
      }
      if (RIVAL_GAP - distance < 10) {
        expect(playerLane(seconds)).toBeCloseTo(-rivalLane(rival - 1));
      }
    });
  });

  it("changes lane without jumping", () => {
    MOMENTS.forEach(seconds => {
      expect(Math.abs(playerLane(seconds + 0.05) - playerLane(seconds))).toBeLessThan(0.4);
    });
  });

  it("draws the road straight ahead near the car", () => {
    expect(roadOffset(500, 500)).toBeCloseTo(0);
    expect(Math.abs(roadOffset(500, 505))).toBeLessThan(0.1);
  });
});
