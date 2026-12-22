# Writing a component

Rules marked **`lint`** are checked by `yarn lint`.

## Anatomy of a component

A complete component, following every rule below:

```vue
<script setup lang="ts">
import { computed } from "vue";
import HButton from "@/components/c/hButton.vue";
import HCard from "@/components/c/hCard.vue";
import HFlex from "@/components/c/hFlex.vue";
import HText from "@/components/c/hText.vue";
import { useLoader } from "@/composables/useLoader";
import { useStatusStore } from "@/stores/status";
import { osLabel } from "@/utils/os";
import type { Peer } from "@/types/Daemon";

const isExpanded = defineModel<boolean>("expanded", { default: false });

const { peer, canSwitch = false } = defineProps<{
  peer: Peer;
  /** Shows the "Go to" button */
  canSwitch?: boolean;
}>();

const emit = defineEmits<{
  switched: [peer: Peer];
}>();

const statusStore = useStatusStore();

const switching = useLoader();

const subtitle = computed(() => `${osLabel(peer.os)} · ${peer.name}`);

async function handleSwitch() {
  if (await switching.run(() => statusStore.switchTo(peer.name))) {
    emit("switched", peer);
  }
}
</script>

<template>
  <h-card class="peer-card" size="small">
    <h-flex justify="space-between">
      <h-text strong>{{ peer.name }}</h-text>
      <h-flex>
        <h-button quaternary size="small" @click="isExpanded = !isExpanded">{{ $t("common.details") }}</h-button>
        <h-button v-if="canSwitch" :loading="switching.loading" size="small" @click="handleSwitch()">
          {{ $t("home.goTo") }}
        </h-button>
      </h-flex>
    </h-flex>
    <p v-if="isExpanded" class="peer-card-subtitle">{{ subtitle }}</p>
  </h-card>
</template>

<style lang="scss" scoped>
@use "@/assets/variables";

.peer-card-subtitle {
  margin-top: 8px;
  font-size: variables.$font-size-help;
}
</style>
```

- **Block order**: `<script setup lang="ts">`, then `<template>`, then `<style lang="scss" scoped>`. **`lint`**
- **No empty block**: a component with no style has no `<style>`. **`lint`**
- **Order in the script**:
  1. imports **`lint`**;
  2. local types (`interface Props`…);
  3. macros, in the order `defineOptions`, `defineModel`, `defineProps`, `defineEmits`, `defineSlots` **`lint`**;
  4. module constants (`REFRESH_MS`);
  5. stores, router and composables (`const statusStore = useStatusStore()`);
  6. state (`ref`, `reactive`) and derived values (`computed`);
  7. functions;
  8. `watch`;
  9. lifecycle hooks (`onMounted`…);
  10. `defineExpose` **`lint`**.

  In a long component, group by feature instead (state, `computed` and functions of drag and drop together), with a comment at the top of the group.

## Script

### TypeScript

- Always `<script setup lang="ts">`: no Options API, no classic `<script>`, no JavaScript. **`lint`**
- No `any` **`lint`**: take the exact type (Naive UI exports its own: `ButtonProps`, `FormRules`…) or `unknown`, narrowed afterwards.
- `import type` for what is only a type (required by `verbatimModuleSyntax`, `yarn type-check` reports it).
- Internal imports through the `@/` alias, without the `.ts` extension: `@/stores/status`. Translations, outside `app/`, go through the `@locales/` alias. **`lint`**
- Suggested import order: `vue` and libraries, then `@/components/…` components, then the rest of `@/…`, then the `import type`.

### Props

Props are **typed** and **destructured** (Vue 3.5 syntax). **`lint`**

```ts
const { size = "medium", disabled = false, tooltip } = defineProps<{
  size?: ButtonProps["size"];
  disabled?: boolean;
  /** Tooltip text, no tooltip if empty */
  tooltip?: string;
}>();
```

- The type is the only source of truth: no `PropType` **`lint`**. The compiler generates the runtime declaration.
- **Default values** are written in the destructuring. A required prop has no `?`.
- Beyond a few props, or to extend a type, declare an `interface Props` above the macros.
- A `/** … */` comment on each prop whose name is not enough: the IDE shows it on hover, in the parent.
- Props are used **directly**, in the script as in the template: `size`, never `props.size`. Destructured variables stay reactive.
- For a `watch` or a composable, pass a getter: `watch(() => size, …)`. Writing `watch(size, …)` is a compile error.
- **Booleans**: a missing boolean prop is `false`. For it to stay `undefined` (a wrapper that lets Naive UI decide), write `disabled = undefined` in the destructuring. Writing `boolean | undefined` in the type is not enough.
- Never change a prop. **`lint`** Emit an event or use `defineModel`.
- **In a wrapper**, do not redeclare the Naive props: only declare what the wrapper adds or changes, and the rest goes through `$attrs`, typed. See [wrappers.md](wrappers.md).

