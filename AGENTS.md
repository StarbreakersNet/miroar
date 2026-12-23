# AGENTS.md

Instructions shared by every coding agent (Claude, Codex, Copilot, Gemini…), and rules that apply everywhere in Miroar. `CLAUDE.md` imports this file.

Miroar shows the screen of a host (Windows today) on a client (macOS for the MVP, then Windows, Linux, maybe iOS and Android), with low latency: viewing only, no keyboard, mouse or gamepad. Six Rust crates (the protocol `protocol/`, the logs `logging/`, the updates `update/`, the Windows server `server/`, the client core `client-core/`, the Tauri app `app/src-tauri/`, in host mode on Windows and client mode elsewhere) and a Vue 3 front end (`app/src/`: TypeScript, Pinia, Naive UI through the `h-*` wrappers). The presentation website is apart, in `site/` (Vite, Vue 3, no Naive UI). Setup, build and architecture: [`README.md`](README.md).

## Before changing anything

First read the file in [`docs/conventions/`](docs/conventions/README.md) that matches what is being changed. Rules marked **`lint`** there are checked by `yarn lint` (front end) or by `cargo clippy` (Rust).

| What is changed | Read |
|---|---|
| Rust (`protocol/`, `logging/`, `update/`, `server/`, `client-core/`, `app/src-tauri/`) | [`rust.md`](docs/conventions/rust.md) |
| A component or a view (`.vue`) | [`components.md`](docs/conventions/components.md) |
| A wrapper in `app/src/components/c/`, or a Naive UI component with no wrapper | [`wrappers.md`](docs/conventions/wrappers.md) |
| Styles: a `<style>` block, `app/src/assets/` | [`styles.md`](docs/conventions/styles.md) |
| A store, a composable, `app/src/utils/`, or a new front-end file | [`organization.md`](docs/conventions/organization.md) |
| The website (`site/`) | [`components.md`](docs/conventions/components.md), without what is about Naive UI, Pinia or the router |
| A commit message, a PR title | [`commits.md`](docs/conventions/commits.md) |

## Before handing back

