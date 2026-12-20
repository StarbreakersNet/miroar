import type { Resolution } from "@/types/Video";

export interface HostDisplay {
  id: string;
  // Empty when the host's system does not give it
  name: string;
  resolution: Resolution;
  refreshHz: number | null;
  isPrimary: boolean;
  isHdr: boolean;
  canStream: boolean;
}

export interface HostEntry {
  name: string;
  address: string;
  serverId: string | null;
  isPaired: boolean;
  // Known after a first connection
  displays: HostDisplay[];
  // The chosen display, otherwise the last one watched
  display: string | null;
  // Given to the stream's commands instead of the name; `null`: the name
  actionName: string | null;
}

export interface DiscoveredHost {
  serverId: string;
  name: string;
  address: string;
  version: string;
  isCompatible: boolean;
}
