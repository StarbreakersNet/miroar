import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import type { DiscoveredHost, HostEntry } from "@/types/Host";

export const useHostsStore = defineStore("hosts", () => {
  const message = useAppMessage();
  const hosts = ref<HostEntry[]>([]);
  // Hosts heard on the local network, saved or not
  const discovered = ref<DiscoveredHost[]>([]);

  const newHosts = computed(() =>
    discovered.value.filter(found => !hosts.value.some(host => isSameHost(host, found)))
  );

  function isSameHost(host: HostEntry, found: DiscoveredHost) {
    return host.serverId === found.serverId || host.address === found.address;
  }

  function isOnLocalNetwork(host: HostEntry) {
    return discovered.value.some(found => isSameHost(host, found));
  }

  async function load() {
    [hosts.value, discovered.value] = await Promise.all([
      clientCore.listHosts(),
      clientCore.discoveredHosts(),
    ]);
  }

  async function listen() {
    await Promise.all([
      clientCore.listenDiscoveredHosts(found => {
        discovered.value = found;
      }),
      clientCore.listenHosts(saved => {
        hosts.value = saved;
      }),
    ]);
  }

  async function add(name: string, address: string, serverId: string | null = null) {
    try {
      hosts.value = await clientCore.addHost(name, address, serverId);
      return true;
    } catch (error) {
      const key = isCommandError(error) ? `errors.${error.kind}` : "errors.unknown";
      message.error(i18n.global.t(key, { address }));
      return false;
    }
  }

  async function searchAgain() {
    await clientCore.searchHosts();
  }

  async function remove(address: string) {
    hosts.value = await clientCore.removeHost(address);
  }

  async function chooseDisplay(address: string, display: string | null) {
    hosts.value = await clientCore.chooseHostDisplay(address, display);
  }

  async function setActionName(address: string, name: string) {
    hosts.value = await clientCore.setHostActionName(address, name.trim() || null);
  }

  return {
    hosts,
    discovered,
    newHosts,
    isOnLocalNetwork,
    load,
    listen,
    searchAgain,
    add,
    remove,
    chooseDisplay,
    setActionName,
  };
});
