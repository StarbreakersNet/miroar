import type { ActionSettings } from "@/types/Action";

export const DEFAULT_BASKUL_PATH = "/Applications/Baskul.app/Contents/MacOS/baskul";

const PLAIN_PATH = /^[\w@%+=:,./-]+$/;

function quoteForShell(path: string) {
  return PLAIN_PATH.test(path) ? path : `'${path.replaceAll("'", "'\\''")}'`;
}

// Baskul takes an empty position or display as not given: the button and the shortcut have no position
export function baskulCommands(path: string): Pick<ActionSettings, "take" | "release"> {
  const baskul = quoteForShell(path);
  return {
    take: `${baskul} switch "$MIROAR_HOST_ALIAS" --at "$MIROAR_X,$MIROAR_Y" --display "$MIROAR_DISPLAY" --no-bubble`,
    release: `${baskul} switch here`,
  };
}
