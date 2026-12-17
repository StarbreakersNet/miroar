import { defineStore } from "pinia";
import { ref } from "vue";
import { useAppMessage } from "@/composables/useAppMessage";
import { clientCore, isCommandError } from "@/utils/clientCore";
import { i18n } from "@/utils/locale";
import type { HostEntry } from "@/types/Host";

export const useHostsStore = defineStore("hosts", () => {
  const message = useAppMessage();
  const hosts = ref<HostEntry[]>([]);

  async function load() {
    hosts.value = await clientCore.listHosts();
  }

  async function add(name: string, address: string) {
    try {
      hosts.value = await clientCore.addHost(name, address);
      return true;
    } catch (error) {
      const key = isCommandError(error) ? `errors.${error.kind}` : "errors.unknown";
      message.error(i18n.global.t(key, { address }));
      return false;
    }
  }

  async function remove(address: string) {
    hosts.value = await clientCore.removeHost(address);
  }

  return { hosts, load, add, remove };
});
