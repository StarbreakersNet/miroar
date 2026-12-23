#!/usr/bin/env node
// CHANGELOG.md and CHANGELOG.fr.md must say the same thing: same versions, same sections, same number of lines.
// Usage: node scripts/check-changelog.mjs
import { readFileSync } from "node:fs";
import { pathToFileURL } from "node:url";

const LAST_ENGLISH_ONLY = "0.10.8";

function versions(changelog) {
  const found = [];
  for (const line of changelog.split("\n")) {
    const version = /^## \[([^\]]+)\]/.exec(line)?.[1];
    if (version) {
      found.push({ version, sections: [{ title: "", lines: 0 }] });
    } else if (found.length > 0) {
      countLine(found.at(-1).sections, line);
    }
  }
  return found;
}

function countLine(sections, line) {
  const title = /^### (.+)$/.exec(line)?.[1];
  if (title) {
    sections.push({ title: title.trim(), lines: 0 });
  } else if (line.startsWith("- ")) {
    sections.at(-1).lines += 1;
  }
}

function describe(sections) {
  const filled = sections.filter(({ lines }) => lines > 0);
  return filled.map(({ title, lines }) => `${title || "no section"}: ${lines}`).join(", ") || "nothing";
}

/** `titles`: the French title of each English section, by lowercase name. */
export function changelogErrors(english, french, titles) {
  const translated = versions(french);
  const all = versions(english);
  const last = all.findIndex(({ version }) => version === LAST_ENGLISH_ONLY);
  const expected = last === -1 ? all : all.slice(0, last);
  const errors = expected.flatMap(({ version, sections }) => {
    const other = translated.find(entry => entry.version === version);
    const wanted = describe(sections.map(({ title, lines }) => ({ title: titles[title.toLowerCase()] ?? title, lines })));
    if (!other) {
      return [`"## [${version}]" is missing in CHANGELOG.fr.md`];
    }
    const actual = describe(other.sections);
    return wanted === actual ? [] : [`[${version}] in CHANGELOG.fr.md: expected "${wanted}" as in CHANGELOG.md, found "${actual}"`];
  });
  const unknown = translated.filter(({ version }) => !expected.some(entry => entry.version === version));
  return [...errors, ...unknown.map(({ version }) => `"## [${version}]" is only in CHANGELOG.fr.md`)];
}

export function sectionTitles() {
  return JSON.parse(readFileSync("locales/fr.json", "utf8")).app.update.notes.sections;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const read = name => readFileSync(name, "utf8");
  const errors = changelogErrors(read("CHANGELOG.md"), read("CHANGELOG.fr.md"), sectionTitles());
  for (const error of errors) {
    console.error(`✗ ${error}`);
  }
  if (errors.length > 0) {
    process.exit(1);
  }
  process.stdout.write("CHANGELOG.md and CHANGELOG.fr.md match\n");
}
