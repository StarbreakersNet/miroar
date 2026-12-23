import assert from "node:assert/strict";
import { test } from "node:test";
import { changelogErrors } from "./check-changelog.mjs";

const TITLES = { added: "Nouveautés", fixed: "Corrections" };
const OLD = "\n## [0.10.8] - 2026-12-23\n\n- Old\n";
const ENGLISH = `# Changelog\n\n## [Unreleased]\n\n### Added\n\n- One\n- Two\n\n### Fixed\n\n- Three\n${OLD}`;
const FRENCH = "# Journal\n\n## [Unreleased]\n\n### Nouveautés\n\n- Un\n- Deux\n\n### Corrections\n\n- Trois\n";

test("both changelogs match, the versions before the translation aside", () => {
  assert.deepEqual(changelogErrors(ENGLISH, FRENCH, TITLES), []);
});

test("a line missing on one side is refused", () => {
  assert.match(changelogErrors(ENGLISH, FRENCH.replace("- Deux\n", ""), TITLES)[0], /Nouveautés: 2.*Nouveautés: 1/);
  assert.equal(changelogErrors(ENGLISH.replace("- Two\n", ""), FRENCH, TITLES).length, 1);
});

test("a section or a version missing on one side is refused", () => {
  assert.equal(changelogErrors(ENGLISH, FRENCH.replace("Corrections", "Nouveautés"), TITLES).length, 1);
  const released = "\n## [0.11.0] - 2026-12-24\n\n- One\n";
  assert.match(changelogErrors(ENGLISH.replace(OLD, released + OLD), FRENCH, TITLES)[0], /0\.11\.0.*missing/);
  assert.match(changelogErrors(ENGLISH, FRENCH + released, TITLES)[0], /only in CHANGELOG\.fr\.md/);
});
