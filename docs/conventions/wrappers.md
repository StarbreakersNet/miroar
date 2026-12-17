# `components/c/` wrappers

Rules marked **`lint`** are checked by `yarn lint`.

An `hXxx.vue` wrapper (in `app/src/components/c/`) is the only way into a Naive UI component `NXxx`. It carries the project's default values and custom props. It is also the only place to change if a Naive component changes or is replaced.

In Miroar, the wrappers do not change any Naive default value today: the display is Naive UI's. They prepare the ground for custom behavior.

## Principle: the minimum, only what the wrapper adds or changes

A wrapper only holds what it adds to the Naive component or what it changes there: custom props, project defaults, extra behavior. Everything else (props, events, `v-model`, slots) goes through as is, without being copied.

Any Naive prop the wrapper does not declare goes as is to the Naive component, through `$attrs`. Naive then applies its own behavior:
- its default values;
- its handling of booleans;
- inheriting `size` or `disabled` from an `h-form-item`.

In the parent, the typing is **Naive's**, thanks to `/* @vue-ignore */`. This comment tells the Vue compiler not to generate runtime props, but TypeScript and the IDE still see the full type. On hover, `size` on `<h-button>` therefore shows the same type as on `<n-button>`, and autocompletion offers the same values.

| The prop is… | Write |
|---|---|
| A Naive prop the wrapper does not touch | Nothing: it goes through `$attrs` |
| A custom prop | Declared in `Props`, with a `/** … */` comment |
| A Naive prop the wrapper reads in its script | Redeclared, then passed explicitly to the Naive component. A boolean is written `disabled?: boolean`, with `= undefined` as default. Another prop takes Naive's type: `themeOverrides?: ButtonProps["themeOverrides"]` |
| A Naive prop whose default the project changes | Redeclared with the project's default (`wrap = false`, for example), then passed on |

**Why `= undefined` for a redeclared boolean.** Vue gives `false` to a missing boolean prop, and that `false` overrides Naive's behavior. For example, an `h-input` that declares `disabled?: boolean` with no default is no longer disabled in a disabled `h-form`. With `disabled = undefined`, Naive decides as if it were used directly.

**Why `boolean` rather than `ButtonProps["disabled"]`.** With the indexed type, Vue generates no runtime type. In the wrapper's script, `<h-button disabled>` would then be `""` (falsy) instead of `true`.

## Wrapper with no custom prop

The simplest case: three macros, and everything else comes from Naive.

```vue
<script setup lang="ts">
import { NInput, type InputProps, type InputSlots } from "naive-ui";

defineOptions({ inheritAttrs: false });

defineProps</* @vue-ignore */ InputProps>();

defineSlots<InputSlots>();
</script>

<template>
  <n-input v-bind="$attrs">
    <template v-for="(_, name) in $slots" #[name]="slotProps">
      <slot :name="name as keyof InputSlots" v-bind="slotProps ?? {}" />
    </template>
  </n-input>
</template>
```

## Wrapper that exposes Naive methods

`hLog` gives access to the scrolling of `NLog`. The public type of the methods is in `app/src/types/components/c/hLog.ts`.

```vue
<script setup lang="ts">
import { NLog, type LogInst, type LogProps } from "naive-ui";
import { useTemplateRef } from "vue";

defineOptions({ inheritAttrs: false });

defineProps</* @vue-ignore */ LogProps>();

const logRef = useTemplateRef<LogInst>("logRef");

function scrollToBottom() {
  logRef.value?.scrollTo({ position: "bottom", silent: true });
}

defineExpose({ scrollToBottom });
</script>

<template>
  <n-log ref="logRef" v-bind="$attrs" />
</template>
```

## Marks Naive looks for on its children

Some Naive components recognize their children by a mark on the component. A child wrapper must copy it in `defineOptions`, with a comment, otherwise the child is ignored or drawn wrong:

| Wrapper | Mark | Looked for by |
|---|---|---|
| `hGridItem` | `__GRID_ITEM__: true` | `NGrid` |
| `hTabPane` | `__TAB_PANE__: true` (and `name` declared) | `NTabs` |
| `hDescriptionsItem` | `DESCRIPTION_ITEM_FLAG: true` | `NDescriptions` |
| `hRadioButton` | `name: "RadioButton"` | `NRadioGroup` (separators, border of the selected button) |

For a new child wrapper, look in Naive's code (`node_modules/naive-ui/es/<component>/src/`) for how the parent recognizes its children.

## Rules

