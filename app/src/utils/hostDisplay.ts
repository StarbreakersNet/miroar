import type { HostDisplay } from "@/types/Host";

export function displayDetails(display: HostDisplay) {
  const { width, height } = display.resolution;
  const refresh = display.refreshHz ? ` · ${display.refreshHz} Hz` : "";
  return `${width} × ${height}${refresh}`;
}
