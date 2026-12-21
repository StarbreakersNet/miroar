import type { HostDisplay } from "@/types/Host";

const DEFAULT_PORT = ":47300";

export function displayDetails(display: HostDisplay) {
  const { width, height } = display.resolution;
  const refresh = display.refreshHz ? ` · ${display.refreshHz} Hz` : "";
  return `${width} × ${height}${refresh}`;
}

/** An address as the user types it: the default port goes without saying */
export function shortAddress(address: string) {
  return address.endsWith(DEFAULT_PORT) ? address.slice(0, -DEFAULT_PORT.length) : address;
}
