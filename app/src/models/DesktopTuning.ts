import type { DesktopTuning } from "@/types/Video";

export interface DesktopTuningField {
  name: keyof DesktopTuning;
  min: number;
  max: number;
  step: number;
  unit: "px" | "ms";
  /** What the core counts in one of the unit shown */
  perUnit: number;
}

// The host has the same bounds: `within_bounds` in protocol/src/desktop_tuning.rs
export const DESKTOP_TUNING_FIELDS: DesktopTuningField[] = [
  { name: "edgeTrim", min: -4, max: 16, step: 1, unit: "px", perUnit: 1 },
  { name: "cornerRadius", min: 0, max: 32, step: 1, unit: "px", perUnit: 1 },
  { name: "panelTrim", min: -32, max: 32, step: 1, unit: "px", perUnit: 1 },
  { name: "panelRadius", min: 0, max: 32, step: 1, unit: "px", perUnit: 1 },
  { name: "motionMarginUs", min: 0, max: 10, step: 0.5, unit: "ms", perUnit: 1000 },
  { name: "motionShiftUs", min: -10, max: 10, step: 0.5, unit: "ms", perUnit: 1000 },
];
