import type { HostStats } from "@/types/Session";
import type { VideoFormat } from "@/types/Video";

/** The client watching this host */
export interface HostSession {
  clientName: string;
  address: string | null;
  /** `null` until the client starts the stream */
  format: VideoFormat | null;
  hasAudio: boolean;
}

export interface PairedClient {
  id: string;
  name: string;
}

export interface HostStatus {
  name: string;
  port: number;
  /** Address of this host on the local network, to type on the client */
  localAddress: string | null;
  /** The interface chosen in the settings is gone: no client can connect */
  isInterfaceMissing: boolean;
  /** Connected networks where Windows' firewall drops clients unless Miroar was allowed there */
  publicNetworks: string[];
  isListening: boolean;
  /** Technical detail, in English */
  listenError: string | null;
  session: HostSession | null;
  pairedClients: PairedClient[];
  isTestPattern: boolean;
  /** The host runs in the Windows service, before any sign-in; this window only drives it */
  isStartedWithWindows: boolean;
  /** That service does not answer: stopped, starting or updating */
  isServiceUnreachable: boolean;
}

/** `boot`: with Windows, before any sign-in */
export type StartMode = "off" | "signIn" | "boot";

export interface HostSettings {
  /** Empty: the computer's name */
  name: string;
  port: number;
  maxBitrateKbps: number;
  audio: boolean;
  announce: boolean;
  /** `null`: every network interface */
  interface: string | null;
  autoUpdate: boolean;
  testPattern: boolean;
  startMode: StartMode;
  /** Read only: what an empty name stands for */
  computerName: string;
}

export interface CheckOutcome {
  isOk: boolean;
  /** Technical detail, in English */
  detail: string;
}

export interface CheckReport {
  video: CheckOutcome;
  audio: CheckOutcome;
}

export interface TrayTexts {
  open: string;
  quit: string;
  status: string;
  tooltip: string;
}

export type { HostStats };
