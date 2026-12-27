import { describe, expect, it } from "vitest";
import { outcomeOf, PACKET_COUNT, pickLosses, SPARE_COUNT } from "@/utils/packets";

describe("packets", () => {
  it("repairs as many losses as there are spares", () => {
    expect(outcomeOf(0)).toBe("whole");
    expect(outcomeOf(SPARE_COUNT)).toBe("repaired");
    expect(outcomeOf(SPARE_COUNT + 1)).toBe("broken");
  });

  it("never loses the same packet twice", () => {
    const first = pickLosses([], 200);
    const second = pickLosses(first, 200);
    expect(new Set([...first, ...second]).size).toBe(PACKET_COUNT);
  });
});
