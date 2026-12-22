import { quoteForShell } from "@/utils/shell";
import type { ActionSettings } from "@/types/Action";
import type { LocateArguments } from "@/utils/locate";

export const DEFAULT_BASKUL_PATH = "/Applications/Baskul.app/Contents/MacOS/baskul";

// Baskul takes an empty position or display as not given: the button and the shortcut have no position
export function baskulCommands(path: string): Pick<ActionSettings, "take" | "release"> {
  const baskul = quoteForShell(path);
  return {
    take: `${baskul} switch "$MIROAR_HOST_ALIAS" --at "$MIROAR_X,$MIROAR_Y" --display "$MIROAR_DISPLAY" --no-bubble`,
    release: `${baskul} switch here`,
  };
}

export const BASKUL_RETURN_ARGUMENTS: LocateArguments = {
  host: "$BASKUL_FROM",
  x: "$BASKUL_FROM_X",
  y: "$BASKUL_FROM_Y",
  display: "$BASKUL_FROM_DISPLAY",
};
