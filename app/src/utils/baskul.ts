import type { ActionSettings } from "@/types/Action";

export const DEFAULT_BASKUL_PATH = "/Applications/Baskul.app/Contents/MacOS/baskul";

const PLAIN_PATH = /^[\w@%+=:,./-]+$/;

function quoteForShell(path: string) {
  return PLAIN_PATH.test(path) ? path : `'${path.replaceAll("'", "'\\''")}'`;
}

export function baskulCommands(path: string): Pick<ActionSettings, "take" | "release"> {
  const baskul = quoteForShell(path);
  return {
    take: `${baskul} switch "$MIROAR_HOST_ALIAS"`,
    release: `${baskul} switch here`,
  };
}
