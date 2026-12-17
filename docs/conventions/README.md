# Miroar code conventions

How Miroar is written: the Rust (protocol, logs, updates, server, client core, Tauri app) and the Vue front end of the main window. These conventions apply to any code written or changed, by a human or by a coding agent (Claude, Codex, Copilot, Gemini…). Agents get here through [`AGENTS.md`](../../AGENTS.md), at the repository root, which holds the shared rules and says which file to read depending on what is changed.

These conventions are Baskul's (`StarbreakersNet/baskul`), themselves taken from the Starbreakers website: the code examples in [`components.md`](components.md) and [`wrappers.md`](wrappers.md) come from Baskul.

Rules marked **`lint`** are checked automatically: by `yarn lint` for the front end (config in `app/eslint.config.ts`, and `app/scripts/check-names.mjs` for file names), by `cargo clippy` for the Rust. No need to watch them in review. The others are for review. To change a rule: a PR that changes these files (and the lint if needed), like for the rest of the code.

## Contents

- [Shared rules](../../AGENTS.md): naming, language and comments, the "Avoid" table
- [Rust](rust.md): protocol, logs, updates, server, client core, Tauri app
- [Writing a component](components.md): anatomy, script, loaders, template
- [`components/c/` wrappers](wrappers.md)
- [Styles](styles.md)
- [Front-end organization](organization.md): `app/src/` folders, stores, composables and `utils/`
- [Commits and PRs](commits.md): Conventional Commits

## Tools

| Command | Role |
|---|---|
| `yarn format` (in `app/`) | Prettier on `src/`: indentation, quotes, line breaks |
| `yarn lint` (in `app/`) | oxlint and ESLint, with automatic fixes where possible, then file names |
| `yarn type-check` (in `app/`) | `vue-tsc` on the whole front end |
| `yarn test` (in `app/`) | Front-end tests (`app/tests/`): `utils/`, translation consistency |
| `cargo fmt --all` | Rust formatting (`rustfmt.toml`) |
| `cargo clippy --workspace --all-targets -- -D warnings` | Rust lint (the Tauri app needs WebKitGTK on Linux) |
| `cargo test --workspace` | Tests, including an end-to-end stream test over loopback |
| `./scripts/xcheck.sh` | Windows and macOS code checked from Linux |
| `node scripts/check-commits.mjs origin/main HEAD` | Commit messages of the branch (Conventional Commits) |

**Before opening a PR**: these commands, with no new error or warning in the files touched. CI (the `checks` workflow) runs them again when a PR is ready for review (not as a draft, to spare the Actions quota), and any error fails it.

Formatting is not discussed in review: Prettier (`app/.prettierrc.yaml`: 2 spaces, double quotes, semicolons, 100 columns) and `rustfmt` decide. In the IDE:

- **WebStorm / IntelliJ / RustRover**: *Settings › Languages & Frameworks › JavaScript › Prettier*: "Automatic configuration" and "Run on save"; *› Code Quality Tools › ESLint*: "Automatic configuration" and "Run eslint --fix on save"; *Rust › Rustfmt*: "Run rustfmt on save".
- **VS Code**: the *Vue - Official*, *ESLint*, *Prettier* and *rust-analyzer* extensions, with "Format on save".
