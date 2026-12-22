// Fake Rust core for `yarn dev:mock` (client mode) and `yarn dev:mock-host` (host mode): the
// front end runs alone in a browser, without Tauri.
// Client mode: pairing code of hosts not paired yet: 123456.
// Client mode: a capture box and a webcam are plugged in; the webcam has no sound input.
// Client mode: a watched host has version 0.2.0 ready; updating it restarts it for 4 s.
// Host mode: a client pairs 3 s after "Check", then watches until "Forget".
// Loaded by main.ts in this mode only, never in the build.
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { InvokeArgs } from "@tauri-apps/api/core";
import type { ActionEvent, ActionResult } from "@/types/Action";
import type { AppInfo, AppMode, CommandError } from "@/types/App";
import type { CaptureDevice, CaptureEntry, CaptureInfo, CaptureMode } from "@/types/Capture";
import type { DiscoveredHost, HostEntry } from "@/types/Host";
import type { CheckReport, HostSettings, HostStatus } from "@/types/Hosting";
import type { LogEntry, LogPage, LogQuery, LogSide } from "@/types/Log";
import type { NetworkInterface } from "@/types/Network";
import type { ConnectedInfo, PinRequest, Reconnecting, SessionEvent } from "@/types/Session";
import type { HostUpdate, UpdateInfo, UpdateState } from "@/types/Update";
import type { StreamSettings } from "@/types/Video";

const DEFAULT_PORT = 47300;

const APP_INFO: AppInfo = {
  version: "0.1.0",
  mode: "client",
  os: "macos",
  capabilities: {
    maxResolution: { width: 8192, height: 4320 },
    maxFps: 240,
    maxPixelRate: 3840 * 2160 * 165,
    maxChroma: "yuv444",
    maxBitDepth: "10",
    hdr: true,
  },
  defaultSettings: {
    format: {
      resolution: { width: 0, height: 0 },
      fps: 165,
      codec: "hevc",
      chroma: "yuv444",
      bitDepth: "10",
      hdr: false,
      bitrateKbps: 500000,
    },
    window: {
      mode: "borderless",
      placement: "remembered",
      showStats: true,
      showDetailedStats: false,
      hdrPeakNits: 1000,
      scaling: "integer",
      isAlwaysOnTop: false,
      volume: 100,
      isMuted: false,
      hasOutline: true,
      minLoaderMs: 2500,
    },
    audio: true,
    parityPercent: 10,
    networkInterface: null,
    actions: {
      takeTrigger: "click",
      take: "",
      release: "",
      started: "",
      stopped: "",
    },
  },
  logDir: "~/Library/Logs/Miroar",
  hasBackdrop: false,
  hasTitleBar: true,
};

let hosts: HostEntry[] = [
  {
    name: "Gaming host",
    address: `192.168.1.20:${DEFAULT_PORT}`,
    serverId: "5f1c0a9e",
    isPaired: true,
    displays: [
      {
        id: "display-ultrawide",
        name: "Odyssey G9",
        resolution: { width: 3840, height: 1080 },
        refreshHz: 165,
        isPrimary: true,
        isHdr: true,
        canStream: true,
      },
      {
        id: "display-side",
        name: "DELL U2723QE",
        resolution: { width: 3840, height: 2160 },
        refreshHz: 60,
        isPrimary: false,
        isHdr: false,
        canStream: true,
      },
      {
        id: "display-igpu",
        name: "",
        resolution: { width: 1920, height: 1080 },
        refreshHz: 60,
        isPrimary: false,
        isHdr: false,
        canStream: false,
      },
    ],
    display: "display-ultrawide",
    actionName: null,
  },
  {
    name: "Workshop",
    address: `10.8.0.4:${DEFAULT_PORT}`,
    serverId: "e91b7730",
    isPaired: true,
    displays: [
      {
        id: "display-workshop",
        name: "LG 27GP950",
        resolution: { width: 3840, height: 2160 },
        refreshHz: 144,
        isPrimary: true,
        isHdr: true,
        canStream: true,
      },
    ],
    display: null,
    actionName: null,
  },
];

