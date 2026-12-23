import { describe, expect, it } from "vitest";
import { changelogEntry, parseNotes, releaseNotes } from "@/utils/changelog";

const ENGLISH = `# Changelog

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

const FRENCH = `# Journal des modifications

## [Unreleased]

### Corrections

- Pas encore publié

## [0.2.0] - 2026-12-20

### Nouveautés

- Écran virtuel
`;

const CHANGELOGS = { en: ENGLISH, fr: FRENCH };

describe("changelog", () => {
  it("finds the section of a version", () => {
    expect(changelogEntry(ENGLISH, "0.1.0")?.trim()).toBe("### Added\n\n- First version");
    expect(changelogEntry(ENGLISH, "Unreleased")).toContain("Something not released yet");
    expect(changelogEntry(ENGLISH, "0.3.0")).toBeUndefined();
  });

  it("keeps the sections and items as plain text", () => {
    expect(parseNotes(changelogEntry(ENGLISH, "0.2.0") ?? "")).toEqual([
      {
        title: "Added",
        isGroup: false,
        items: ["Virtual display matching the client, see the README on two lines"],
      },
      { title: "Fixed", isGroup: false, items: ["auto_update read again"] },
    ]);
  });

  it("accepts notes without headings and drops empty sections", () => {
    expect(parseNotes("Fixes\n\n### Changed\n")).toEqual([
      { title: "", isGroup: false, items: ["Fixes"] },
    ]);
  });
});

describe("notes of a beta", () => {
  it("keep the titles above other sections", () => {
    const notes =
      "### New since [0.12.0-beta.1](https://example.com)\n\n- A\n\n### Everything since 0.11.0\n\n#### Added\n\n- A\n- B\n\n#### Fixed\n";
    expect(parseNotes(notes)).toEqual([
      { title: "New since 0.12.0-beta.1", isGroup: true, items: ["A"] },
      { title: "Everything since 0.11.0", isGroup: true, items: [] },
      { title: "Added", isGroup: false, items: ["A", "B"] },
    ]);
  });
});

describe("release notes", () => {
  const base = {
    current: "0.1.0",
    checkedAt: null,
    canInstall: true,
    currentNotes: null,
    channel: "stable" as const,
    goBackVersion: null,
    releasesUrl: "",
  };

  it("show the coming update first", () => {
    const info = { ...base, state: "ready" as const, version: "0.2.0", notes: "- New", url: "" };
    expect(releaseNotes(info, CHANGELOGS, "en")).toEqual({
      kind: "pending",
      version: "0.2.0",
      sections: [{ title: "", isGroup: false, items: ["New"] }],
    });
  });

  it("show the running version otherwise, or the unreleased changes", () => {
    expect(releaseNotes({ ...base, state: "upToDate" }, CHANGELOGS, "en")?.kind).toBe("current");
    const dev = releaseNotes({ ...base, current: "0.3.0", state: "idle" }, CHANGELOGS, "en");
    expect(dev?.kind).toBe("unreleased");
    expect(dev?.sections[0].items).toEqual(["Something not released yet"]);
  });

  it("fall back to the changelog when the update has no notes", () => {
    const info = { ...base, state: "available" as const, version: "0.2.0", notes: "", url: "" };
    expect(releaseNotes(info, CHANGELOGS, "en")?.kind).toBe("current");
  });

  const body =
    "- New\r\n\r\n<details>\r\n<summary>Français</summary>\r\n\r\n- Nouveau\r\n\r\n</details>";

  it("follow the language for the coming update", () => {
    const info = { ...base, state: "ready" as const, version: "0.3.0", notes: body, url: "" };
    expect(releaseNotes(info, CHANGELOGS, "en")?.sections).toEqual([
      { title: "", isGroup: false, items: ["New"] },
    ]);
    expect(releaseNotes(info, CHANGELOGS, "fr")?.sections).toEqual([
      { title: "", isGroup: false, items: ["Nouveau"] },
    ]);
  });

  it("follow the language for the running version", () => {
    const info = { ...base, current: "0.2.0", state: "upToDate" as const };
    expect(releaseNotes(info, CHANGELOGS, "fr")?.sections).toEqual([
      { title: "Nouveautés", isGroup: false, items: ["Écran virtuel"] },
    ]);
  });

  it("are the published ones for the running version, rather than those of the build", () => {
    const info = { ...base, current: "0.2.0", currentNotes: body, state: "upToDate" as const };
    expect(releaseNotes(info, CHANGELOGS, "fr")).toEqual({
      kind: "current",
      version: "0.2.0",
      sections: [{ title: "", isGroup: false, items: ["Nouveau"] }],
    });
    expect(releaseNotes(info, CHANGELOGS, "en")?.sections[0].items).toEqual(["New"]);
  });

  it("are in English when they are not translated", () => {
    const info = { ...base, state: "ready" as const, version: "0.2.0", notes: "- New", url: "" };
    expect(releaseNotes(info, CHANGELOGS, "fr")?.sections[0].items).toEqual(["New"]);
    const old = releaseNotes({ ...base, state: "upToDate" }, CHANGELOGS, "fr");
    expect(old).toMatchObject({ kind: "current", sections: [{ items: ["First version"] }] });
  });
});
