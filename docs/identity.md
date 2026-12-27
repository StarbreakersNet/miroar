# Visual identity

Logo: **"Open screen"**. A sun rises in a screen with no bottom edge: the horizon replaces the edge, and the striped reflection runs below it, like the host's picture sent back on the client. The UI takes Baskul's design (system fonts, panels, dark theme if the system is dark); only the palette changes, so that each Starbreakers app has its own color.

## Files

| File | Use |
|---|---|
| `brand/logo/miroar-mark.svg` | Color mark, from about 48 px |
| `brand/logo/miroar-mark-small.svg` | Simplified mark for 16 to 32 px; copied to `app/src/assets/logo.svg` for the sidebar |
| `brand/logo/*-mono.svg`, `miroar-wordmark.svg` | Monochrome in `currentColor` |
| `brand/logo/miroar-logo-dark-bg.svg`, `miroar-logo-light-bg.svg` | Mark and name (Space Grotesk SemiBold as outlines, nothing to embed) |
| `brand/logo/reserve/miroar-mark-1a.svg` | "Water mirror" option, kept in reserve |
| `brand/app-icon.svg`, `app-icon-small.svg` | Icon sources (1024 px macOS template; the small one for 48 px and below) |
| `brand/windows-icon.svg`, `windows-icon-small.svg` | Windows icon sources (`icon.ico`, `Square*Logo.png`): edge to edge, since Windows draws icons without the macOS margin |
| `brand/installer/` | Pictures of the Windows installer and of the macOS disk image, exported to `app/src-tauri/installer/` |
| `app/src-tauri/icons/` | App icons, including `tray/trayTemplate*.png` for the macOS menu bar |
| `app/src/utils/naiveTheme.ts` | Naive UI theme |
| `app/src/assets/tokens.css` | The same colors as `--mr-*` variables, for what Naive UI does not draw |
| `brand/tools/` | Logo and icon generator |

Do not run `yarn tauri icon`: it regenerates everything from a single image and would lose the simplified mark of the small sizes. To change the logo, change `brand/tools/marks.py` then:

```bash
pip install cairosvg fonttools pillow
python3 brand/tools/build.py SpaceGrotesk-SemiBold.ttf /tmp/miroar-brand
```

and copy the generated files to the places above.

## "Aube" palette

OKLCH hues 323 to 346°, 38° away from Baskul's purple (285°) and far from Metrx's green (153°). Info in cyan (212°). Success, warning and error are StarbreakersNet's.

| Role | Dark | Light |
|---|---|---|
| Background | `#110b0e` | `#faf5f8` |
| Surface | `#1a1417` | `#ffffff` |
| Border | `#352e32` | `#e3dbdf` |
| Text | `#f3ecf0` | `#22171d` |
| Secondary text | `#b2a7ad` | `#5e5158` |
| Primary | `#f9a8d4`, dark text on it | `#9a19a9`, white text on it |
| Hover / pressed | `#ffc5e3` / `#de8fba` | `#b02dc0` / `#851293` |
| Info | `#22d3ee` | `#00768a` |
| Brand gradient | `#f9a8d4` → `#c026d3` | same |

The scenes that draw a host (`components/scene/HostScene.vue`) are the logo brought to life: the frame takes the display's proportions, and the sun's height is the state (down: out of reach, on the horizon: ready, up: streaming). Their sky, water and glass colors, and the four steps of the latency bar, are `--mr-*` variables of `tokens.css`, each with a dark and a light value. Scenes only move with transforms and opacity, and never loop: the client may be decoding at the same time.

The settings pages reuse the same world: `SunrisePicture.vue` stands for the streamed picture, `HorizonSteps.vue` for the moments of a stream or of a start (a sun rises on the active ones), `SceneTile.vue` for a host or an installed version.

The side menu has no color of its own where the system draws a material behind the window (macOS sidebar, Mica on Windows 11): no tint is added to it. Elsewhere it takes the surface color.

Contrast: main text 16.8:1 in dark, dark primary 10:1 with its text, light primary 6.8:1 with white text.
