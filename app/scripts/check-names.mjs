#!/usr/bin/env node
// File names in src/ (docs/conventions/organization.md and AGENTS.md), which ESLint does not check.
// Run by yarn lint and by CI. No dependencies.

import { existsSync, readdirSync, readFileSync } from "node:fs";
import { basename, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const SRC = fileURLToPath(new URL("../src/", import.meta.url));

const RULES = [
  {
    dir: "views",
    ext: ".vue",
    pattern: /^[A-Z][A-Za-z0-9]*View$/,
    expected: "PascalCase with the View suffix: AccountView.vue",
  },
  {
    dir: "components",
    ext: ".vue",
    exclude: "components/c",
    pattern: /^[A-Z][a-z0-9]+(?:[A-Z][a-z0-9]*)+$/,
    expected: "PascalCase, at least two words: UserMenu.vue",
  },
  {
    dir: "components/c",
    ext: ".vue",
    pattern: /^h[A-Z][A-Za-z0-9]*$/,
    expected: "hXxx: hButton.vue",
  },
  {
    dir: "composables",
    ext: ".ts",
    pattern: /^use[A-Z][A-Za-z0-9]*$/,
    expected: "useXxx: useLoader.ts",
  },
  {
    dir: "stores",
    ext: ".ts",
    pattern: /^[a-z][A-Za-z0-9]*$/,
    expected: "camelCase, named after the store id: auth.ts",
    check: checkStore,
  },
  {
    dir: "utils",
    ext: ".ts",
    pattern: /^(?!utils$|helpers$)[a-z][A-Za-z0-9]*$/,
    expected: "camelCase, named after the subject (never utils.ts or helpers.ts): userTag.ts",
  },
  {
    dir: "models",
    ext: ".ts",
    pattern: /^[A-Z][A-Za-z0-9]*$/,
    expected: "PascalCase, named after the type: MenuItem.ts",
  },
  {
    dir: "types",
    ext: ".ts",
    exclude: "types/components/c",
    pattern: /^[A-Z][A-Za-z0-9]*$/,
    expected: "PascalCase: User.ts",
  },
  {
    dir: "types/components/c",
    ext: ".ts",
    pattern: /^h[A-Z][A-Za-z0-9]*$/,
    expected: "named after the wrapper: hForm.ts",
  },
];

function listFiles(dir) {
  if (!existsSync(dir)) {
    return [];
  }
  return readdirSync(dir, { withFileTypes: true }).flatMap(entry =>
    entry.isDirectory() ? listFiles(join(dir, entry.name)) : [join(dir, entry.name)]
  );
}

function pascalCase(name) {
  return name.charAt(0).toUpperCase() + name.slice(1);
}

// The auth.ts store declares defineStore("auth", …) and exports it as useAuthStore
function checkStore(file, name) {
  const source = readFileSync(file, "utf8");
  const expected = `export const use${pascalCase(name)}Store = defineStore("${name}"`;
  return source.includes(expected) ? [] : [`must contain ${expected}, …)`];
}

function checkRule(rule) {
  const dir = join(SRC, rule.dir);
  const files = listFiles(dir).filter(
    file =>
      file.endsWith(rule.ext) && !(rule.exclude && relative(SRC, file).startsWith(rule.exclude))
  );

  return files.flatMap(file => {
    const name = basename(file, rule.ext);
    const errors = rule.pattern.test(name) ? (rule.check?.(file, name) ?? []) : [rule.expected];
    return errors.map(error => `src/${relative(SRC, file)}: ${error}`);
  });
}

const errors = RULES.flatMap(checkRule);

if (errors.length > 0) {
  console.error(`File names (docs/conventions/organization.md):\n${errors.join("\n")}`);
  process.exitCode = 1;
}