const DISCOVERED: DiscoveredHost[] = [
  {
    serverId: "5f1c0a9e",
    name: "Gaming host",
    address: `192.168.1.20:${DEFAULT_PORT}`,
    version: "0.1.0",
    isCompatible: true,
  },
  {
    serverId: "a7d24b10",
    name: "Living room",
    address: `192.168.1.34:${DEFAULT_PORT}`,
    version: "0.1.0",
    isCompatible: true,
  },
  {
    serverId: "c03e98f2",
    name: "Office",
    address: `192.168.1.51:${DEFAULT_PORT}`,
    version: "0.0.9",
    isCompatible: false,
  },
];

function captureMode(
  width: number,
  height: number,
  fps: number,
  isCompressed = false
): CaptureMode {
  return { resolution: { width, height }, fps, isCompressed };
}

const CAPTURE_DEVICES: CaptureDevice[] = [
  {
    id: "box-usb",
    name: "HDMI capture box",
    model: "HDMI capture box",
    modes: [
      captureMode(3840, 2160, 60, true),
      captureMode(3840, 2160, 30),
      captureMode(2560, 1440, 60),
      captureMode(1920, 1080, 120),
      captureMode(1920, 1080, 60),
    ],
  },
  {
    id: "webcam",
    name: "Desk webcam",
    model: "Desk webcam",
    modes: [captureMode(1920, 1080, 30, true)],
  },
];

let captures: CaptureEntry[] = [];

function listCaptures() {
  return {
    isSupported: true,
    saved: captures,
    found: CAPTURE_DEVICES.filter(device => !captures.some(capture => capture.id === device.id)),
  };
}

function addCapture(id: string) {
  const device = CAPTURE_DEVICES.find(item => item.id === id);
  if (device) {
    const { name, modes } = device;
    const smooth = modes.find(mode => mode.resolution.height === 1440 && mode.fps === 60);
    captures = [...captures, { id, name, isPlugged: true, modes, mode: smooth ?? modes[0] }];
  }
  return listCaptures();
}

let settings: StreamSettings = structuredClone(APP_INFO.defaultSettings);

// A command with "exit 1" fails as Baskul does when its machines are not connected
async function testAction(event: ActionEvent): Promise<ActionResult> {
  const command = settings.actions[event].trim();
  if (!command) {
    const error: CommandError = { kind: "noCommand", message: "no command for this event" };
    throw error;
  }
  await new Promise(resolve => setTimeout(resolve, 300));
  return command.includes("exit 1")
    ? { status: "failed", code: 1, millis: 41, message: "machines not connected" }
    : { status: "succeeded", code: 0, millis: 38, message: "" };
}

let update: UpdateInfo = {
  state: "upToDate",
  current: APP_INFO.version,
  checkedAt: Date.now(),
  canInstall: true,
  releasesUrl: "https://github.com/StarbreakersNet/miroar/releases",
};

const MOCK_PIN = "123456";
const CONNECTION_MS = 2200;
let pendingPin: ((pin: string | null) => void) | undefined;
let pinRequest: PinRequest | null = null;
let connectingAddress: string | null = null;
let connected: ConnectedInfo | null = null;
let openingCapture: string | null = null;
let capture: CaptureInfo | null = null;
let statsTimer: ReturnType<typeof setInterval> | undefined;
let hostUpdate: HostUpdate | null = null;
let reconnecting: Reconnecting | null = null;

function withPort(address: string) {
  return address.includes(":") ? address : `${address}:${DEFAULT_PORT}`;
}

function addHost({ name, address, serverId }: Record<string, string | null>) {
  if (!name || !address || !/^[\d.]+(:\d+)?$/.test(address.trim())) {
    const error: CommandError = { kind: "invalidAddress", message: address ?? "" };
    throw error;
  }
  const entry = {
    name,
    address: withPort(address.trim()),
    serverId,
    isPaired: false,
    displays: [],
    display: null,
    actionName: null,
  };
  hosts = [...hosts.filter(host => host.address !== entry.address), entry];
  return hosts;
}