### Events

```ts
const emit = defineEmits<{
  connected: [];
  select: [key: string];
}>();
```

- Typed declaration, with the named-tuple syntax above. **`lint`**
- The name says what happened, not what the parent should do: `saved`, `switched`, `removed`.
- Names in camelCase in the script (`emit("itemClick")`), listened to in kebab-case in the template (`@item-click`). **`lint`**
- Emit with the `emit` constant, in the template too, rather than with `$emit`. **`lint`**
- **In a wrapper**, do not redeclare the Naive events: they go through `$attrs`, typed. `defineEmits` is only for events the wrapper adds or intercepts. See [wrappers.md](wrappers.md).

### v-model

- `defineModel` rather than a hand-written prop and `update:xxx` event. **`lint`**
- Application component: `defineModel()` gives `v-model`, `defineModel("expanded")` gives `v-model:expanded`. The type is passed as a parameter, `defineModel<boolean>("expanded")`, never through the `type` option. **`lint`**
- In a wrapper, v-model goes through `$attrs` on its own ([see wrappers.md](wrappers.md)). Only declare `defineModel("value")` if the wrapper must read or change the value, and then keep Naive UI's name (`value`, `show`, `checked`).

### State and reactivity

- `reactive` for a **collection** of related values:
  - an object that groups them: form model passed to `<h-form :model>`, filters, display options;
  - a list changed in place, with `push` or `splice`.
- `ref` for a single value (boolean, text, number, selected item), and for a list replaced in one go (`items.value = await …`).
- A `reactive` is changed **field by field, and only that way**: no `Object.assign` **`lint`**, no destructuring, no `toRefs` **`lint`**. If it needs to be replaced in one go (values reloaded from the server, reset) or split into pieces, it should have been an object `ref`: `const filters = ref({ … })`, then `filters.value = { … }`.
- A value derived from another is a `computed`, never a `watch` that copies.
- **A parent's data is changed through `defineModel`**, never by changing a prop, even deep inside: the settings sections get `v-model:config` and write to `config.value`.
- A `watch` that must also run on mount takes `{ immediate: true }`: do not copy its code into `onMounted`.
- Template refs: `useTemplateRef<Type>("formRef")` **`lint`**, with a name that ends in `Ref` **`lint`**. An unused `ref="…"` is removed. **`lint`**
- Anything started on mount (`setInterval`, listener on `window`) is stopped in `onBeforeUnmount`. Views stay in memory (`keep-alive`): also start in `onActivated` and stop in `onDeactivated` (see `composables/useCurrentTime.ts`).
- No shared state in a module variable (`let x` outside the component): that is a store's job.

### Functions

