export interface HostEntry {
  name: string;
  address: string;
  serverId: string | null;
  isPaired: boolean;
}

export interface DiscoveredHost {
  serverId: string;
  name: string;
  address: string;
  version: string;
  isCompatible: boolean;
}
