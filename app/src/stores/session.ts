import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { useHostsStore } from "@/stores/hosts";
import { clientCore } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import type { HostEntry } from "@/types/Host";
import type {
  ConnectedInfo,
  EndReason,
  PinRequest,
  SessionFailure,
  SessionState,
  StreamStats,
} from "@/types/Session";

// One session at a time: the server accepts a single viewer. The app's core holds it, whether the
// window or a command (`miroar watch`) started it: this store follows its events.
export const useSessionStore = defineStore("session", () => {
  const message = useAppMessage();
  const hostsStore = useHostsStore();

  const connectingAddress = ref<string>();
  const connected = ref<ConnectedInfo>();
  const stats = ref<StreamStats>();
  const pinRequest = ref<PinRequest>();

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
        } else {
          finish(event.end);
        }
      }),
      clientCore.listenSessionConnecting(address => {
        connectingAddress.value = address;
      }),
      clientCore.listenSessionConnected(info => void started(info)),
      clientCore.listenSessionFailed(failure => void failed(failure)),
    ]);
    restore(await clientCore.sessionState());
  }

  function restore(state: SessionState) {
    connectingAddress.value = state.connecting ?? undefined;
    connected.value = state.connected ?? undefined;
    pinRequest.value = state.pinRequest ?? undefined;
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
    await hostsStore.load();
  }

  async function failed({ address, error }: SessionFailure) {
    connectingAddress.value = undefined;
    pinRequest.value = undefined;
    if (error.kind !== "cancelled") {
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

  function finish(end: EndReason) {
    const name = connected.value?.serverName ?? "";
    connected.value = undefined;
    stats.value = undefined;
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
    pinRequest,
    isBusy,
    listen,
    connect,
    submitPin,
    disconnect,
  };
});
