export type SceneState = "night" | "dawn" | "rising" | "live";

export interface SceneScreen {
  id: string;
  /** Written in the screen while it is not the chosen one */
  name: string;
  /** Width over height */
  ratio: number;
  canStream: boolean;
  /** Tooltip */
  note?: string;
}

/** A stop on a horizon line, lit when it is active */
export interface HorizonStep {
  key: string;
  label: string;
  isLit: boolean;
  note?: string;
}