function askPin(host: HostEntry) {
  const request: PinRequest = { address: host.address, hostName: host.name };
  pinRequest = request;
  void emit("session-pin-requested", request);
  return new Promise<string | null>(resolve => {
    pendingPin = resolve;
  });
}

function sendSessionEvent(event: SessionEvent) {
  void emit("session-event", event);
}

function setHostUpdate(next: HostUpdate | null) {
  hostUpdate = next;
  if (next) {
    void emit("session-host-update", next);
  }
}

function setReconnecting(next: Reconnecting | null) {
  reconnecting = next;
  void emit("session-reconnecting", next);
}

// The host leaves, then comes back with the new version and is watched again
function updateHost() {
  const watched = connected;
  if (!watched || hostUpdate?.state.state !== "ready") {
    const error: CommandError = { kind: "hostUpdateUnavailable", message: "nothing ready" };
    throw error;
  }
  const version = hostUpdate.state.version;
  setHostUpdate({ ...hostUpdate, state: { state: "installing", version } });
  setTimeout(() => {
    clearInterval(statsTimer);
    statsTimer = undefined;
    connected = null;
    hostUpdate = null;
    sendSessionEvent({ type: "ended", end: { reason: "hostUpdating" } });
    setReconnecting({ address: watched.address, hostName: watched.serverName });
    setTimeout(() => {
      if (reconnecting) {
        setReconnecting(null);
        void connect(watched.address, version);
      }
    }, 4000);
  }, 800);
  return null;
}

function stopSession() {
  connected = null;
  capture = null;
  hostUpdate = null;
  if (statsTimer) {
    clearInterval(statsTimer);
    statsTimer = undefined;
    sendSessionEvent({ type: "ended", end: { reason: "stopped" } });
  }
}

async function connect(address: string, hostVersion = "0.1.0") {
  connectingAddress = address;
  void emit("session-connecting", address);
  stopSession();
  try {
    connected = await openSession(address);
    void emit("session-connected", connected);
    const state =
      hostVersion === "0.1.0"
        ? { state: "ready" as const, version: "0.2.0" }
        : { state: "upToDate" as const };
    setHostUpdate({ current: hostVersion, state });
  } catch (error) {
    void emit("session-failed", { address, error });
  } finally {
    connectingAddress = null;
    pinRequest = null;
  }
  return null;
}

async function watchCapture(id: string) {
  openingCapture = id;
  void emit("session-capture-opening", id);
  stopSession();
  await new Promise(resolve => setTimeout(resolve, CONNECTION_MS));
  const entry = captures.find(item => item.id === id);
  if (entry?.mode) {
    const sound = id === "webcam" ? "missing" : "playing";
    capture = { id, name: entry.name, mode: entry.mode, sound };
    statsTimer = setInterval(() => sendCaptureStats(entry.mode?.fps ?? 60), 1000);
    void emit("session-capture-opened", capture);
  }
  openingCapture = null;
  return null;
}

function sendCaptureStats(fps: number) {
  const networkLatencyMs = 9 + Math.random();
  const displayMs = 7 + Math.random() * 2;
  sendSessionEvent({
    type: "stats",
    stats: {
      fps: fps - Math.random() / 2,
      decodedFps: null,
      presentedFps: fps - Math.random() / 2,
      displayHz: 165,
      bitrateMbps: 0,
      framesLost: 0,
      framesRecovered: 0,
      networkLatencyMs,
      transferMs: null,
      decodeMs: null,
      displayMs,
      totalLatencyMs: networkLatencyMs + displayMs,
      rttMs: null,
      host: null,
      audio: {
        bufferMs: 21 + Math.random() * 3,
        targetMs: 22,
        driftPpm: 12 + Math.random() * 5,
        underruns: 0,
        overflows: 0,
        packetsLost: 0,
        outputMs: 9.2,
        arrivalGapMs: 12 + Math.random() * 6,
        renderGapMs: 10.7,
      },
    },
  });
}

