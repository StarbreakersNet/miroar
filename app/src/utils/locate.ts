import { quoteForShell } from "@/utils/shell";

export const DEFAULT_MIROAR_PATH = "/Applications/Miroar.app/Contents/MacOS/miroar";

export interface LocateArguments {
  host: string;
  x: string;
  y: string;
  display: string;
}

/** Run by a tool that shares the mouse, when it comes back from the host: answers where the cursor lands */
export function locateCommand(path: string, { host, x, y, display }: LocateArguments) {
  return `${quoteForShell(path)} locate "${host}" --at "${x},${y}" --display "${display}"`;
}
