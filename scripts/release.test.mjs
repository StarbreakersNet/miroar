import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  addedLines,
  checkBranch,
  nextVersion,
  previousTag,
  unreleased,
  versionedChangelog,
  versionedLock,
  versionedManifest,
  writeNotes,
} from "./release.mjs";

const REPO_URL = "https://github.com/owner/repo";
const read = name => readFileSync(new URL(`../${name}`, import.meta.url), "utf8");

/** Publishes the steps one after the other: [channel, type, branch]. */
function publish(start, steps) {
  const tags = [start];
  for (const [channel, type, branch = channel === "alpha" ? "feat/idea" : "main"] of steps) {
    tags.push(nextVersion({ channel, type, branch, tags }));
  }
  return tags.slice(1);
}

const nested = notes => notes.replaceAll("### ", "#### ");

test("a cycle goes from beta to stable, urgent fix and next alpha included", () => {
  const steps = [
    ["beta", "minor"],
    ["beta", "minor"],
    ["alpha", "minor"],
    ["stable", "patch", "fix/urgent"],
    ["beta", "patch"],
    ["stable", "patch"],
  ];
  assert.deepEqual(publish("0.10.8", steps), [
    "0.11.0-beta.1",
    "0.11.0-beta.2",
    "0.12.0-alpha.1",
    "0.10.9",
    "0.11.0-beta.3",
    "0.11.0",
  ]);
});

test("the largest type of a cycle wins", () => {
  const steps = [
    ["beta", "patch"],
    ["beta", "minor"],
    ["beta", "patch"],
    ["beta", "major"],
    ["stable", "patch"],
  ];
  assert.deepEqual(publish("0.11.0", steps), ["0.11.1-beta.1", "0.12.0-beta.1", "0.12.0-beta.2", "1.0.0-beta.1", "1.0.0"]);
});

test("an alpha leads to the beta of the same number", () => {
  const steps = [
    ["alpha", "minor"],
    ["alpha", "patch"],
    ["beta", "minor"],
    ["stable", "minor"],
  ];
  assert.deepEqual(publish("0.11.0", steps), ["0.12.0-alpha.1", "0.12.0-alpha.2", "0.12.0-beta.1", "0.12.0"]);
});

test("an urgent stable does not take the number of an open beta", () => {
  const release = { channel: "stable", type: "patch", branch: "fix/urgent", tags: ["0.11.0", "0.11.1-beta.1"] };
  assert.throws(() => nextVersion(release), /already in beta/);
});

test("other tags are ignored", () => {
  const tags = ["0.9.0", "0.10.8", "v2.0.0", "nightly", "3.0.0-rc.1"];
  assert.equal(nextVersion({ channel: "stable", type: "patch", branch: "main", tags }), "0.10.9");
});

test("each channel has its branches", () => {
  checkBranch("beta", "main");
  checkBranch("stable", "fix/urgent");
  checkBranch("alpha", "feat/idea");
  assert.throws(() => checkBranch("beta", "feat/idea"), /published from main/);
  assert.throws(() => checkBranch("stable", "feat/idea"), /main or from a fix\/ branch/);
  assert.throws(() => checkBranch("alpha", "main"), /choose beta/);
  assert.throws(() => checkBranch("nightly", "main"), /unknown channel/);
});

test("the notes of a beta compare with the previous beta, across numbers", () => {
  const tags = ["0.11.0", "0.11.1-beta.1", "0.12.0-alpha.1"];
  assert.equal(previousTag("0.12.0-beta.1", tags), "0.11.1-beta.1");
  assert.equal(previousTag("0.12.0-alpha.2", tags), "0.12.0-alpha.1");
  assert.equal(previousTag("0.11.1-beta.1", ["0.11.0", "0.11.0-beta.4"]), "0.11.0");
});

const BETA = { version: "0.12.0-beta.2", tags: ["0.11.0", "0.12.0-beta.1"], branch: "main", repoUrl: REPO_URL };
const CURRENT = {
  en: "### Added\n\n- First\n- Second, on\n  two lines\n\n### Fixed\n\n- Third",
  fr: "### Nouveautés\n\n- Un\n- Deux\n\n### Corrections\n\n- Trois",
};

test("the notes of a beta start with what is new, the same lines in both languages", () => {
  const added = addedLines(CURRENT.en, "### Added\n\n- First\n- Dropped");
  const link = `${REPO_URL}/compare/0.12.0-beta.1...0.12.0-beta.2`;
  assert.equal(
    writeNotes({ ...BETA, added, current: CURRENT.en, language: "en" }),
    `### New since [0.12.0-beta.1](${link})\n\n- Second, on\n  two lines\n- Third\n\n### Everything since 0.11.0\n\n${nested(CURRENT.en)}`,
  );
  assert.equal(
    writeNotes({ ...BETA, added, current: CURRENT.fr, language: "fr" }),
    `### Nouveau depuis la [0.12.0-beta.1](${link})\n\n- Deux\n- Trois\n\n### Tout ce qui change depuis la 0.11.0\n\n${nested(CURRENT.fr)}`,
  );
});

test("a beta with no new line links to its commits, an alpha names its branch", () => {
  const beta = { ...BETA, added: addedLines(CURRENT.en, CURRENT.en), current: CURRENT.en, language: "en" };
  assert.match(writeNotes(beta), /No new changelog line/);
  const alpha = { ...BETA, version: "0.13.0-alpha.1", current: "", added: [], branch: "feat/idea" };
  assert.match(writeNotes({ ...alpha, language: "en" }), /^### Everything since \[0\.11\.0\].*\n\n- .*`feat\/idea`/);
  assert.match(writeNotes({ ...alpha, language: "fr" }), /^### Tout ce qui change .*\n\n- .*`feat\/idea`/);
});

const CHANGELOG = "# Changelog\n\n## [Unreleased]\n\n### Added\n\n- First\n\n## [0.11.0] - 2026-12-24\n\n- Old\n";

test("a stable empties the Unreleased section", () => {
  const release = { version: "0.12.0", channel: "stable", notes: unreleased(CHANGELOG), date: "2026-12-25T10:00:00Z" };
  assert.equal(
    versionedChangelog(CHANGELOG, release),
    "# Changelog\n\n## [Unreleased]\n\n## [0.12.0] - 2026-12-25\n\n### Added\n\n- First\n\n## [0.11.0] - 2026-12-24\n\n- Old\n",
  );
});

test("a beta keeps the Unreleased section and gets its own", () => {
  const release = { version: "0.12.0-beta.1", channel: "beta", notes: "- $& new", date: "2026-12-25T10:00:00Z" };
  assert.equal(
    versionedChangelog(CHANGELOG, release),
    "# Changelog\n\n## [Unreleased]\n\n### Added\n\n- First\n\n## [0.12.0-beta.1] - 2026-12-25\n\n- $& new\n\n## [0.11.0] - 2026-12-24\n\n- Old\n",
  );
});

test("only the version of the workspace changes in the Cargo files", () => {
  const manifest = read("Cargo.toml");
  const updated = versionedManifest(manifest, "9.8.7-beta.6");
  const changed = (before, after) => after.split("\n").filter((line, index) => line !== before.split("\n")[index]);
  assert.deepEqual(changed(manifest, updated.manifest), ['version = "9.8.7-beta.6"']);

  const members = /members = \[(.*)\]/.exec(manifest)[1].split(",").length;
  const lock = read("Cargo.lock");
  const locked = changed(lock, versionedLock(lock, updated.current, "9.8.7-beta.6"));
  assert.deepEqual(locked, Array(members).fill('version = "9.8.7-beta.6"'));
});
