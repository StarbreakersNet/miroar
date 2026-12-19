import { defineStore } from "pinia";
import { computed, ref, toRaw, watch } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import type { CommandErrorKind } from "@/types/App";
import type { CheckReport, HostSettings, HostStats, HostStatus } from "@/types/Hosting";
import type { NetworkInterface } from "@/types/Network";

// Host mode: this computer shares its screen; the Rust core runs the server
export const useHostingStore = defineStore("hosting", () => {
  const message = useAppMessage();

  const status = ref<HostStatus>();
  const stats = ref<HostStats>();
  /** Pairing code to show, while a client waits for it */
  const pin = ref<string>();
  const settings = ref<HostSettings>();
  const savedSettings = ref<HostSettings>();
  const checkReport = ref<CheckReport>();
  const networkInterfaces = ref<NetworkInterface[]>([]);

  const isWatched = computed(() => status.value?.session != null);
  const hasChanges = computed(
    () => JSON.stringify(settings.value) !== JSON.stringify(savedSettings.value)
  );

  // These say more than the action's own message
  const OWN_MESSAGES: CommandErrorKind[] = [
    "hostBusy",
    "startAtLoginFailed",
    "bootFailed",
    "elevationCancelled",
    "serviceUnreachable",
  ];

  function showError(error: unknown, key: string) {
    const kind = isCommandError(error) ? error.kind : "unknown";
    const detail = isCommandError(error) ? error.message : String(error);
    message.error(i18n.global.t(OWN_MESSAGES.includes(kind) ? `errors.${kind}` : key, { detail }));
  }

  async function loadStatus() {
    status.value = await clientCore.hostStatus();
    if (!status.value.session?.format) {
      stats.value = undefined;
    }
  }

  async function listen() {
    await Promise.all([
      clientCore.listenHostStatus(() => void loadStatus()),
      clientCore.listenHostStats(next => {
        stats.value = next;
      }),
      clientCore.listenHostPin(next => {
        pin.value = next;
      }),
      clientCore.listenPairingEnded(() => {
        pin.value = undefined;
      }),
    ]);
    // The code may have been shown before this page was listening
    pin.value = (await clientCore.hostPin()) ?? pin.value;
    await loadStatus();
  }

  function setSaved(saved: HostSettings) {
    savedSettings.value = saved;
    settings.value = structuredClone(saved);
  }

  async function loadSettings() {
    try {
      setSaved(await clientCore.hostSettings());
    } catch (error) {
      showError(error, "errors.serviceUnreachable");
    }
  }

  // structuredClone refuses Vue's proxies
  function discardChanges() {
    if (savedSettings.value) {
      settings.value = structuredClone(toRaw(savedSettings.value));
    }
  }

  async function saveSettings() {
    let isSaved = false;
    if (settings.value) {
      try {
        setSaved(await clientCore.saveHostSettings(toRaw(settings.value)));
        message.success(i18n.global.t("hostSettings.saved"));
        isSaved = true;
      } catch (error) {
        showError(error, "errors.saveFailed");
      }
    }
    return isSaved;
  }

  async function loadDefaultSettings() {
    settings.value = await clientCore.hostDefaultSettings();
  }

  async function loadNetworkInterfaces() {
    networkInterfaces.value = await clientCore.hostNetworkInterfaces();
  }

  async function retryListening() {
    await clientCore.retryListening();
  }

  async function forgetClient(id: string) {
    await clientCore.forgetClient(id);
  }

  async function runCheck() {
    let isDone = false;
    try {
      checkReport.value = await clientCore.checkHost();
      isDone = true;
    } catch (error) {
      showError(error, "errors.checkFailed");
    }
    return isDone;
  }

  function dismissPin() {
    pin.value = undefined;
  }

  // The tray menu is native: it gets its text from here, in the window's language
  function trayStatus() {
    const t = i18n.global.t;
    const session = status.value?.session;
    if (pin.value) {
      return t("tray.pairing", { pin: pin.value });
    }
    if (session) {
      return t("tray.watching", { name: session.clientName });
    }
    return status.value?.isListening ? t("tray.ready") : t("tray.notListening");
  }

  watch(
    [trayStatus, () => i18n.global.locale.value],
    () => {
      const t = i18n.global.t;
      const line = trayStatus();
      void clientCore.setTrayTexts({
        open: t("tray.open"),
        quit: t("tray.quit"),
        status: line,
        tooltip: `Miroar · ${line}`,
      });
    },
    { immediate: true }
  );

  return {
    status,
    stats,
    pin,
    settings,
    hasChanges,
    checkReport,
    networkInterfaces,
    isWatched,
    listen,
    loadStatus,
    loadSettings,
    loadDefaultSettings,
    loadNetworkInterfaces,
    discardChanges,
    saveSettings,
    retryListening,
    forgetClient,
    runCheck,
    dismissPin,
  };
});
