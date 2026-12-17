import type { GlobalThemeOverrides } from "naive-ui";
import { withAlpha } from "@/utils/color";

// Identité de Miroar : voir docs/identite.md

const FONT_FAMILY =
  'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", sans-serif';
const FONT_FAMILY_MONO =
  'ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace';

const COMMON: GlobalThemeOverrides["common"] = {
  fontFamily: FONT_FAMILY,
  fontFamilyMono: FONT_FAMILY_MONO,
  fontWeightStrong: "600",
  borderRadius: "8px",
  borderRadiusSmall: "6px",
  scrollbarWidth: "6px",
  scrollbarHeight: "6px",
  scrollbarBorderRadius: "6px",
};

interface Shades {
  color: string;
  hover: string;
  pressed: string;
}

type Family = "primary" | "info" | "success" | "warning" | "error";

// Une famille de couleurs Naive UI depuis trois teintes : Suppl, l'accompagnement, reprend le survol
function family(name: Family, { color, hover, pressed }: Shades): GlobalThemeOverrides["common"] {
  return {
    [`${name}Color`]: color,
    [`${name}ColorHover`]: hover,
    [`${name}ColorPressed`]: pressed,
    [`${name}ColorSuppl`]: hover,
  };
}

// Palette "Aube", teintes OKLCH 323 à 346° : loin du violet de Baskul et du vert de Metrx (docs/identite.md)
const ACCENT_LIGHT: Shades = { color: "#9a19a9", hover: "#b02dc0", pressed: "#851293" };
const ACCENT_DARK: Shades = { color: "#f9a8d4", hover: "#ffc5e3", pressed: "#de8fba" };

const STATUS: GlobalThemeOverrides["common"] = {
  ...family("success", { color: "#18a058", hover: "#36b36a", pressed: "#008948" }),
  ...family("warning", { color: "#d97706", hover: "#ee8a2c", pressed: "#bc6500" }),
  ...family("error", { color: "#dc2626", hover: "#f2403a", pressed: "#c00011" }),
};

const LIGHT: GlobalThemeOverrides["common"] = {
  ...STATUS,
  ...family("primary", ACCENT_LIGHT),
  ...family("info", { color: "#00768a", hover: "#008a9c", pressed: "#006372" }),
  bodyColor: "#faf5f8",
  cardColor: "#ffffff",
  modalColor: "#ffffff",
  popoverColor: "#ffffff",
  tableColor: "#ffffff",
  textColorBase: "#22171d",
  textColor1: "#22171d",
  textColor2: "#3d3037",
  textColor3: "#5e5158",
  placeholderColor: "#7d7077",
  iconColor: "#5e5158",
  borderColor: "#e3dbdf",
  dividerColor: "#ede5e9",
  tagColor: "#f5edf1",
  actionColor: "#fcf8fa",
  tabColor: "#f5edf1",
  hoverColor: withAlpha(ACCENT_LIGHT.color, 0.06),
  scrollbarColor: "rgba(34, 23, 29, 0.22)",
  scrollbarColorHover: "rgba(34, 23, 29, 0.36)",
};

const DARK: GlobalThemeOverrides["common"] = {
  ...STATUS,
  ...family("primary", ACCENT_DARK),
  ...family("info", { color: "#22d3ee", hover: "#57e6ff", pressed: "#00bbd4" }),
  bodyColor: "#110b0e",
  cardColor: "#1a1417",
  modalColor: "#1a1417",
  popoverColor: "#251e22",
  tableColor: "#1a1417",
  inputColor: "#251e22",
  textColorBase: "#f3ecf0",
  textColor1: "#f3ecf0",
  textColor2: "#d9cfd4",
  textColor3: "#b2a7ad",
  placeholderColor: "#8c8388",
  iconColor: "#b2a7ad",
  borderColor: "#352e32",
  dividerColor: "#251e22",
  tagColor: withAlpha(ACCENT_DARK.color, 0.12),
  actionColor: "#1a1417",
  tabColor: "rgba(255, 255, 255, 0.05)",
  hoverColor: withAlpha(ACCENT_DARK.color, 0.08),
  scrollbarColor: "rgba(243, 236, 240, 0.2)",
  scrollbarColorHover: "rgba(243, 236, 240, 0.34)",
};

/** Rayon des panneaux : cartes */
export const PANEL_RADIUS = "16px";

const COMPONENTS: GlobalThemeOverrides = {
  Card: {
    borderRadius: PANEL_RADIUS,
  },
  Button: {
    borderRadiusTiny: "6px",
    borderRadiusSmall: "8px",
    borderRadiusMedium: "8px",
    borderRadiusLarge: "10px",
    fontWeight: "500",
  },
  Menu: {
    borderRadius: "10px",
    itemHeight: "40px",
  },
  Tag: {
    borderRadius: "6px",
  },
};

export function themeOverrides(isDark: boolean): GlobalThemeOverrides {
  return {
    ...COMPONENTS,
    common: { ...COMMON, ...(isDark ? DARK : LIGHT) },
  };
}
