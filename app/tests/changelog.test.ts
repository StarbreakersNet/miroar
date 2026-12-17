import { describe, expect, it } from "vitest";
import { changelogEntry, parseNotes, releaseNotes } from "@/utils/changelog";

const CHANGELOG = `# Changelog

## [Unreleased]

### Fixed

- Something not released yet

## [0.2.0] - 2026-12-20

### Added

- **Virtual display** matching the client, see [the README](https://example.com)
  on two lines

### Fixed

- \`auto_update\` read again

## [0.1.0] - 2026-12-17

### Added

- First version
`;

describe("changelog", () => {
  it("finds the section of a version", () => {
    expect(changelogEntry(CHANGELOG, "0.1.0")?.trim()).toBe("### Added\n\n- First version");
    expect(changelogEntry(CHANGELOG, "Unreleased")).toContain("Something not released yet");
    expect(changelogEntry(CHANGELOG, "0.3.0")).toBeUndefined();
  });

  it("keeps the sections and items as plain text", () => {
    expect(parseNotes(changelogEntry(CHANGELOG, "0.2.0") ?? "")).toEqual([
      {
        title: "Added",
        items: ["Virtual display matching the client, see the README on two lines"],
      },
      { title: "Fixed", items: ["auto_update read again"] },
    ]);
  });

  it("accepts notes without headings and drops empty sections", () => {
    expect(parseNotes("Fixes\n\n### Changed\n")).toEqual([{ title: "", items: ["Fixes"] }]);
  });
});

describe("release notes", () => {
  const base = { current: "0.1.0", checkedAt: null, canInstall: true, releasesUrl: "" };

  it("show the coming update first", () => {
    const info = { ...base, state: "ready" as const, version: "0.2.0", notes: "- New", url: "" };
    expect(releaseNotes(info, CHANGELOG)).toEqual({
      kind: "pending",
      version: "0.2.0",
      sections: [{ title: "", items: ["New"] }],
    });
  });

  it("show the running version otherwise, or the unreleased changes", () => {
    expect(releaseNotes({ ...base, state: "upToDate" }, CHANGELOG)?.kind).toBe("current");
    const dev = releaseNotes({ ...base, current: "0.3.0", state: "idle" }, CHANGELOG);
    expect(dev?.kind).toBe("unreleased");
    expect(dev?.sections[0].items).toEqual(["Something not released yet"]);
  });

  it("fall back to the changelog when the update has no notes", () => {
    const info = { ...base, state: "available" as const, version: "0.2.0", notes: "", url: "" };
    expect(releaseNotes(info, CHANGELOG)?.kind).toBe("current");
  });
});