async function openSession(address: string): Promise<ConnectedInfo> {
  const host = hosts.find(entry => entry.address === address);
  if (!host) {
    const error: CommandError = { kind: "unreachable", message: address };
    throw error;
  }
  if (!host.isPaired) {
    const pin = await askPin(host);
    if (pin !== MOCK_PIN) {
      const error: CommandError = { kind: pin === null ? "cancelled" : "wrongPin", message: "" };
      throw error;
    }
    host.isPaired = true;
  }
  await new Promise(resolve => setTimeout(resolve, CONNECTION_MS));
  statsTimer = setInterval(() => {
    const networkLatencyMs = 6.6 + Math.random() * 0.8;
    const decodeMs = 2.9 + Math.random() * 0.4;
    const displayMs = 7 + Math.random() * 2;
    sendSessionEvent({
      type: "stats",
      stats: {
        fps: 164 + Math.random(),
        decodedFps: 164 + Math.random(),
        presentedFps: 164 + Math.random(),
        displayHz: 165,
        bitrateMbps: 480 + Math.random() * 40,
        framesLost: 0,
        framesRecovered: Math.floor(Math.random() * 3),
        networkLatencyMs,
        transferMs: 0.4 + Math.random() * 0.1,
        decodeMs,
        displayMs,
        totalLatencyMs: networkLatencyMs + decodeMs + displayMs,
        rttMs: 0.3 + Math.random() * 0.1,
        host: {
          screenFps: 165,
          encodedFps: 165,
          encodeUs: 4400 + Math.random() * 400,
          encodeUsMax: 5600,
          sendUs: 900 + Math.random() * 200,
          qpAverage: 14,
          qpMax: 20,
          hasGpuPriority: true,
        },
        audio: settings.audio
          ? {
              bufferMs: 16 + Math.random() * 3,
              targetMs: 17.3,
              driftPpm: -40 + Math.random() * 5,
              underruns: 0,
              overflows: 0,
              packetsLost: 0,
              outputMs: 9.2,
              arrivalGapMs: 10 + Math.random() * 6,
              renderGapMs: 10.7,
            }
          : null,
      },
    });
  }, 1000);
  return {
    address,
    serverName: host.name,
    format: settings.format,
    hasAudio: settings.audio,
    display: host.display,
    encoder: { kind: "nvenc", gpu: "NVIDIA GeForce RTX 4080" },
    limits: [],
  };
}

const MOCK_LOG_MESSAGES: Omit<LogEntry, "time">[] = [
  { level: "info", target: "session", message: "UDP receive buffer: 7168 KB" },
  { level: "info", target: "audio", message: "Audio output opened, output latency 9.2 ms" },
  {
    level: "warn",
    target: "decoder",
    message: "VideoToolbox session invalidated by the system, recreating it",
  },
  { level: "debug", target: "macos", message: "Hardware HEVC decoder: true" },
  {
    level: "error",
    target: "session",
    message: "Connection to 192.168.1.20:47300 failed: cannot connect",
  },
];

function pad(value: number, length = 2) {
  return String(value).padStart(length, "0");
}

// Fake log files: one line per second, numbered so that pages line up
function mockLogLine(index: number): LogEntry {
  const time = new Date(Date.now() - (MOCK_LOG_LINES - index) * 1000);
  const stamp = `${time.getFullYear()}-${pad(time.getMonth() + 1)}-${pad(time.getDate())} ${pad(time.getHours())}:${pad(time.getMinutes())}:${pad(time.getSeconds())}.${pad(time.getMilliseconds(), 3)}`;
  return { time: stamp, ...MOCK_LOG_MESSAGES[index % MOCK_LOG_MESSAGES.length] };
}

const MOCK_LOG_LINES = 1200;
const MOCK_LOG_PAGE = 300;

function readLogs({ side, query }: { side: LogSide; query: LogQuery }): LogPage {
  if (side === "host" && APP_INFO.mode === "client" && !statsTimer) {
    const error: CommandError = { kind: "notConnected", message: "" };
    throw error;
  }
  const end = MOCK_LOG_LINES;
  if (query.type === "after") {
    return { entries: [], older: null, newer: query.cursor };
  }
  const before = query.cursor?.offset ?? end;
  const start = Math.max(0, before - MOCK_LOG_PAGE);
  const entries = Array.from({ length: before - start }, (_, index) => mockLogLine(start + index));
  const file = `${side}-mock.log`;
  return {
    entries,
    older: start > 0 ? { file, offset: start } : null,
    newer: query.cursor ? null : { file, offset: end },
  };
}

