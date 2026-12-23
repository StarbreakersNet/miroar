import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { useHostsStore } from "@/stores/hosts";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import type { HostEntry } from "@/types/Host";
import type { HostUpdate, UpdateChannel } from "@/types/Update";
import type {
  ConnectedInfo,
  EndReason,
  PinRequest,
  Reconnecting,
  SessionFailure,
  SessionState,
  StreamStats,
  StreamTexts,
} from "@/types/Session";

const LATENCY_HISTORY = 60;

// One session at a time: the server accepts a single viewer. The app's core holds it, whether the
// window or a command (`miroar watch`) started it: this store follows its events.
export const useSessionStore = defineStore("session", () => {
  const message = useAppMessage();
  const hostsStore = useHostsStore();

  const connectingAddress = ref<string>();
  const connected = ref<ConnectedInfo>();
  const stats = ref<StreamStats>();
  /** Total latency, one value per second, over the last minute */
  const latencyHistory = ref<number[]>([]);
  const pinRequest = ref<PinRequest>();
  // Only from a host that can update from the client
  const hostUpdate = ref<HostUpdate>();
  const reconnecting = ref<Reconnecting>();
  /** When the stream window last asked for the settings */
  const settingsAskedAt = ref<number>();

  const isBusy = computed(
    () => connectingAddress.value !== undefined || connected.value !== undefined
  );

  async function listen() {
    await Promise.all([
      clientCore.listenPinRequests(request => {
        pinRequest.value = request;
      }),
      clientCore.listenSessionEvents(event => {
        if (event.type === "stats") {
          stats.value = event.stats;
          remember(event.stats.totalLatencyMs);
        } else {
          finish(event.end);
        }
      }),
      clientCore.listenSessionConnecting(address => {
        connectingAddress.value = address;
      }),
      clientCore.listenSessionConnected(info => void started(info)),
      clientCore.listenSessionFailed(failure => void failed(failure)),
      clientCore.listenHostUpdate(update => {
        hostUpdate.value = update;
      }),
      clientCore.listenReconnecting(next => {
        reconnecting.value = next ?? undefined;
      }),
      clientCore.listenSettingsAsked(() => {
        settingsAskedAt.value = Date.now();
      }),
    ]);
    restore(await clientCore.sessionState());
    watch(
      () => i18n.global.locale.value,
      () => void clientCore.setStreamTexts(streamTexts()),
      {
        immediate: true,
      }
    );
  }

  function remember(latency: number | null) {
    if (latency !== null) {
      latencyHistory.value = [...latencyHistory.value, latency].slice(-LATENCY_HISTORY);
    }
  }

  // The stream window is native: it shows these texts; `{name}` and `{address}` stay for the host's name
  function streamTexts(): StreamTexts {
    const t = i18n.global.t;
    const messages = i18n.global.getLocaleMessage(i18n.global.locale.value) as {
      errors: Record<string, string>;
    };
    const errors = Object.fromEntries(
      Object.keys(messages.errors).map(kind => [
        kind,
        t(`errors.${kind}`, { address: "{address}" }),
      ])
    );
    return {
      title: t("streamWindow.title", { name: "{name}" }),
      ready: t("streamWindow.ready"),
      failed: t("streamWindow.failed", { name: "{name}" }),
      steps: [
        t("streamWindow.steps.host"),
        t("streamWindow.steps.pairing"),
        t("streamWindow.steps.video"),
        t("streamWindow.steps.audio"),
      ],
      cancel: t("streamWindow.cancel"),
      close: t("streamWindow.close"),
      retry: t("streamWindow.retry"),
      errors,
      menu: {
        moveHint: t("streamWindow.menu.moveHint"),
        fullscreen: t("settings.windowMode.fullscreen"),
        stats: t("streamWindow.menu.stats"),
        mute: t("streamWindow.menu.mute"),
        unmute: t("streamWindow.menu.unmute"),
        volume: t("streamWindow.menu.volume"),
        reconnect: t("streamWindow.menu.reconnect"),
        stop: t("streamWindow.menu.stop"),
        more: t("streamWindow.menu.more"),
        display: t("settings.windowModeLabel"),
        windowed: t("settings.windowMode.windowed"),
        borderless: t("settings.windowMode.borderless"),
        alwaysOnTop: t("streamWindow.menu.alwaysOnTop"),
        resetPosition: t("streamWindow.menu.resetPosition"),
        detailedStats: t("streamWindow.menu.detailedStats"),
        settings: t("streamWindow.menu.settings"),
        presentTiming: t("streamWindow.menu.presentTiming"),
        presentSynced: t("streamWindow.menu.presentSynced"),
        presentImmediate: t("streamWindow.menu.presentImmediate"),
        presentWithWindow: t("streamWindow.menu.presentWithWindow"),
        crop: t("streamWindow.menu.crop"),
        uncrop: t("streamWindow.menu.uncrop"),
        autoCrop: t("settings.hasAutoCrop"),
        hideDesktop: t("settings.hidesDesktop"),
        showDesktop: t("streamWindow.menu.showDesktop"),
        hideDesktopNeedsUpdate: t("streamWindow.menu.hideDesktopNeedsUpdate"),
        noHostWindow: t("streamWindow.menu.noHostWindow"),
        takeControl: t("streamWindow.menu.takeControl"),
        takeControlLong: t("settings.actions.title"),
        actionFailed: t("streamWindow.menu.actionFailed", { code: "{code}" }),
        actionTimedOut: t("streamWindow.menu.actionTimedOut"),
        actionNotStarted: t("streamWindow.menu.actionNotStarted"),
        quality: [
          t("streamWindow.menu.quality.good"),
          t("streamWindow.menu.quality.fair"),
          t("streamWindow.menu.quality.poor"),
        ],
      },
      stats: {
        decimalSeparator: t("streamWindow.stats.decimalSeparator"),
        fps: t("streamWindow.stats.fps"),
        host: t("streamWindow.stats.host"),
        link: t("streamWindow.stats.link"),
        client: t("streamWindow.stats.client"),
        sound: t("streamWindow.stats.sound"),
        frames: t("streamWindow.stats.frames"),
        bitrate: t("streamWindow.stats.bitrate"),
        latency: t("streamWindow.stats.latency"),
        transfer: t("streamWindow.stats.transfer"),
        roundTrip: t("streamWindow.stats.roundTrip"),
        losses: t("streamWindow.stats.losses"),
        repaired: t("streamWindow.stats.repaired"),
        screen: t("streamWindow.stats.screen"),
        encoded: t("streamWindow.stats.encoded"),
        encoding: t("streamWindow.stats.encoding"),
        sending: t("streamWindow.stats.sending"),
        gpu: t("streamWindow.stats.gpu"),
        gpuNormal: t("streamWindow.stats.gpuNormal"),
        received: t("streamWindow.stats.received"),
        decoded: t("streamWindow.stats.decoded"),
        shown: t("streamWindow.stats.shown"),
        decoding: t("streamWindow.stats.decoding"),
        displaying: t("streamWindow.stats.displaying"),
        uncertain: t("streamWindow.stats.uncertain"),
        evenness: t("streamWindow.stats.evenness"),
        buffer: t("streamWindow.stats.buffer"),
        drift: t("streamWindow.stats.drift"),
        underruns: t("streamWindow.stats.underruns"),
        overflows: t("streamWindow.stats.overflows"),
        longestGap: t("streamWindow.stats.longestGap"),
        max: t("streamWindow.stats.max"),
        output: t("streamWindow.stats.output"),
        render: t("streamWindow.stats.render"),
        peak: t("streamWindow.stats.peak", { nits: "{nits}", capture: "{capture}" }),
        hostHdr: t("streamWindow.stats.hostHdr", { nits: "{nits}", capture: "{capture}" }),
        hostSdr: t("streamWindow.stats.hostSdr"),
        cropped: t("streamWindow.stats.cropped", { size: "{size}" }),
      },
    };
  }

  function restore(state: SessionState) {
    connectingAddress.value = state.connecting ?? undefined;
    connected.value = state.connected ?? undefined;
    pinRequest.value = state.pinRequest ?? undefined;
    hostUpdate.value = state.hostUpdate ?? undefined;
    reconnecting.value = state.reconnecting ?? undefined;
  }

  async function connect(host: HostEntry) {
    connectingAddress.value = host.address;
    await clientCore.connect(host.address);
  }

  async function started(info: ConnectedInfo) {
    connectingAddress.value = undefined;
    pinRequest.value = undefined;
    connected.value = info;
    stats.value = undefined;
    latencyHistory.value = [];
    await hostsStore.load();
  }

  async function failed({ address, error, isShownInWindow }: SessionFailure) {
    connectingAddress.value = undefined;
    pinRequest.value = undefined;
    if (error.kind !== "cancelled" && !isShownInWindow) {
      message.error(i18n.global.t(`errors.${error.kind}`, { address }));
    }
    await hostsStore.load();
  }

  async function submitPin(pin: string | null) {
    pinRequest.value = undefined;
    await clientCore.submitPin(pin);
  }

  async function disconnect() {
    await clientCore.disconnect();
  }

  // withClient: the client installs its ready version too, once the host has left;
  // channel: the host moves to it first, for a version that its own does not give
  async function updateHost(withClient: boolean, channel?: UpdateChannel) {
    try {
      await clientCore.updateHost(withClient, channel);
    } catch (error) {
      const detail = isCommandError(error) ? error.message : String(error);
      message.error(i18n.global.t("errors.hostUpdateFailed", { detail }));
    }
  }

  function finish(end: EndReason) {
    const name = connected.value?.serverName ?? "";
    connected.value = undefined;
    stats.value = undefined;
    hostUpdate.value = undefined;
    if (end.reason === "serverError") {
      message.error(i18n.global.t(`errors.${end.kind}`, { address: name }));
    } else if (end.reason === "networkError" || end.reason === "serverClosed") {
      message.warning(i18n.global.t(`session.ended.${end.reason}`, { name }));
    }
  }

  return {
    connectingAddress,
    connected,
    stats,
    latencyHistory,
    pinRequest,
    hostUpdate,
    reconnecting,
    settingsAskedAt,
    isBusy,
    listen,
    connect,
    submitPin,
    disconnect,
    updateHost,
  };
});
