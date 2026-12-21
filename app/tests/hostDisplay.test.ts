import { describe, expect, it } from "vitest";
import { shortAddress } from "@/utils/hostDisplay";

describe("shortAddress", () => {
  it("hides the usual port", () => {
    expect(shortAddress("192.168.1.20:47300")).toBe("192.168.1.20");
  });

  it("keeps any other one", () => {
    expect(shortAddress("192.168.1.20:47301")).toBe("192.168.1.20:47301");
  });
});