- Declared with `function` **`lint`**. Arrow functions stay for inline callbacks (`items.filter(item => …)`).
- Event handlers: `handleXxx` (`handleKeyDown`, `handlePointerUp`), or the verb of the action when the function only does that (`generateSecret`, `goTo`). Never `onXxx` **`lint`**. For a modal: `openXxx` and `closeXxx`.
- `async` / `await`, not `.then()` **`lint`**. Loading indicators go through `useLoader()` (see [Loaders](#loaders)).
- **Short and single-purpose**: a function does one thing, and its name says which (`isListeningToDaemon`, `applyCaptureState`). A `handleXxx` handler reads like a summary: it checks the conditions and hands the work to named functions.
- **Conditions in the positive, with the code that depends on them inside the `if`**: the indentation shows what only runs under that condition. No early exit: no empty `return;` **`lint`**, no `continue` in a loop **`lint`**.
- **At most three levels of nested blocks** **`lint`**. Every block counts (`if`, `for`, `switch`, `try`…), but `else` and `else if` add no level, and a callback (`.some(item => …)`, `saving.run(async () => …)`) starts again from zero. Beyond that, extract a named function: growing nesting is the sign that a function does too much.
- **Two other signs that something should be extracted**: a function name that would need an "and", or a block you would want to precede with a comment saying what it does. The block becomes a function, and the comment becomes its name.
- **`return value`** as soon as the result is known, including in each `case` of a `switch` (`describeUpdate` in `AboutView`). In a function that returns nothing, each `case` ends with `break`. **`lint`**

Recording a shortcut in `HotkeyInput`, once split up:

```ts
function isListeningToDaemon() {
  return isRecording.value && isDaemonCapturing.value;
}

/** Returns `true` while Miroar is waiting for the key combination */
function applyCaptureState(state: CaptureState | null) {
  let isWaiting = false;
  if (state?.state === "done") {
    finish(state.hotkey);
  } else if (state?.state === "waiting") {
    isWaiting = true;
  } else {
    stop();
  }
  return isWaiting;
}

async function waitForDaemonHotkey() {
  let isWaiting = true;
  while (isWaiting && isListeningToDaemon()) {
    await new Promise(resolve => setTimeout(resolve, POLL_MS));
    if (isListeningToDaemon()) {
      const state = await hotkeyCapture.poll();
      isWaiting = isListeningToDaemon() && applyCaptureState(state);
    }
  }
}
```

### Loaders

A loading indicator is a `useLoader()` from `@/composables/useLoader`, never a `ref(false)` set to `true` then `false`.

```ts
const switching = useLoader();

async function goTo(target: string) {
  await switching.run(() => statusStore.switchTo(target));
}
```

```vue
<h-button :loading="switching.loading" @click="goTo(machine.target)">{{ $t("home.goTo") }}</h-button>
```

- **`run()` by default**: the loader stays active for the duration of the task and stops even if it throws. `run()` returns the task's result, typed. Always write `await` before it. **`lint`**
- For several `await` in a row: `await saving.run(async () => { … })`.
- **Overlapping calls**: the loader counts the running calls, and stays active until the last one ends.
- `saving.loading` (boolean) and `saving.count` (number) are read **without `.value`**, in the script as in the template. The loader is a `reactive` object: do not destructure it. **`lint`**
- **`start()` / `stop()`** only for a loading spread over several functions or events (started on click, stopped in a `@load`). `stop()` then goes in a `finally` whenever possible.
- Several loaders watched together: `const busy = computed(() => isAnyLoading(saving, deleting))`. For a collection of loaders (one per list item…): `isAnyLoading(...Object.values(loaders))`.
- Loader name: the running action, in *-ing*: `saving`, `switching`, `checking`. **`lint`**

## Template

- Tags in kebab-case: `<h-button>`, `<setting-row>`, `<layout-editor>`. **`lint`**
- **Never a Naive UI component (`n-*`) outside `components/c/`** **`lint`**. Use the `h-*` wrapper. If it does not exist, create it ([see wrappers.md](wrappers.md)): it prepares the ground for custom behavior. Only exception: the providers of `App.vue`.
- Attributes in kebab-case (`:primary-name`) **`lint`**. A true boolean in shorthand (`strong`, not `:strong="true"`) **`lint`**. The same-name shorthand is allowed: `:peers` for `:peers="peers"`.
- Short expressions: beyond one comparison or one ternary, use a `computed` or a function. A nested ternary is refused. **`lint`**
- Events:
  - with a named handler, called with parentheses: `@click="handleSubmit()"` **`lint`**;
  - inline code is for simple assignments: `@click="showModal = true"`;
  - no `$router` in the template: navigate from a script function. **`lint`**
- `v-for` always with a stable `:key`, taken from the data (id, name), not the index. **`lint`** Never a `v-if` on the same element as a `v-for`. **`lint`**
- No comment in the template of a PR ready for review: the reason goes in the script or the style (see [`AGENTS.md`](../../AGENTS.md)).
- Displayed text: always `$t("…")`, never hard-coded (see [`AGENTS.md`](../../AGENTS.md)).
- `v-show` for what is shown and hidden often, `v-if` for the rest: in both cases inside a transition (see below).
- When a component gets several slots, each has its `<template #name>`, `#default` included.

## Nothing appears all at once

Anything that appears, disappears or moves under the user's eyes does so **with a transition**, or **in a place held by a skeleton** (`h-skeleton`) while loading. A `v-if`, `v-else` or `v-show` that changes while the page is shown is always inside a transition.

| Case | Transition |
|---|---|
| An element that overlays or pushes nothing (tag, button in a row, drag-and-drop ghost) | `<transition name="fade">` |
| Two contents in the same place (`v-if` / `v-else`) | `<transition mode="out-in" name="fade">` |
| A block that pushes what follows (alert, row, detail) | `<expand-transition>`: animated height |
| A list (`v-for`) | `<expand-transition group>`, or a `<transition-group>` named in the component |
| A settings row that depends on another value | `<setting-row :show="…">` rather than a `v-if` on the row |
| Data not loaded yet | `h-skeleton` in place of the content, then `fade` in `out-in` |

- The `fade` and `expand` transitions are in `assets/main.scss`, with their motionless version (`prefers-reduced-motion`). A transition specific to a component is named with its prefix (`home-tile`) and declared in its `<style>`.
- No margin on what animates in height: the gap is the `padding` of a container (`<div class="home-notice">` around the alert), otherwise it appears all at once. For the same reason, a block that appears in an `h-flex` with spacing (`:size`) is placed outside that `h-flex`.
- A child recognized by its Naive UI parent (`h-grid-item`, `h-tab-pane`, `h-descriptions-item`) cannot be wrapped in a transition: animate its content, disable it (`disabled`) instead of removing it, or switch to a CSS grid with `<transition-group>`.
- What does not change during the component's life is not concerned (a structural prop such as `icon` on `setting-row`).
