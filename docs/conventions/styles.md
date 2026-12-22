# Styles

Rules marked **`lint`** are checked by `yarn lint`.

In order of preference:

1. **An `h-*` component** for layout: `<h-flex vertical>`, `<h-grid>`, rather than a hand-written `display: flex`.
2. **A shared class** from `assets/main.scss` for what comes back everywhere: `.mono` (monospace font), `.help-text` (help text under a label), `.small-text`, `.break-all`.
3. **A named class in `<style lang="scss" scoped>`** for everything else: margins, widths, states (`:hover`), animations, media queries. **`lint`** (`lang="scss"`)

And:

- **No hard-coded `style` attribute**: `class="advanced-select"` and `.advanced-select { width: 220px; }`, rather than `style="width: 220px"`. A `:style` is only for values computed at render time (position of the item being dragged, number of grid columns).
- Design values (bar height, gaps, text sizes, monospace font): the variables of `assets/variables.scss`, with `@use "@/assets/variables";` then `variables.$bar-height`. A value that comes back becomes a variable.
- Radii: those of the Naive UI theme, never copied into SCSS. `v-bind("themeVars.borderRadius")` (or `borderRadiusSmall`) with `useThemeVars()`; for the radius of floating panels, which is not among the common variables, `PANEL_RADIUS` from `utils/naiveTheme.ts`.
- Colors: those of the Naive UI theme, with `useThemeVars()` and `v-bind()` in the style. No hard-coded color that only works in one theme. A tint of the accent color is written `color-mix(in srgb, v-bind("colors.accent") variables.$accent-tint, transparent)`.
- Identity colors that Naive UI does not draw (gradient name, animated background): computed from the theme (`withAlpha`, `rotateHue` from `utils/color.ts`), never a separate CSS variable. See [`docs/identity.md`](../identity.md).
- Always `scoped`. Shared classes live in `assets/main.scss`.
- A non-scoped `<style>` in a component only serves to target content teleported out of the component (dropdown, modal), with a comment that says so.
- `:deep()` is used in wrappers to adjust the inside of a Naive UI component. Elsewhere, it is a sign that the wrapper lacks a prop or a variant.
- Classes in kebab-case, prefixed with the component name (`.layout-tile`, `.layout-tile--on`), or nested under its root class.
- **The document never scrolls, only the intended areas do**, with Naive UI's scrollbar: `:native-scrollbar="false"` on the layout components, `NScrollbar` (in a wrapper) for any other area, never a bare `overflow: auto`. `assets/main.scss` sets `overscroll-behavior` once for all, so that macOS only stretches these areas and not the whole window.

## Pitfall: `NGrid` in `responsive="self"` mode

`NGrid` in `responsive="self"` mode does not get the parent's scoped style attribute: a scoped class set on `<h-grid responsive="self">` has no effect. Put the class on a container around it (see the machine grid of `HomeView`).
