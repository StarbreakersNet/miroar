import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { useHostsStore } from "@/stores/hosts";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import type { HostEntry } from "@/types/Host";
import type { ConnectedInfo, EndReason, PinRequest, StreamStats } from "@/types/Session";

// Une seule session à la fois : le serveur n'accepte qu'un spectateur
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
    await clientCore.listenPinRequests(request => {
      pinRequest.value = request;
    });
    await clientCore.listenSessionEvents(event => {
      if (event.type === "stats") {
        stats.value = event.stats;
      } else {
        void finish(event.end);
      }
    });
  }

  async function connect(host: HostEntry) {
    connectingAddress.value = host.address;
    try {
      connected.value = await clientCore.connect(host.address);
      stats.value = undefined;
    } catch (error) {
      const kind = isCommandError(error) ? error.kind : "unknown";
      if (kind !== "cancelled") {
        message.error(i18n.global.t(`errors.${kind}`, { address: host.address }));
      }
    } finally {
      connectingAddress.value = undefined;
      pinRequest.value = undefined;
      await hostsStore.load();
    }
  }

  async function submitPin(pin: string | null) {
    pinRequest.value = undefined;
    await clientCore.submitPin(pin);
  }

  async function disconnect() {
    await clientCore.disconnect();
  }

  async function finish(end: EndReason) {
    const name = connected.value?.serverName ?? "";
    connected.value = undefined;
    stats.value = undefined;
    await clientCore.disconnect();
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
