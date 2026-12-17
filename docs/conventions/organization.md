# Front-end organization

Rules marked **`lint`** are checked by `yarn lint`.

## `app/src/` folders

| Folder | Contents | Naming |
|---|---|---|
| `App.vue`, `AppLayout.vue` | `App.vue`: Naive UI providers (theme, language, messages, dialogs). `AppLayout.vue`: the window frame (side menu, header, footer) | |
| `components/c/` | Wrappers of the Naive UI components, kept to a minimum: only what they add or change ([see wrappers.md](wrappers.md)). No business logic | `hXxx.vue`, imported as `HXxx`, used as `<h-xxx>` |
| `components/` | Application components; `components/settings/` for the settings sections | PascalCase, at least two words: `SettingRow.vue`, `ConnectionSection.vue` |
| `views/` | Routed pages | `XxxView.vue` |
| `stores/` | Pinia stores, the only ones that call Miroar | `status.ts` → `useStatusStore()`, id `"status"` |
| `composables/` | `useXxx()` functions tied to the running application: state, service (messages), Vue reactivity or lifecycle | `useXxx.ts` |
| `utils/` | TypeScript functions and constants independent of the running application (computations, formats, constants), clients (`clientCore`, translations). One file per subject | camelCase, named after the subject: `hotkey.ts`, never `utils.ts` or `helpers.ts` |
| `types/` | Shared types, one file per subject; `types/components/` for the public types of components (`HLogInst`) | PascalCase: `Video.ts` |
| `models/` | Static data and its type, if needed. No functions: they go in `utils/` **`lint`** | PascalCase, named after the type. Constants in UPPER_SNAKE_CASE **`lint`** |
| `assets/` | Global styles (`variables.scss`, `main.scss`), logo | |
| `mocks/` | Fake backend for `yarn dev:mock` (the front end alone in a browser), loaded by `main.ts` in that mode only and absent from the build | camelCase: `tauri.ts` |
| `router/` | Routes | |

Translations are outside `app/`, in `locales/` at the repository root: the `app` section is the window's (a section for the Rust will be added if it ever shows text). They are imported through the `@locales/` alias.

The file names in these folders are checked by `yarn lint` (`scripts/check-names.mjs`). **`lint`**

## Stores, composables and `utils/`

- **Stores**: Pinia in setup mode (`defineStore("status", () => { … })`), with a `return` that lists explicitly what is public. In a component: `const statusStore = useStatusStore()`. A store is not destructured (it would lose reactivity), except with `storeToRefs`.
- **The client core is only called from stores**, through `utils/clientCore` (the Tauri commands of `app/src-tauri/src/commands.rs`). **`lint`** A store action shows its own error message and returns a boolean. The component only decides what it changes on screen.
- **Messages to the user**: `useAppMessage()` from `@/composables/`, which applies the project settings and also works in stores. Never Naive UI's `useMessage`: only `AppLayout`, placed under its provider, calls it to hand its API to the composable. **`lint`**
- **Composable**: a `useXxx()` function that gives a component or a store what it needs: a state (`useLoader`), an application service (`useAppMessage`, `useCopy`) or a behavior tied to the Vue lifecycle (`useCurrentTime`). A function that only computes a result from its parameters goes in `utils/`.
- **No shared state in a module variable**: that is a store's job.
- **Native first**: `Array.prototype.find`, `some`, `structuredClone`… rather than a library.
