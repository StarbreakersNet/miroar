export interface NetworkInterface {
  /** What the system calls it (en0, Ethernet 2…); the settings keep this name */
  name: string;
  /** IPv4 first */
  addresses: string[];
}
