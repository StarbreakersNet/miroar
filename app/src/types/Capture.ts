import type { Resolution } from "@/types/Video";

export interface CaptureMode {
  resolution: Resolution;
  fps: number;
  /** The box only sends this mode compressed: the system decodes it */
  isCompressed: boolean;
}

/** A box plugged in and not added yet; the system lists webcams the same way */
export interface CaptureDevice {
  id: string;
  name: string;
  model: string;
  /** The largest and fastest first, never empty */
  modes: CaptureMode[];
}

export interface CaptureEntry {
  id: string;
  name: string;
  isPlugged: boolean;
  /** Empty while the box is unplugged */
  modes: CaptureMode[];
  /** The chosen mode, otherwise the default one */
  mode: CaptureMode | null;
}

export interface Captures {
  /** This system can read capture boxes */
  isSupported: boolean;
  saved: CaptureEntry[];
  found: CaptureDevice[];
}

export type CaptureSound = "playing" | "off" | "denied" | "missing" | "failed";

/** The box being watched */
export interface CaptureInfo {
  id: string;
  name: string;
  mode: CaptureMode;
  sound: CaptureSound;
}
