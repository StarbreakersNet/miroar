import type { ActionEvent, ActionSettings, TakeTrigger } from "@/types/Action";

export const TAKE_TRIGGERS: TakeTrigger[] = ["click", "doubleClick", "optionClick", "off"];

export const TAKE_EVENTS: ActionEvent[] = ["take", "release"];

export const STREAM_EVENTS: ActionEvent[] = ["started", "stopped"];

export interface ActionVariable {
  name: string;
  /** Under `settings.actions.variable` */
  key: string;
}

export const ACTION_VARIABLES: ActionVariable[] = [
  { name: "MIROAR_EVENT", key: "event" },
  { name: "MIROAR_TRIGGER", key: "trigger" },
  { name: "MIROAR_HOST_NAME", key: "hostName" },
  { name: "MIROAR_HOST_ALIAS", key: "hostAlias" },
  { name: "MIROAR_HOST_ID", key: "hostId" },
  { name: "MIROAR_HOST_ADDRESS", key: "hostAddress" },
  { name: "MIROAR_DISPLAY", key: "display" },
  { name: "MIROAR_X", key: "x" },
  { name: "MIROAR_Y", key: "y" },
];

const BASKUL = "/Applications/Baskul.app/Contents/MacOS/baskul";

export const BASKUL_COMMANDS: Pick<ActionSettings, "take" | "release"> = {
  take: `${BASKUL} switch "$MIROAR_HOST_ALIAS"`,
  release: `${BASKUL} switch here`,
};
