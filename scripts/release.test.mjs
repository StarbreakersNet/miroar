import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  addedLines,
  checkBranch,
  contentId,
  isReleaseRun,
  isVersionPr,
  nextVersion,
  previousTag,
  settledChangelog,
  unreleased,
  versionedChangelog,
  versionedLock,
  versionedManifest,
  withVersionText,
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

const RELEASED = "# Changelog\n\n## [Unreleased]\n\n## [0.11.0] - 2026-12-24\n\n### Added\n\n- Old\n\n## [0.10.8] - 2026-12-23\n\n- Older\n";

test("a line merged after the version PR was opened goes back under Unreleased", () => {
  const settled = settledChangelog(RELEASED.replace("- Old\n", "- Late\n- Old\n\n### Fixed\n\n- Later\n"), "0.11.0", RELEASED);
  assert.equal(settled, RELEASED.replace("## [Unreleased]", "## [Unreleased]\n\n### Added\n\n- Late\n\n### Fixed\n\n- Later"));
});

test("even when an urgent fix was published since", () => {
  const fix = text => text.replace("## [0.11.0]", "## [0.11.1] - 2026-12-25\n\n- Fix\n\n## [0.11.0]");
  const settled = settledChangelog(fix(RELEASED).replace("- Old\n", "- Late\n- Old\n"), "0.11.1", fix(RELEASED));
  assert.equal(settled, fix(RELEASED).replace("## [Unreleased]", "## [Unreleased]\n\n### Added\n\n- Late"));
});

test("a version merged but never published goes back under Unreleased, a reworded line stays", () => {
  assert.equal(settledChangelog(RELEASED, "0.11.0", RELEASED), RELEASED);
  const reworded = RELEASED.replace("- Old\n", "- Reworded\n");
  assert.equal(settledChangelog(reworded, "0.11.0", RELEASED), reworded);

  const changelog = RELEASED.replace(
    "## [Unreleased]",
    "## [Unreleased]\n\n### Added\n\n- New\n\n## [0.12.0] - 2026-12-25\n\n### Added\n\n- First\n\n### Fixed\n\n- Second",
  );
  const expected = "## [Unreleased]\n\n### Added\n\n- New\n- First\n\n### Fixed\n\n- Second";
  assert.equal(settledChangelog(changelog, "0.11.0", RELEASED), RELEASED.replace("## [Unreleased]", expected));
});

test("only a merged version PR of this repository publishes", () => {
  const pull = {
    merged_at: "2026-12-25T10:00:00Z",
    base: { ref: "main" },
    head: { repo: { full_name: "Owner/repo" } },
    labels: [{ name: "release" }],
  };
  assert.equal(isVersionPr(pull, "owner/repo"), true);
  assert.equal(isVersionPr({ ...pull, merged_at: null }, "owner/repo"), false);
  assert.equal(isVersionPr({ ...pull, labels: [] }, "owner/repo"), false);
  assert.equal(isVersionPr({ ...pull, base: { ref: "feat/idea" } }, "owner/repo"), false);
  assert.equal(isVersionPr({ ...pull, head: { repo: { full_name: "someone/repo" } } }, "owner/repo"), false);
  assert.equal(isVersionPr({ ...pull, head: { repo: null } }, "owner/repo"), false);
});

test("editing the changelogs does not build again, anything else does", () => {
  const tree = (...files) => files.map(([path, hash]) => `100644 blob ${hash}\t${path}\0`).join("");
  const built = contentId(tree(["CHANGELOG.fr.md", "a"], ["CHANGELOG.md", "b"], ["Cargo.toml", "c"]));
  assert.equal(contentId(tree(["CHANGELOG.fr.md", "x"], ["CHANGELOG.md", "y"], ["Cargo.toml", "c"])), built);
  assert.notEqual(contentId(tree(["CHANGELOG.fr.md", "a"], ["CHANGELOG.md", "b"], ["Cargo.toml", "x"])), built);
  assert.notEqual(contentId(tree(["CHANGELOG.fr.md", "a"], ["Cargo.toml", "c"], ["docs/CHANGELOG.md", "b"])), built);
});

test("only what release built on this repository is published without building again", () => {
  const run = {
    event: "workflow_dispatch",
    path: ".github/workflows/release.yml",
    head_repository: { full_name: "Owner/repo" },
  };
  assert.equal(isReleaseRun(run, "owner/repo"), true);
  assert.equal(isReleaseRun({ ...run, path: ".github/workflows/release.yml@main" }, "owner/repo"), true);
  assert.equal(isReleaseRun({ ...run, event: "pull_request" }, "owner/repo"), false);
  assert.equal(isReleaseRun({ ...run, path: ".github/workflows/checks.yml" }, "owner/repo"), false);
  assert.equal(isReleaseRun({ ...run, head_repository: { full_name: "someone/repo" } }, "owner/repo"), false);
});

test("the text of the version PR keeps what the author of a fix wrote", () => {
  const first = withVersionText("Why this fix\n", "0.11.1");
  assert.equal(first, "<!-- release -->\n0.11.1\n<!-- /release -->\n\nWhy this fix");
  assert.equal(withVersionText(first, "0.11.2"), first.replace("0.11.1", "0.11.2"));
  assert.equal(withVersionText("", "0.12.0"), "<!-- release -->\n0.12.0\n<!-- /release -->");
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
