export interface Resolution {
  width: number;
  height: number;
}

export type ChromaSampling = "yuv420" | "yuv444";

export type BitDepth = "8" | "10";

export interface VideoFormat {
  resolution: Resolution;
  fps: number;
  codec: "hevc";
  chroma: ChromaSampling;
  bitDepth: BitDepth;
  hdr: boolean;
  bitrateKbps: number;
}

export interface DecoderCapabilities {
  maxResolution: Resolution;
  maxFps: number;
  maxPixelRate: number;
  maxChroma: ChromaSampling;
  maxBitDepth: BitDepth;
  hdr: boolean;
}

export type WindowMode = "windowed" | "borderless" | "fullscreen";
