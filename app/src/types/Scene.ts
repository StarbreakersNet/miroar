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
