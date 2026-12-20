export type TakeTrigger = "click" | "doubleClick" | "optionClick" | "off";

export type ActionEvent = "take" | "release" | "started" | "stopped";

/** One shell command per event; empty: nothing runs */
export interface ActionSettings {
  takeTrigger: TakeTrigger;
  take: string;
  release: string;
  started: string;
  stopped: string;
}

export type ActionStatus = "succeeded" | "failed" | "timedOut" | "notStarted";

export interface ActionResult {
  status: ActionStatus;
  code: number | null;
  millis: number;
  /** First line of the error output, otherwise of the output */
  message: string;
}
