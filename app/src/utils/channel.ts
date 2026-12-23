import type { HostUpdate, UpdateChannel, UpdateInfo } from "@/types/Update";

// From the least to the most stable: a channel also gets the versions of the ones after it
const CHANNEL_ORDER: UpdateChannel[] = ["alpha", "beta", "stable"];

export interface HostOffer {
  version: string;
  channel: UpdateChannel;
}

export function channelOf(version: string): UpdateChannel {
  return CHANNEL_ORDER.find(channel => version.includes(`-${channel}.`)) ?? "stable";
}

export function versionNumber(version: string) {
  return version.split("-")[0];
}

/** "beta 2" for `0.12.0-beta.2`, nothing for a stable version. */
export function versionTag(version: string) {
  return version.split("-")[1]?.replace(".", " ");
}

export function compareVersions(left: string, right: string) {
  const [leftKey, rightKey] = [versionKey(left), versionKey(right)];
  const index = leftKey.findIndex((value, position) => value !== rightKey[position]);
  return index === -1 ? 0 : leftKey[index] - rightKey[index];
}

function versionKey(version: string) {
  const numbers = versionNumber(version).split(".").map(Number);
  const count = Number(version.split("-")[1]?.split(".")[1] ?? 0);
  return [...numbers, CHANNEL_ORDER.indexOf(channelOf(version)), count];
}

function isAccepted(channel: UpdateChannel, version: string) {
  return CHANNEL_ORDER.indexOf(channelOf(version)) >= CHANNEL_ORDER.indexOf(channel);
}

/** What the watched host only gets by moving to this client's channel. */
export function hostOffer(host: HostUpdate, client: UpdateInfo): HostOffer | undefined {
  const { channel, current, state } = host;
  const isHostBusy = ["checking", "downloading", "installing"].includes(state.state);
  if (channel && !isHostBusy) {
    const newest = newestOf(
      [client.current, "version" in client ? client.version : client.current].filter(version =>
        isAccepted(client.channel, version)
      )
    );
    const known = newestOf([current, "version" in state ? state.version : current]);
    const isNews = newest && known && compareVersions(newest, known) > 0;
    return isNews && !isAccepted(channel, newest)
      ? { version: newest, channel: client.channel }
      : undefined;
  }
  return undefined;
}

function newestOf(versions: string[]) {
  return [...versions].sort(compareVersions).at(-1);
}
