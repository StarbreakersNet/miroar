import type { StreamStats } from "@/types/Session";

export type LatencyStepKey = "encode" | "network" | "received" | "decode" | "display" | "delivery";

export interface LatencyStep {
  key: LatencyStepKey;
  ms: number;
}

// "Received after" starts at the host's screen: it already holds the encoding
function untilReceived(receivedMs: number, encodeUs: number | undefined): LatencyStep[] {
  if (encodeUs === undefined) {
    return [{ key: "received", ms: receivedMs }];
  }
  const encode = Math.min(encodeUs / 1000, receivedMs);
  return [
    { key: "encode", ms: encode },
    { key: "network", ms: receivedMs - encode },
  ];
}

/** Where the total latency goes, from the host's screen to the client's; empty while unknown */
export function latencySteps(stats: StreamStats): LatencyStep[] {
  const { networkLatencyMs, decodeMs, displayMs } = stats;
  return networkLatencyMs === null || decodeMs === null || displayMs === null
    ? []
    : [
        ...untilReceived(networkLatencyMs, stats.host?.encodeUs),
        { key: "decode", ms: decodeMs },
        { key: "display", ms: displayMs },
      ];
}

/** The same from a capture box; what the box itself takes cannot be measured */
export function captureLatencySteps({ networkLatencyMs, displayMs }: StreamStats): LatencyStep[] {
  return networkLatencyMs === null || displayMs === null
    ? []
    : [
        { key: "delivery", ms: networkLatencyMs },
        { key: "display", ms: displayMs },
      ];
}
