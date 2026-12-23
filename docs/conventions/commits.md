# Commits and PRs

Miroar follows [Conventional Commits](https://www.conventionalcommits.org/en/v1.0.0/): every commit message, and every PR title, starts with a type that says what the change does. CI checks it (the `checks` workflow, script `scripts/check-commits.mjs`).

## Format

```
type(scope): description

Body, optional: why this change, what to know to review it.

BREAKING CHANGE: what breaks, and how to adapt.
```

- **type**: in English, lowercase, from the list below.
- **scope**: optional, lowercase, from the list below.
- **description**: in French, imperative or present tense, no capital letter at the start (except a proper noun) and no period at the end, 72 characters at most for the whole line. It says what the commit does, not how. The body is in French too.
- `!` after the type or the scope (`feat(protocol)!: …`) flags an incompatible change: configuration to rewrite, network protocol changed (both machines must be up to date), command removed. The body explains it with `BREAKING CHANGE:`.

## Types

| Type | For | Version |
|---|---|---|
| `feat` | A new feature the user can see | minor (0.**8**.0) |
| `fix` | A bug fixed | patch (0.8.**1**) |
| `perf` | Faster or lighter, with no visible change | patch |
| `refactor` | Code reorganized, with no change in behavior | — |
| `style` | Formatting only (Prettier, rustfmt) | — |
| `test` | Tests added or fixed | — |
| `docs` | README, `docs/`, `AGENTS.md`, comments | — |
| `build` | Dependencies, build scripts, `Cargo.toml`, `package.json`, Tauri | — |
| `ci` | GitHub Actions workflows | — |
| `chore` | The rest: published version, ignored files… | — |
| `revert` | Reverts an earlier commit: `revert: feat(front): …` | — |

## Scopes

| Scope | Folder |
|---|---|
| `protocol` | `protocol/`: video format, packets, FEC, encryption, control messages |
| `server` | `server/`: Windows server (capture, encoding, audio, send) |
| `client` | `client-core/`: client core (receive, decode, render, audio) |
| `windows`, `macos` | Code specific to a system (`server/src/windows/`, `client-core/src/macos/`) |
| `audio` | Sound, from capture on the host to output on the client |
| `update` | `update/` and its wiring: server and client updates |
| `logging` | `logging/` and the Logs page: host and client logs |
| `app` | `app/src-tauri/`: Tauri executable, icon |
| `front` | `app/src/`: main window |
| `i18n` | `locales/` |
| `site` | `site/`: presentation website |
| `deps` | Dependency updates |
| `release` | Publishing a version |

A change that touches several folders takes the scope of most of the work, or none.

## Examples

```
feat(front): liste des hôtes sur l'accueil
fix(windows): la capture reprend après un changement de définition
perf(client): décodage sans copie vers la mémoire centrale
build(deps): Tauri 2.13
ci: builds de test sans LTO
feat(protocol)!: en-tête des paquets sur 32 octets
chore(release): version 0.2.0
```

## Branches

A branch is named `type/subject`, with the same types as commits and a short kebab-case subject in English: `feat/profiles`, `fix/capture-restart`, `ci/fast-builds`, `docs/identity`. The scope is not part of it.

## PRs

- **A PR starts from `main`**, to be reviewed and merged on its own, in any order.
- It is only **stacked** on another open PR if it really depends on it (it uses its code, or changes the same lines). Its base is then the branch it depends on, and its description starts by saying so, with the link to that PR: see [Stacked PRs](#stacked-prs).
- The PR title follows the same format: the PR is merged with a merge commit, whose message is the PR title followed by its description (for a stack, see below).
- **Behind `main` or in conflict with it**, a PR that is not in a stack gets `main` through a merge: the "Update branch" button, GitHub's conflict editor, or locally.
- **No mention of the tool** that wrote the code: no "Generated with…" and no link to a session, in a PR description or in a comment. Commits speak for themselves; only the `Co-Authored-By:` line of a coding agent is allowed, at the end of the commit message.
- One commit, one change: a fix slipped into a new feature gets its own commit.
- The PR's commits stay as they are in the history of `main`: no "wip" or "fix lint" commit in a PR ready for review, they are squashed before (`git commit --fixup`, then `git rebase --autosquash`).

## Stacked PRs

A stack is a series of PRs that each start from the branch of the previous one: the first starts from `main`, the last is the one nothing is built on. It is declared as a stack on GitHub (in the UI, or with `gh stack`).

- **Three PRs at most.** Beyond that, PRs are grouped.
- **Never merge into a stack branch**, from another branch of the stack or from `main`: it is updated by rebase, with "Update with rebase" on the PR. A conflict resolved in a merge commit is lost at the next rebase, and comes back.
- **A rebase conflict is resolved locally** (`gh stack rebase`, then `gh stack rebase --continue`): GitHub's conflict editor would make a merge. The branches are then pushed with `git push --force-with-lease`, allowed on the branches of a stack, never on `main`.
- **A branch where `main` was merged is not used as the base of a stack**: it is merged into `main` first, and the rest starts from `main`.
- **A stack is merged in one go**, with "Merge stack" from its last PR. In the dialog, the prefilled title and description, those of the last PR, are replaced by the stack message: a title in the same format that sums it up, with the PR numbers, then one line per PR. This message is prepared at the end of the last PR's description, ready to copy:

  ```text
  chore: ignorer les fichiers des systèmes et des éditeurs (#37, #38, #39)

  - #37 ignorer les fichiers que Windows dépose dans les dossiers
  - #38 séparer les fichiers du système et ceux des éditeurs
  - #39 ignorer les fichiers temporaires de Vim et d'Emacs
  ```

- A stack can also be merged PR by PR, from the bottom up: GitHub rebases the next ones, and each gets its own merge commit. Wait for CI to pass again after each rebase.