function setUpdate(state: UpdateState) {
  update = { ...update, ...state, checkedAt: Date.now() } as UpdateInfo;
  void emit("update-state", update);
}

// Simulated check: version 0.2.0 downloads in two seconds, then is ready
function checkUpdate() {
  const notes =
    "### Added\n\n- Virtual display matching the client\n\n### Fixed\n\n- Smoother sound after a network loss";
  const release = { version: "0.2.0", notes, url: `${update.releasesUrl}/tag/0.2.0` };
  setUpdate({ state: "checking" });
  const total = 48_000_000;
  let done = 0;
  const timer = setInterval(() => {
    done += total / 8;
    if (done < total) {
      setUpdate({
        state: "downloading",
        version: release.version,
        notes: release.notes,
        done,
        total,
      });
    } else {
      clearInterval(timer);
      setUpdate({ state: "ready", ...release });
    }
  }, 250);
  return update;
}

const NETWORK_INTERFACES: NetworkInterface[] = [
  { name: "en0", addresses: ["192.168.1.30", "fd00::30"] },
  { name: "en5", addresses: ["10.10.0.2"] },
  { name: "utun3", addresses: ["100.101.102.103"] },
];

// Host mode
const HOST_DEFAULT_SETTINGS: HostSettings = {
  name: "",
  port: DEFAULT_PORT,
  maxBitrateKbps: 1000000,
  audio: true,
  announce: true,
  interface: null,
  autoUpdate: true,
  testPattern: false,
  startMode: "signIn",
  computerName: "LIVING-ROOM",
};

let hostSettings: HostSettings = {
  name: "",
  port: DEFAULT_PORT,
  maxBitrateKbps: 1000000,
  audio: true,
  announce: true,
  interface: null,
  autoUpdate: true,
  testPattern: false,
  startMode: "signIn",
  computerName: "LIVING-ROOM",
};

let hostStatus: HostStatus = {
  name: "LIVING-ROOM",
  port: DEFAULT_PORT,
  localAddress: "192.168.1.20",
  isInterfaceMissing: false,
  publicNetworks: [],
  isListening: true,
  listenError: null,
  session: null,
  pairedClients: [{ id: "a1", name: "Mac mini" }],
  isTestPattern: false,
  isStartedWithWindows: false,
  isServiceUnreachable: false,
};

let hostStatsTimer: ReturnType<typeof setInterval> | undefined;

function setHostStatus(next: Partial<HostStatus>) {
  hostStatus = { ...hostStatus, ...next };
  void emit("host-status-changed");
}

function startHostSession() {
  setHostStatus({
    session: {
      clientName: "Mac mini",
      address: "192.168.1.30:51234",
      format: APP_INFO.defaultSettings.format,
      hasAudio: true,
    },
  });
  hostStatsTimer = setInterval(() => {
    void emit("host-stats", {
      screenFps: 165,
      encodedFps: 164,
      encodeUs: 3100 + Math.random() * 400,
      encodeUsMax: 4200,
      sendUs: 900 + Math.random() * 200,
      qpAverage: 14,
      qpMax: 20,
      hasGpuPriority: true,
    });
  }, 1000);
}

function forgetClient(id: string) {
  clearInterval(hostStatsTimer);
  setHostStatus({
    session: null,
    pairedClients: hostStatus.pairedClients.filter(client => client.id !== id),
  });
}

// Simulated pairing of a new client after a check, to see the code dialog
function checkHost(): CheckReport {
  setTimeout(() => void emit("host-pin", "482913"), 3000);
  setTimeout(() => void emit("host-pairing-ended"), 15000);
  return {
    video: {
      isOk: true,
      detail:
        "3840x1080 at 165 fps, Yuv444 Ten, HDR no: 120 frames in 0.8 s (157 fps), 4 keyframes, 4 recovery frames, 410 KB per frame on average, Annex B yes, average QP 12",
    },
    audio: { isOk: true, detail: "200 packets, 96000 samples" },
  };
}