- **Front end**, in `app/`: `yarn format`, `yarn lint`, `yarn type-check` and `yarn test`, with no new error or warning in the files touched. Same commands in `site/` for the website.
- **Rust**: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` and `./scripts/xcheck.sh` (Windows and macOS code checked from Linux).
- **Commits**: [Conventional Commits](docs/conventions/commits.md), type and scope in English, description in French: `feat(front): activité récente sur l'accueil`. The PR title follows the same format. No "Generated with…" line and no session link, in a PR or in a comment; only a `Co-Authored-By:` line is allowed, in a commit.
- **Changelog**: a user-facing change adds a line under `## [Unreleased]` in [`CHANGELOG.md`](CHANGELOG.md), in its section (`Added`, `Changed`, `Fixed`…), in English, written for the user, and its translation at the same place in [`CHANGELOG.fr.md`](CHANGELOG.fr.md) (`Nouveautés`, `Changements`, `Corrections`…): `node scripts/check-changelog.mjs` compares them. Tooling, CI, website and dev dependency changes are not listed. `Unreleased` describes the difference with the latest stable: a change to something only published in beta edits or deletes its line instead of adding one. See [`README.md`](README.md#releases).
- **User guide**: a change that alters what the user sees or does (install, settings, messages, troubleshooting) updates [`docs/user-guide.md`](docs/user-guide.md) and its French version [`docs/user-guide.fr.md`](docs/user-guide.fr.md) together, with the app's labels from `locales/`.
- **Stacked PRs**: never merge into a stack branch, it is updated by rebase; see [`commits.md`](docs/conventions/commits.md#stacked-prs).
- If a rule of these conventions looks wrong, say so rather than work around it.

## Naming

| Item | Convention | Examples |
|---|---|---|
| Component | PascalCase, at least two words | `SettingRow.vue`, `HotkeyInput.vue` |
| View | `View` suffix | `HomeView.vue` |
| Wrapper | `hXxx.vue`, imported as `HXxx`, tag `<h-xxx>` | `hButton.vue` |
| Variable, function (TypeScript) | camelCase, in English | `selectedName`, `startRefreshing` |
| Module constant (TypeScript) | UPPER_SNAKE_CASE | `REFRESH_MS` |
| Boolean | `isXxx`, `hasXxx`, `canXxx`, `showXxx` (Rust: `is_xxx`, `has_xxx`…) | `isRestarting`, `showFooter` |
| Loader (`useLoader`) | The running action, in *-ing* | `saving`, `switching` |
| Event handler | `handleXxx`, or the verb of its action; never `onXxx` | `handleKeyDown`, `generateSecret` |
| Template ref | `Ref` suffix | `inputRef` |
| Type, interface | PascalCase; `interface` for an object, `type` for a union | `VideoFormat`, `WindowMode` |
| Store | `useXxxStore`, same file name and id | `stores/status.ts`, `useStatusStore`, `"status"` |
| Emitted event | camelCase, past participle | `saved`, `itemClick` |
| CSS class | kebab-case, prefixed with the component name | `.layout-tile`, `.home-title` |
| Rust | Rust conventions: `snake_case`, `CamelCase` for types, `SCREAMING_SNAKE_CASE` for constants | `remote_abs_motion`, `HookWatch`, `ACTIVITY_INTERVAL` |

`yarn lint` checks these names in the front end, except for booleans and CSS classes, and the past participle of events. For event handlers, it only refuses `onXxx`.

## Language, text and comments

- Say **host** and **client**, never PC or Mac: in the UI, the overlay, the logs, the comments and the docs. A system is only named in code specific to it (`server/src/windows/`, `client-core/src/macos/`).
- **English first for everything technical**: identifiers, logs, technical error messages, code comments, technical docs (`README.md`, `AGENTS.md`, `docs/`), scripts and CI. Only commit and PR descriptions stay in French (see [`commits.md`](docs/conventions/commits.md)). Straight quotes everywhere: `"Remove"`, not `« Remove »`. **`lint`** (front end)
- **Displayed text**: never hard-coded. It lives in `locales/fr.json` and `locales/en.json` (the `app` section for the window), with straight quotes too. The user picks the language in the settings.
- **No comment by default.** A comment only exists if, without it, someone reading or changing the merged code would get it wrong: a constraint that the code does not show, a surprising behavior of Windows, macOS, Naive UI or Tauri, a security choice. For example, in `hRadioButton.vue`: `NRadioGroup` recognizes its buttons by their component name.
- **The test: will it help, six months from now, someone who discovers the file?** A comment that only served during development or debugging is removed before the PR.
- **Never a comment to**:
  - say what the code does, or what a field or a function already named for it is;
  - recall how Vue, Naive UI, Rust or the browser work;
  - tell the development history: what existed before, what was tried, why it was not done another way;
  - repeat a rule of these conventions or the message of a lint rule.
- **Never a comment in a Vue `<template>`** once the PR is ready; an intermediate commit may have some. A reason worth keeping goes in the script or the style, next to what it explains.
- **Before marking a PR ready**, reread its diff and remove the comments that break these rules.
- Exception in Rust: every `unsafe` block keeps its `// SAFETY:` comment, which says why the call is sound.
- A comment fits on one line if possible.
- No commented-out code: git history keeps it.
- No leftover `console.log`. **`lint`** `console.warn` and `console.error` stay for a real diagnosis. In Rust, no `println!` and no `dbg!`: logs go through `log::…`.

## Avoid (front end)

| Avoid | Instead |
|---|---|
| `defineProps({ size: { type: String as PropType<…> } })` | `defineProps<{ size?: … }>()` |
| `props.size` | `size`, destructured |
| `defineEmits(["saved"])` | `defineEmits<{ saved: [] }>()` |
| A `value` prop + a hand-written `update:value` emit | `defineModel` |
| Changing a prop, even deep inside (`config.role = …`) | `defineModel("config")` and `v-model:config` in the parent |
| `<n-button>` in a view or a component | `<h-button>`, or a new wrapper |
| A wrapper that copies every Naive prop | `extends /* @vue-ignore */ XxxProps` |
| A Naive boolean redeclared with no default (`const { disabled } = …`) | `disabled = undefined` |
| `useAttrs()` read in a `computed` | `v-bind="$attrs"` in the template |
| `style="margin-top: 8px"` | A named class in scoped SCSS |
| `const inputRef = ref()` for a template ref | `useTemplateRef("inputRef")` |
| `const handleClick = () => {}` | `function handleClick() {}` |
| `if (!isReady) { return; }`, then the rest | `if (isReady) { … }`, the rest inside the `if` |
| Four levels of nested blocks | A named function for the inner block |
| A `watch` that copies a derived value | `computed` |
| `Object.assign`, destructuring or `toRefs` on a `reactive` | An object `ref`: `form.value = { … }` |
| `any` | The exact type, or `unknown` |
| `import … from "@/stores/status.ts"`, or `../stores/status` | `import … from "@/stores/status"` |
| `@click="$router.push(…)"` | A function that calls `router.push` |
| `clientCore.…` or `invoke(…)` in a component | A store action |
| `useMessage()` or `useNotification()` from `naive-ui` | `useAppMessage()` |
| `const saving = ref(false)`, set to `true` then `false` | `const saving = useLoader()` and `await saving.run(…)` |
| An empty `<style scoped></style>` | No `<style>` block |
| A `v-if` that makes an element appear all at once | A transition (`fade`, `<expand-transition>`) or a skeleton (`h-skeleton`): see [`components.md`](docs/conventions/components.md#nothing-appears-all-at-once) |
