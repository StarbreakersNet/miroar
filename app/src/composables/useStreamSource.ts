import { computed } from "vue";
import { useHostsStore } from "@/stores/hosts";
import { useSessionStore } from "@/stores/session";
import type { Resolution } from "@/types/Video";

const TYPICAL: Resolution = { width: 1920, height: 1080 };

/** The display the previews draw: the watched host's, otherwise that of the first known host */
export function useStreamSource() {
  const hostsStore = useHostsStore();
  const sessionStore = useSessionStore();

  return computed<Resolution>(() => {
    const watched = sessionStore.connected?.address;
    const hosts = hostsStore.hosts.filter(host => host.displays.length > 0);
    const host = hosts.find(entry => entry.address === watched) ?? hosts[0];
    const display = host?.displays.find(entry => entry.id === host.display) ?? host?.displays[0];
    return display?.resolution ?? TYPICAL;
  });
}
