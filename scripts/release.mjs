#!/usr/bin/env node
// Number, notes and version files of a release (README.md > Releases), for .github/workflows/release.yml.
// Usage: CHANNEL=beta TYPE=minor BRANCH=main REPO_URL=https://… node scripts/release.mjs plan <folder>
//        node scripts/release.mjs apply <folder>
import { execFileSync } from "node:child_process";
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { changelogErrors, sectionTitles } from "./check-changelog.mjs";

const MAIN = "main";
const UNRELEASED = "## [Unreleased]";
const TAG = /^(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta)\.(\d+))?$/;
const CHANNEL_ORDER = { alpha: 0, beta: 1, stable: 2 };
const CHANGELOGS = { en: "CHANGELOG.md", fr: "CHANGELOG.fr.md" };
const TEXTS = {
  en: {
    newSince: version => `New since ${version}`,
    everythingSince: version => `Everything since ${version}`,
    noNewLine: link => `No new changelog line: see [the commits](${link})`,
    noLineYet: branch => `No changelog line yet: a try of the \`${branch}\` branch`,
  },
  fr: {
    newSince: version => `Nouveau depuis la ${version}`,
    everythingSince: version => `Tout ce qui change depuis la ${version}`,
    noNewLine: link => `Pas de nouvelle ligne dans le changelog : voir [les commits](${link})`,
    noLineYet: branch => `Pas encore de ligne dans le changelog : un essai de la branche \`${branch}\``,
  },
};

export function parseTag(tag) {
  const match = TAG.exec(tag);
  return match
    ? { tag, base: match.slice(1, 4).map(Number), channel: match[4] ?? "stable", count: Number(match[5] ?? 0) }
    : undefined;
}

function compareNumbers(left, right) {
  const index = left.findIndex((value, position) => value !== right[position]);
  return index === -1 ? 0 : left[index] - right[index];
}

function compareVersions(left, right) {
  const key = version => [...version.base, CHANNEL_ORDER[version.channel], version.count];
  return compareNumbers(key(left), key(right));
}

function bump([major, minor, patch], type) {
  const bases = { major: [major + 1, 0, 0], minor: [major, minor + 1, 0], patch: [major, minor, patch + 1] };
  if (!bases[type]) {
    throw new Error(`unknown type "${type}": patch, minor or major`);
  }
  return bases[type];
}

function highest(bases) {
  return [...bases].sort(compareNumbers).at(-1);
}

export function latestStable(tags) {
  const stables = tags.map(parseTag).filter(version => version?.channel === "stable");
  return stables.sort(compareVersions).at(-1);
}

export function nextVersion({ channel, type, branch, tags }) {
  const versions = tags.map(parseTag).filter(Boolean);
  const stable = latestStable(tags);
  if (!stable) {
    throw new Error("no stable tag to count from");
  }
  const open = wanted =>
    versions
      .filter(version => version.channel === wanted && compareNumbers(version.base, stable.base) > 0)
      .map(version => version.base);
  const requested = bump(stable.base, type);

  if (channel === "stable" && branch !== MAIN) {
    if (open("beta").some(base => compareNumbers(base, requested) === 0)) {
      throw new Error(`${requested.join(".")} is already in beta: merge the fix, then publish the stable from ${MAIN}`);
    }
    return requested.join(".");
  }

  let base = highest([requested, ...open("beta")]);
  if (channel === "stable") {
    return base.join(".");
  }
  if (channel === "alpha") {
    base = highest([base, ...open("alpha")]);
    if (open("beta").some(beta => compareNumbers(beta, base) === 0)) {
      base = bump(base, "minor");
    }
  }
  const counts = versions
    .filter(version => version.channel === channel && compareNumbers(version.base, base) === 0)
    .map(version => version.count);
  return `${base.join(".")}-${channel}.${Math.max(0, ...counts) + 1}`;
}

/** The release to compare with: the previous one of the same channel, since the latest stable. */
export function previousTag(version, tags) {
  const next = parseTag(version);
  const stable = latestStable(tags);
  const earlier = tags
    .map(parseTag)
    .filter(
      tag => tag?.channel === next.channel && compareVersions(tag, next) < 0 && compareVersions(tag, stable) > 0,
    );
  return (earlier.sort(compareVersions).at(-1) ?? stable).tag;
}

