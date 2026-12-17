// Faux cœur Rust pour `yarn dev:mock` : le front tourne seul dans un navigateur, sans Tauri.
// Chargé par main.ts dans ce mode seulement, jamais dans le build.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import type { AppInfo, CommandError } from "@/types/App";
import type { HostEntry } from "@/types/Host";

const DEFAULT_PORT = 47300;

const APP_INFO: AppInfo = {
  version: "0.1.0",
  os: "macos",
  capabilities: {
    maxResolution: { width: 8192, height: 4320 },
    maxFps: 240,
    maxPixelRate: 3840 * 2160 * 165,
    maxChroma: "yuv444",
    maxBitDepth: "10",
    hdr: true,
  },
  defaultFormat: {
    resolution: { width: 3840, height: 1080 },
    fps: 165,
    codec: "hevc",
    chroma: "yuv444",
    bitDepth: "10",
    hdr: false,
    bitrateKbps: 500000,
  },
};

let hosts: HostEntry[] = [
  { name: "PC de jeu", address: `192.168.1.20:${DEFAULT_PORT}`, isPaired: true },
];

function withPort(address: string) {
  return address.includes(":") ? address : `${address}:${DEFAULT_PORT}`;
}

function addHost({ name, address }: { name: string; address: string }) {
  if (!/^[\d.]+(:\d+)?$/.test(address.trim())) {
    const error: CommandError = { kind: "invalidAddress", message: address };
    throw error;
  }
  const entry = { name, address: withPort(address.trim()), isPaired: false };
  hosts = [...hosts.filter(host => host.address !== entry.address), entry];
  return hosts;
}

function handle(command: string, args: InvokeArgs | undefined) {
  const params = args as Record<string, string>;
  switch (command) {
    case "app_info":
      return APP_INFO;
    case "list_hosts":
      return hosts;
    case "add_host":
      return addHost({ name: params.name, address: params.address });
    case "remove_host":
      hosts = hosts.filter(host => host.address !== params.address);
      return hosts;
    default:
      throw new Error(`commande inconnue : ${command}`);
  }
}

export function installTauriMock() {
  mockWindows("main");
  mockIPC((command, args) => handle(command, args));
}