function saveHostSettings(settings: HostSettings) {
  hostSettings = settings;
  setHostStatus({
    name: settings.name || settings.computerName,
    port: settings.port,
    isTestPattern: settings.testPattern,
    isStartedWithWindows: settings.startMode === "boot",
  });
  return hostSettings;
}

function handleHost(command: string, args: InvokeArgs | undefined) {
  switch (command) {
    case "host_status":
      return hostStatus;
    case "host_network_interfaces":
      return NETWORK_INTERFACES;
    case "host_settings":
      return hostSettings;
    case "host_default_settings":
      return HOST_DEFAULT_SETTINGS;
    case "host_pin":
      return null;
    case "save_host_settings":
      return saveHostSettings((args as { settings: HostSettings }).settings);
    case "host_retry_listening":
      return null;
    case "host_forget_client":
      forgetClient((args as { id: string }).id);
      return null;
    case "host_check":
      return checkHost();
    case "set_tray_texts":
      return null;
    default:
      return handle(command, args);
  }
}

function handle(command: string, args: InvokeArgs | undefined) {
  const params = args as Record<string, string>;
  switch (command) {
    case "app_info":
      return APP_INFO;
    case "list_hosts":
      return hosts;
    case "add_host":
      return addHost(params);
    case "discovered_hosts":
      return DISCOVERED;
    case "search_hosts":
      setTimeout(() => void emit("hosts-discovered", DISCOVERED), 800);
      return null;
    case "remove_host":
      hosts = hosts.filter(host => host.address !== params.address);
      return hosts;
    case "choose_host_display":
      hosts = hosts.map(host =>
        host.address === params.address ? { ...host, display: params.display } : host
      );
      return hosts;
    case "set_host_action_name":
      hosts = hosts.map(host =>
        host.address === params.address ? { ...host, actionName: params.name || null } : host
      );
      return hosts;
    case "test_action":
      return testAction(params.event as ActionEvent);
    case "find_baskul":
      return "/Applications/My tools/Baskul.app/Contents/MacOS/baskul";
    case "list_captures":
      return listCaptures();
    case "add_capture":
      return addCapture(params.device);
    case "remove_capture":
      captures = captures.filter(entry => entry.id !== params.id);
      return listCaptures();
    case "choose_capture_mode": {
      const { mode } = args as unknown as { mode: CaptureMode };
      captures = captures.map(entry => (entry.id === params.id ? { ...entry, mode } : entry));
      return listCaptures();
    }
    case "watch_capture":
      return watchCapture(params.id);
    case "stream_settings":
      return settings;
    case "save_stream_settings":
      settings = (args as { settings: StreamSettings }).settings;
      return null;
    case "network_interfaces":
      return NETWORK_INTERFACES;
    case "connect":
      return connect(params.address);
    case "set_stream_texts":
      return null;
    case "session_state":
      return {
        connecting: connectingAddress,
        connected,
        openingCapture,
        capture,
        pinRequest,
        hostUpdate,
        reconnecting,
      };
    case "submit_pin":
      pendingPin?.((args as { pin: string | null }).pin);
      pendingPin = undefined;
      return null;
    case "disconnect":
      setReconnecting(null);
      stopSession();
      return null;
    case "update_host":
      return updateHost();
    case "read_logs":
      return readLogs(args as { side: LogSide; query: LogQuery });
    case "update_info":
      return update;
    case "update_check":
      return checkUpdate();
    case "update_install":
      return null;
    default:
      throw new Error(`unknown command: ${command}`);
  }
}

export function installTauriMock(mode: AppMode) {
  APP_INFO.mode = mode;
  mockWindows("main");
  if (mode === "host") {
    APP_INFO.os = "windows";
    APP_INFO.logDir = "C:\\Users\\Player\\AppData\\Local\\Miroar\\logs";
    mockIPC((command, args) => handleHost(command, args), { shouldMockEvents: true });
    startHostSession();
  } else {
    mockIPC((command, args) => handle(command, args), { shouldMockEvents: true });
  }
}