export function checkBranch(channel, branch) {
  if (!(channel in CHANNEL_ORDER)) {
    throw new Error(`unknown channel "${channel}": beta, stable or alpha`);
  }
  if (channel === "beta" && branch !== MAIN) {
    throw new Error(`a beta is published from ${MAIN}, not from ${branch}: choose alpha to try a branch`);
  }
  if (channel === "stable" && branch !== MAIN && !branch.startsWith("fix/")) {
    throw new Error(`a stable is published from ${MAIN} or from a fix/ branch, not from ${branch}`);
  }
  if (channel === "alpha" && branch === MAIN) {
    throw new Error(`an alpha is published from the branch to try: on ${MAIN}, choose beta`);
  }
}

/** Body of the "Unreleased" section. */
export function unreleased(changelog) {
  const lines = changelog.split("\n");
  const start = lines.findIndex(line => line.startsWith(UNRELEASED));
  if (start === -1) {
    throw new Error(`no "${UNRELEASED}" section in CHANGELOG.md`);
  }
  const rest = lines.slice(start + 1);
  const end = rest.findIndex(line => line.startsWith("## "));
  return (end === -1 ? rest : rest.slice(0, end)).join("\n").trim();
}

function items(section) {
  const found = [];
  let isInItem = false;
  for (const line of section.split("\n")) {
    if (line.startsWith("- ")) {
      found.push(line);
      isInItem = true;
    } else if (isInItem && /^\s+\S/.test(line)) {
      found[found.length - 1] += `\n${line}`;
    } else {
      isInItem = false;
    }
  }
  return found;
}

/** Positions of the lines that the previous release did not have. */
export function addedLines(current, previous) {
  const known = new Set(items(previous));
  return [...items(current).entries()].filter(([, item]) => !known.has(item)).map(([index]) => index);
}

