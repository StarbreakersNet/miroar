#!/usr/bin/env node
// Conventional Commits (docs/conventions/commits.md): PR title and commit messages.
// Usage: node scripts/check-commits.mjs <base> <head> ["PR title"]
import { execFileSync } from "node:child_process";

const TYPES = ["feat", "fix", "perf", "refactor", "style", "test", "docs", "build", "ci", "chore", "revert"];
const SCOPES = ["protocol", "server", "client", "windows", "macos", "audio", "update", "logging", "app", "front", "i18n", "site", "deps", "release"];
const MAX_LENGTH = 72;
const HEADER = new RegExp(`^(${TYPES.join("|")})(\\((${SCOPES.join("|")})\\))?!?: \\S`);

export function headerErrors(header) {
  const errors = [];
  if (!HEADER.test(header)) {
    errors.push(`expected format "type(scope): description" (types: ${TYPES.join(", ")}; scopes: ${SCOPES.join(", ")})`);
  }
  if (header.length > MAX_LENGTH) {
    errors.push(`${header.length} characters, ${MAX_LENGTH} at most`);
  }
  if (/\.$/.test(header)) {
    errors.push("no period at the end");
  }
  return errors;
}

function commitHeaders(base, head) {
  const output = execFileSync("git", ["log", "--no-merges", "--format=%h %s", `${base}..${head}`], {
    encoding: "utf8",
  });
  return output
    .split("\n")
    .filter(Boolean)
    .map(line => ({ label: `commit ${line.slice(0, line.indexOf(" "))}`, header: line.slice(line.indexOf(" ") + 1) }));
}

const [base, head, title] = process.argv.slice(2);
if (base && head) {
  const entries = commitHeaders(base, head);
  if (title) {
    entries.unshift({ label: "PR title", header: title });
  }
  let failures = 0;
  for (const { label, header } of entries) {
    const errors = headerErrors(header);
    if (errors.length) {
      failures += 1;
      console.error(`✗ ${label}: "${header}"\n  ${errors.join("\n  ")}`);
    }
  }
  if (failures) {
    console.error(`\n${failures} message(s) off convention: see docs/conventions/commits.md`);
    process.exit(1);
  }
  process.stdout.write(`${entries.length} message(s) follow Conventional Commits\n`);
}