- **With no custom prop: `defineProps</* @vue-ignore */ XxxProps>()`.** An empty `interface` that only extends is refused by the lint. **`lint`**
- **`defineOptions({ inheritAttrs: false })` and `v-bind="$attrs"` on the Naive component**: attributes, `class`, listeners and `v-model` reach the Naive component, even when the wrapper's root is another component that adds no box around it (the tooltip of `hButton`).
- **A root that is an element of the wrapper**: when the wrapper surrounds the Naive component with an element of its own, that root element takes the place in the parent's layout. `class` and `style` therefore go on the root element, so the parent's layout classes apply to the whole box. The rest of `$attrs` goes to the Naive component. Naive does the same: `NInput` puts the class on its root, and `inputProps` reaches the inner `<input>`.

  To do this, declare `class` and `style` as props: once declared, they leave `$attrs`, and `v-bind="$attrs"` only sends the rest to the Naive component.

  ```vue
  <script setup lang="ts">
  import { NXxx, type XxxProps, type XxxSlots } from "naive-ui";
  import type { HTMLAttributes } from "vue";

  interface Props extends /* @vue-ignore */ XxxProps {
    // Declared to leave $attrs: they go on the root element
    class?: HTMLAttributes["class"];
    style?: HTMLAttributes["style"];
  }

  defineOptions({ inheritAttrs: false });

  const { class: rootClass, style: rootStyle } = defineProps<Props>();

  defineSlots<XxxSlots>();
  </script>

  <template>
    <div :class="rootClass" :style="rootStyle" class="h-xxx">
      <n-xxx v-bind="$attrs">…</n-xxx>
    </div>
  </template>
  ```

  The `HTMLAttributes` types are those Vue gives `class` and `style` on an element: the parent can pass a string, an object or an array. To put other attributes on the root element (`id`, `data-*`), add a dedicated prop (`rootProps`), only on the day the need exists.
- **`v-bind="$attrs"` last.** The values computed by the wrapper then act as defaults, and what the parent passes explicitly wins. Declared props are not in `$attrs`, so the wrapper keeps control of them.
- **A component only needed in some cases is only created in those cases.** For example, a tooltip that only exists if a text is given: write `v-if` / `v-else`, even if the Naive component is repeated in both branches, rather than a tooltip that is always there and disabled.
- **Never `useAttrs()` in a `computed`.** The `attrs` object is not reactive, and the `computed` would keep a stale value. Bind `$attrs` in the template.
- **No re-emitting of Naive events**: they go through `$attrs`, typed. `defineEmits` is for custom events, or those the wrapper intercepts. Declaring `click` removes `onClick` from `$attrs`: the wrapper must then emit it itself.
- **Slots relayed all at once** by the loop over `$slots`. Only the slots the parent provides are relayed. This matters: Naive changes its rendering as soon as a slot exists, even empty (space held for an icon…).
- **A slot the wrapper renders itself** (title wrapped in a `div`, content added to the default slot) is written separately and removed from the loop: `v-for="(_, name) in slotsExcept($slots, 'title')"`, with `slotsExcept` from `@/utils/slots`. A slot that only has custom default content (the icon of `hImage` on error) does not need to be removed: the parent's slot, relayed by the loop, replaces the wrapper's.
- **Typed slots when Naive exports their type**: `defineSlots<XxxSlots>()`, and `name as keyof XxxSlots` in the loop. This is the case for `Alert`, `AnchorLink`, `Button`, `Card`, `Collapse`, `CollapseItem`, `DatePicker`, `Ellipsis`, `Image`, `Input`, `List`, `ListItem`, `Modal`, `Popconfirm`, `Popover`, `Select`, `Switch`, `TabPane`, `Tabs`, `Tag`, `Thing` and `Tooltip`. Otherwise, keep the loop without `defineSlots`. An unknown slot name is not reported, which is a Vue limitation.
- **Methods of the Naive instance** (`focus`, `scrollTo`…): exposed with `defineExpose`, and their public type described in `types/components/c/hXxx.ts` (see `HInputInst`, `HLogInst`).
- **No business logic**: no store, no router, no call to Miroar.

This strategy was checked on the Starbreakers website in November 2026 with Naive UI 2.43.1 and Vue 3.5.22, then in Miroar with Naive UI 2.45 and Vue 3.5: the 9 pages, in light and dark theme, are pixel-identical to the display without wrappers.
- **Typing**: `size`, `ghost`, `type`, `disabled`, `themeOverrides`, `onClick`, `value` and `onUpdate:value` have strictly the same type on the wrapper and on the Naive component.
- **Rendering**: classes, `type="submit"`, `tag`, slots, inheriting `size` and `disabled` from an `n-form-item` are identical to the Naive component. With a root element, `class` and `style` reach the root, and the Naive props (`size`, `value`, `placeholder`) reach the Naive component.

To check again after a major update of either.
