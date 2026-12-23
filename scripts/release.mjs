#!/usr/bin/env node
// Number, notes and version files of a release (README.md > Releases), for release.yml and main.yml in .github/workflows/.
// Usage: CHANNEL=beta TYPE=minor BRANCH=main REPO_URL=https://… node scripts/release.mjs plan <folder>
//        node scripts/release.mjs apply <folder>
//        node scripts/release.mjs body <folder>
//        node scripts/release.mjs content <commit>
//        BEFORE=<sha> GH_REPO=owner/repo node scripts/release.mjs merged <folder>
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { changelogErrors, sectionTitles } from "./check-changelog.mjs";

const MAIN = "main";
const UNRELEASED = "## [Unreleased]";
const TAG = /^(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta)\.(\d+))?$/;
const VERSION_COMMIT = /^chore\(release\): version (\d+\.\d+\.\d+)$/;
export const RELEASE_LABEL = "release";
const BODY_START = "<!-- release -->";
const BODY_END = "<!-- /release -->";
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

/** Body of a "## [version]" section, `undefined` without one. */
export function versionSection(changelog, version) {
  const lines = changelog.split("\n");
  const start = lines.findIndex(line => line.startsWith(`## [${version}]`));
  if (start === -1) {
    return undefined;
  }
  const rest = lines.slice(start + 1);
  const end = rest.findIndex(line => line.startsWith("## "));
  return (end === -1 ? rest : rest.slice(0, end)).join("\n").trim();
}

