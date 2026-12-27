import { afterEach, describe, expect, it, vi } from "vitest";
import { openPreferredPage } from "@/utils/language";

interface Visit {
  languages: string[];
  picked?: string;
  referrer?: string;
  isStorageBlocked?: boolean;
}

function visit({ languages, picked, referrer = "", isStorageBlocked = false }: Visit) {
  const replace = vi.fn();
  vi.stubGlobal("navigator", { languages });
  vi.stubGlobal("document", { referrer, documentElement: { style: {} } });
  vi.stubGlobal("location", {
    origin: "https://site.test",
    search: "?from=mail",
    hash: "#download",
    replace,
  });
  vi.stubGlobal("localStorage", {
    getItem() {
      if (isStorageBlocked) {
        throw new Error("blocked");
      }
      return picked ?? null;
    },
  });
  openPreferredPage("language", "/", ["en", "fr"]);
  return replace.mock.calls[0]?.[0];
}

afterEach(() => vi.unstubAllGlobals());

describe("language of the main page", () => {
  const FRENCH = "/fr/?from=mail#download";

  it("follows the browser's first known language", () => {
    expect(visit({ languages: ["fr-CA", "en"] })).toBe(FRENCH);
    expect(visit({ languages: ["de", "fr"] })).toBe(FRENCH);
    expect(visit({ languages: ["en-GB", "fr"] })).toBeUndefined();
    expect(visit({ languages: ["de"] })).toBeUndefined();
  });

  it("puts the picked language first", () => {
    expect(visit({ languages: ["fr"], picked: "en" })).toBeUndefined();
    expect(visit({ languages: ["en"], picked: "fr" })).toBe(FRENCH);
    expect(visit({ languages: ["fr"], picked: "unknown" })).toBe(FRENCH);
  });

  it("lets a visitor leave the French page when storage is blocked", () => {
    const blocked = { languages: ["fr"], isStorageBlocked: true };
    expect(visit(blocked)).toBe(FRENCH);
    expect(visit({ ...blocked, referrer: "https://site.test/fr/" })).toBeUndefined();
    expect(visit({ ...blocked, referrer: "https://other.test/fr/" })).toBe(FRENCH);
  });
});