export function writeNotes({ version, tags, current, added, branch, repoUrl, language }) {
  if (parseTag(version).channel === "stable") {
    return current;
  }
  const texts = TEXTS[language];
  const from = previousTag(version, tags);
  const stable = latestStable(tags).tag;
  const everything = current.replace(/^### /gm, "#### ") || `- ${texts.noLineYet(branch)}`;
  const link = `${repoUrl}/compare/${from}...${version}`;
  if (from === stable) {
    return `### ${texts.everythingSince(`[${stable}](${link})`)}\n\n${everything}`;
  }
  const lines = items(current);
  const news = added.map(index => lines[index]).join("\n") || `- ${texts.noNewLine(link)}`;
  return `### ${texts.newSince(`[${from}](${link})`)}\n\n${news}\n\n### ${texts.everythingSince(stable)}\n\n${everything}`;
}

/** The app looks for this French block in the release's body (app/src/utils/changelog.ts). */
export function releaseBody({ en, fr }) {
  return `${en}\n\n<details>\n<summary>Français</summary>\n\n${fr}\n\n</details>\n`;
}

/** A stable takes the "Unreleased" section; a beta or an alpha gets its own, in the built app only. */
export function versionedChangelog(changelog, { version, channel, notes, date }) {
  const body = unreleased(changelog);
  const start = changelog.indexOf(UNRELEASED) + UNRELEASED.length;
  const next = changelog.indexOf("\n## ", start);
  const rest = next === -1 ? "\n" : changelog.slice(next);
  const kept = channel === "stable" || !body ? "" : `\n\n${body}`;
  return `${changelog.slice(0, start)}${kept}\n\n## [${version}] - ${date.slice(0, 10)}\n\n${notes}\n${rest}`;
}

export function versionedManifest(manifest, version) {
  const pattern = /(\[workspace\.package\]\n(?:(?!\[)[^\n]*\n)*?version = ")([^"]+)(")/;
  const current = pattern.exec(manifest)?.[2];
  if (!current) {
    throw new Error("no version under [workspace.package] in Cargo.toml");
  }
  return { current, manifest: manifest.replace(pattern, `$1${version}$3`) };
}

/** The workspace's packages are those without a source. */
export function versionedLock(lock, current, version) {
  return lock
    .split("\n\n")
    .map(block =>
      block.startsWith("[[package]]") && !block.includes("\nsource = ")
        ? block.replace(`\nversion = "${current}"`, `\nversion = "${version}"`)
        : block,
    )
    .join("\n\n");
}

function git(...args) {
  return execFileSync("git", args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["ignore", "pipe", "pipe"] });
}

function checkHistory(branch, changelog, stable) {
  if (!changelog.includes(`\n## [${stable}]`)) {
    throw new Error(
      branch === MAIN
        ? `merge the version PR of ${stable} first: its changelog is not in ${MAIN} yet`
        : `${branch} does not have the changelog of ${stable}: start it from ${stable}, or update it`,
    );
  }
}

/** An urgent stable must not carry what main has not released yet. */
function checkFixBranch(stable) {
  const fork = git("merge-base", "HEAD", `origin/${MAIN}`).trim();
  if (git("diff", "--name-only", stable, fork).trim()) {
    throw new Error(`this branch contains unreleased changes of ${MAIN}: start it from the ${stable} tag`);
  }
}

function mergedSince(tag, repoUrl) {
  const log = git("log", "--first-parent", "--format=%h%x1f%s%x1f%b%x1e", `${tag}..HEAD`);
  return log
    .split("\x1e")
    .map(entry => entry.trim())
    .filter(Boolean)
    .map(entry => {
      const [hash, subject, body = ""] = entry.split("\x1f");
      const pull = /^Merge pull request #(\d+)/.exec(subject)?.[1];
      return pull
        ? `- ${body.trim().split("\n")[0] || subject} ([#${pull}](${repoUrl}/pull/${pull}))`
        : `- ${subject} (${hash})`;
    });
}

function plan(folder) {
  const { CHANNEL: channel, TYPE: type, BRANCH: branch, REPO_URL: repoUrl } = process.env;
  checkBranch(channel, branch);
  const tags = git("tag", "--list").split("\n").filter(Boolean);
  const version = nextVersion({ channel, type, branch, tags });
  const stable = latestStable(tags).tag;
  const changelog = readFileSync(CHANGELOGS.en, "utf8");
  checkHistory(branch, changelog, stable);
  if (channel === "stable" && branch !== MAIN) {
    checkFixBranch(stable);
  }
  const french = readFileSync(CHANGELOGS.fr, "utf8");
  const errors = changelogErrors(changelog, french, sectionTitles());
  if (errors.length > 0) {
    throw new Error(errors.join("; "));
  }
  const current = unreleased(changelog);
  if (!current && channel !== "alpha") {
    throw new Error(`nothing under "${UNRELEASED}" in CHANGELOG.md: nothing to publish`);
  }
  const from = previousTag(version, tags);
  const previous = from === stable ? "" : unreleased(git("show", `${from}:CHANGELOG.md`));
  const release = { version, tags, added: addedLines(current, previous), branch, repoUrl };
  const notes = {
    en: writeNotes({ ...release, current, language: "en" }),
    fr: writeNotes({ ...release, current: unreleased(french), language: "fr" }),
  };
  const date = new Date().toISOString();

  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "plan.json"), JSON.stringify({ version, channel, notes, date }, null, 2));
  writeFileSync(join(folder, "notes.md"), releaseBody(notes));

  // What still has to be tried before a stable: everything merged since the latest beta
  const tried = channel === "stable" ? latestBeta(tags, stable) : from;
  const merged = mergedSince(tried, repoUrl);
  const summary = [
    `# ${version}`,
    `${channel}, from \`${branch}\` (latest stable: ${stable})`,
    `## Merged since ${tried}`,
    merged.join("\n") || "Nothing",
    "## Notes",
    releaseBody(notes),
  ].join("\n\n");
  process.stdout.write(`${summary}\n`);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${summary}\n`);
  }
  if (process.env.GITHUB_OUTPUT) {
    appendFileSync(process.env.GITHUB_OUTPUT, `version=${version}\n`);
  }
}

function latestBeta(tags, stable) {
  const betas = tags.map(parseTag).filter(tag => tag?.channel === "beta" && compareVersions(tag, parseTag(stable)) > 0);
  return betas.sort(compareVersions).at(-1)?.tag ?? stable;
}

function apply(folder) {
  const release = JSON.parse(readFileSync(join(folder, "plan.json"), "utf8"));
  const { current, manifest } = versionedManifest(readFileSync("Cargo.toml", "utf8"), release.version);
  writeFileSync("Cargo.toml", manifest);
  writeFileSync("Cargo.lock", versionedLock(readFileSync("Cargo.lock", "utf8"), current, release.version));
  for (const [language, file] of Object.entries(CHANGELOGS)) {
    const changelog = readFileSync(file, "utf8");
    writeFileSync(file, versionedChangelog(changelog, { ...release, notes: release.notes[language] }));
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [command, folder] = process.argv.slice(2);
  const commands = { plan, apply };
  if (!commands[command] || !folder) {
    console.error("Usage: node scripts/release.mjs plan|apply <folder>");
    process.exit(2);
  }
  try {
    commands[command](folder);
  } catch (error) {
    process.stdout.write(`::error::${error.message}\n`);
    process.exit(1);
  }
}