export function unreleased(changelog) {
  const section = versionSection(changelog, "Unreleased");
  if (section === undefined) {
    throw new Error(`no "${UNRELEASED}" section in the changelog`);
  }
  return section;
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

/** Adds the lines to a section, each under its "### " title. */
function addItems(section, added) {
  const blocks = section ? section.split(/\n+(?=### )/) : [];
  for (const block of added.split(/\n+(?=### )/)) {
    const title = /^### .+/.exec(block)?.[0] ?? "";
    const lines = items(block).join("\n");
    const index = blocks.findIndex(other => (/^### .+/.exec(other)?.[0] ?? "") === title);
    if (lines && index >= 0) {
      blocks[index] += `\n${lines}`;
    } else if (lines) {
      blocks.push(title ? `${title}\n\n${lines}` : lines);
    }
  }
  return blocks.join("\n\n");
}

function withoutItems(section, known) {
  return section
    .split(/\n+(?=### )/)
    .map(block => {
      const kept = items(block).filter(item => !known.has(item));
      return `${/^### .+/.exec(block)?.[0] ?? ""}\n\n${kept.join("\n")}`;
    })
    .join("\n\n");
}

/**
 * Brings back under "Unreleased" what no release has: git puts a line merged between the opening and
 * the merge of a version PR in that version's section, and a merged version may have failed to build.
 * `released`: the changelog of the latest stable's tag.
 */
export function settledChangelog(changelog, stable, released) {
  const [head, ...sections] = changelog.split(/^(?=## \[)/m);
  let pending = unreleased(changelog);
  const kept = sections.flatMap(section => {
    const name = /^## \[([^\]]+)\]/.exec(section)[1];
    const version = parseTag(name);
    const [title] = section.split("\n", 1);
    const body = section.slice(title.length).trim();
    if (version && compareVersions(version, parseTag(stable)) > 0) {
      pending = addItems(pending, body);
      return [];
    }
    const published = version && versionSection(released, name);
    // As many lines: at most a published line was reworded
    if (published !== undefined && items(body).length > items(published).length) {
      pending = addItems(pending, withoutItems(body, new Set(items(published))));
      return [`${title}\n\n${published}\n\n`];
    }
    return [section];
  });
  const rest = kept.filter(section => !section.startsWith(UNRELEASED)).join("");
  return `${head}${UNRELEASED}\n\n${pending ? `${pending}\n\n` : ""}${rest}`.trimEnd() + "\n";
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
  return `${changelog.slice(0, start)}${kept}\n\n## [${version}] - ${date.slice(0, 10)}\n\n${notes}\n${rest}`.trimEnd() + "\n";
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
        ? `the changelog of ${stable} is not in ${MAIN}: merge its PR first`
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
      const title = (pull && body.trim().split("\n")[0]) || subject;
      return { title, source: pull ? `[#${pull}](${repoUrl}/pull/${pull})` : hash };
    })
    .filter(({ title }) => !VERSION_COMMIT.test(title))
    .map(({ title, source }) => `- ${title} (${source})`);
}

/** What the version PR says, in French like every PR. */
export function versionPrText({ version, branch, commit, tried, merged, repoUrl, runUrl }) {
  const isFix = branch !== MAIN;
  const source = `[${commit.slice(0, 7)}](${repoUrl}/commit/${commit})`;
  const content = isFix
    ? `Elle contient la dernière stable et cette correction, sans le reste de \`${MAIN}\`. Un commit ajouté ici ensuite est publié aussi, reconstruit au merge : relance \`release\` sur \`${branch}\` pour le vérifier avant.`
    : `Elle contient \`${MAIN}\` au commit ${source}. Ce qui est mergé ensuite attend la version suivante ; pour l'inclure, relance \`release\` : une nouvelle PR remplace celle-ci.`;
  return [
    `**Merger cette PR publie la ${version}.** L'hôte et le client sont déjà construits : ces fichiers sont mis en ligne, puis les apps proposent la mise à jour.`,
    `**La fermer ne publie rien**, et ne change rien dans \`${MAIN}\`.`,
    `- ${content}`,
    "- Les notes de version sont dans `CHANGELOG.md` et `CHANGELOG.fr.md` : elles peuvent être retouchées dans cette PR avant le merge. Tout autre changement fait reconstruire les apps au merge, avant la publication.",
    `- Format, lint, tests et construction ont réussi [avant son ouverture](${runUrl}). Si GitHub propose d'approuver un workflow, ce n'est pas nécessaire : il relancerait les mêmes vérifications.`,
    ...(isFix ? [] : [`## Mergé depuis la ${tried}`, merged.join("\n") || "Rien"]),
  ].join("\n\n");
}

/** Keeps what the author of a fix wrote in the PR. */
export function withVersionText(body, text) {
  const block = `${BODY_START}\n${text}\n${BODY_END}`;
  const start = body.indexOf(BODY_START);
  const end = body.indexOf(BODY_END);
  if (start >= 0 && end > start) {
    return `${body.slice(0, start)}${block}${body.slice(end + BODY_END.length)}`;
  }
  return body.trim() ? `${block}\n\n${body.trim()}` : block;
}

function plan(folder) {
  const { CHANNEL: channel, TYPE: type, BRANCH: branch, REPO_URL: repoUrl, RUN_URL: runUrl } = process.env;
  checkBranch(channel, branch);
  const tags = git("tag", "--list").split("\n").filter(Boolean);
  const version = nextVersion({ channel, type, branch, tags });
  const stable = latestStable(tags).tag;
  const settle = file => settledChangelog(readFileSync(file, "utf8"), stable, git("show", `${stable}:${file}`));
  checkHistory(branch, readFileSync(CHANGELOGS.en, "utf8"), stable);
  if (channel === "stable" && branch !== MAIN) {
    checkFixBranch(stable);
  }
  const changelog = settle(CHANGELOGS.en);
  const french = settle(CHANGELOGS.fr);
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
  writeFileSync(join(folder, "plan.json"), JSON.stringify({ version, channel, notes, date, changelogs: { en: changelog, fr: french } }, null, 2));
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
  report(summary);
  if (channel === "stable") {
    const commit = git("rev-parse", "HEAD").trim();
    writeFileSync(join(folder, "pr.md"), versionPrText({ version, branch, commit, tried, merged, repoUrl, runUrl }));
  }
  const action = channel === "stable" ? "prepare" : "publish";
  setOutputs({ version, action: process.env.DRY_RUN === "true" ? "" : action });
}

function report(text) {
  process.stdout.write(`${text}\n`);
  if (process.env.GITHUB_STEP_SUMMARY) {
    appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${text}\n\n`);
  }
}

function setOutputs(outputs) {
  if (process.env.GITHUB_OUTPUT) {
    const lines = Object.entries(outputs).map(([name, value]) => `${name}=${value}\n`);
    appendFileSync(process.env.GITHUB_OUTPUT, lines.join(""));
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
    const notes = release.notes[language];
    writeFileSync(file, versionedChangelog(release.changelogs[language], { ...release, notes }));
  }
}

/** The PR's description, from the current one (`current.md`) when it already exists. */
function body(folder) {
  const current = join(folder, "current.md");
  const text = readFileSync(join(folder, "pr.md"), "utf8");
  process.stdout.write(`${withVersionText(existsSync(current) ? readFileSync(current, "utf8") : "", text)}\n`);
}

/** A version PR: merged from a branch of this repository, never of a fork, with the label. */
export function isVersionPr(pull, repo) {
  return (
    Boolean(pull.merged_at) &&
    pull.base.ref === MAIN &&
    pull.head.repo?.full_name.toLowerCase() === repo.toLowerCase() &&
    pull.labels.some(({ name }) => name === RELEASE_LABEL)
  );
}

/** The version commit and what was added to it by hand, but not what a merge of main brought after it. */
function releasedCommit(versionCommit, head) {
  let released = versionCommit;
  const log = git("rev-list", "--reverse", "--first-parent", "--parents", `${versionCommit}..${head}`).trim();
  for (const line of log.split("\n").filter(Boolean)) {
    const [commit, ...parents] = line.split(" ");
    if (parents.length > 1) {
      break;
    }
    released = commit;
  }
  return released;
}

/** From `release` run by hand on this repository: a fork's PR can upload an artifact of any name. */
export function isReleaseRun(run, repo) {
  return (
    run.event === "workflow_dispatch" &&
    run.path.split("@")[0] === ".github/workflows/release.yml" &&
    run.head_repository?.full_name.toLowerCase() === repo.toLowerCase()
  );
}

/**
 * Names a commit's files, but not the changelogs: the app reads its notes from the published release,
 * so these can be edited in the version PR without building again.
 */
export function contentId(tree) {
  const changelogs = Object.values(CHANGELOGS);
  const files = tree.split("\0").filter(line => line && !changelogs.includes(line.split("\t")[1]));
  return createHash("sha256").update(files.join("\0")).digest("hex");
}

function contentOf(commit) {
  return contentId(git("ls-tree", "-r", "-z", "--full-tree", commit));
}

function content(commit) {
  process.stdout.write(`${contentOf(commit)}\n`);
}

/** The run that built this content before the PR was opened; none if it changed since, or expired. */
function findBuild(commit, repo) {
  const api = path => JSON.parse(execFileSync("gh", ["api", `repos/${repo}/actions/${path}`], { encoding: "utf8" }));
  const name = `release-build-${contentOf(commit)}`;
  try {
    const { artifacts } = api(`artifacts?per_page=100&name=${name}`);
    const build = artifacts
      .filter(artifact => artifact.name === name && !artifact.expired)
      .find(artifact => isReleaseRun(api(`runs/${artifact.workflow_run.id}`), repo));
    return build ? { build_name: name, build_run: build.workflow_run.id } : {};
  } catch (error) {
    process.stdout.write(`::warning::cannot look for the files already built, they are built again: ${error.message}\n`);
    return {};
  }
}

function isAncestor(commit, of) {
  try {
    git("merge-base", "--is-ancestor", commit, of);
    return true;
  } catch {
    return false;
  }
}

/** After a push on main: the version to publish, if a version PR was just merged. */
function merged(folder) {
  const { BEFORE: before, GH_REPO: repo } = process.env;
  const commits = git("log", "--format=%H%x1f%s", `${before}..HEAD`).split("\n").map(line => line.split("\x1f"));
  const [commit, subject] = commits.find(([, title]) => VERSION_COMMIT.test(title ?? "")) ?? [];
  if (!commit) {
    report("No version PR was merged: nothing to publish.");
    return;
  }
  const version = VERSION_COMMIT.exec(subject)[1];
  const tags = git("tag", "--list").split("\n").filter(Boolean);
  if (tags.includes(version)) {
    if (!isAncestor(commit, version)) {
      throw new Error(`${version} is already published, from another commit: run release again for a new number`);
    }
    report(`${version} is already published.`);
    return;
  }
  if (compareVersions(parseTag(version), latestStable(tags)) < 0) {
    throw new Error(`${version} is older than the latest stable: run release again for a new number`);
  }
  const pulls = JSON.parse(execFileSync("gh", ["api", `repos/${repo}/commits/${commit}/pulls`], { encoding: "utf8" }));
  const pull = pulls.find(candidate => isVersionPr(candidate, repo));
  if (!pull) {
    throw new Error(`${version} does not come from a version PR ("${RELEASE_LABEL}" label): nothing is published`);
  }
  const released = releasedCommit(commit, pull.head.sha);
  const read = file => git("show", `${released}:${file}`);
  if (versionedManifest(read("Cargo.toml"), version).current !== version) {
    throw new Error(`Cargo.toml does not have the number ${version} in ${released}`);
  }
  const notes = Object.fromEntries(
    Object.entries(CHANGELOGS).map(([language, file]) => [language, versionSection(read(file), version)]),
  );
  if (!notes.en || !notes.fr) {
    throw new Error(`no notes for ${version} in the changelogs of ${released}`);
  }
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, "notes.md"), releaseBody(notes));
  report(`# ${version}\n\nPublished from ${released} (#${pull.number}).`);
  const build = findBuild(released, repo);
  report(build.build_run ? `Already built by run ${build.build_run}.` : "To build: not built yet, or changed since.");
  setOutputs({ version, commit: released, action: "publish", ...build });
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  const [command, argument] = process.argv.slice(2);
  const commands = { plan, apply, body, content, merged };
  if (!commands[command] || !argument) {
    console.error("Usage: node scripts/release.mjs plan|apply|body|merged <folder>, or content <commit>");
    process.exit(2);
  }
  try {
    commands[command](argument);
  } catch (error) {
    process.stdout.write(`::error::${error.message}\n`);
    process.exit(1);
  }
}
