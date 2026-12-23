import { describe, expect, it } from "vitest";
import { channelOf, compareVersions, hostOffer, versionNumber, versionTag } from "@/utils/channel";
import type { HostUpdate, UpdateChannel, UpdateInfo } from "@/types/Update";

function client(channel: UpdateChannel, current: string, ready?: string): UpdateInfo {
  const info = {
    current,
    channel,
    checkedAt: null,
    canInstall: true,
    currentNotes: null,
    goBackVersion: null,
    releasesUrl: "",
  };
  return ready
    ? { ...info, state: "ready", version: ready, notes: "", url: "" }
    : { ...info, state: "upToDate" };
}

function host(channel: UpdateChannel | undefined, current: string): HostUpdate {
  return { current, channel, state: { state: "upToDate" } };
}

describe("versions", () => {
  it("split into a number and a tag", () => {
    expect(["0.12.0-beta.2", "0.12.0-alpha.10", "0.11.0"].map(versionTag)).toEqual([
      "beta 2",
      "alpha 10",
      undefined,
    ]);
    expect(versionNumber("0.12.0-beta.2")).toBe("0.12.0");
    expect(channelOf("0.12.0-alpha.1")).toBe("alpha");
    expect(channelOf("0.11.0")).toBe("stable");
  });

  it("follow the semantic versioning order", () => {
    const sorted = [
      "0.9.3",
      "0.11.0-alpha.2",
      "0.11.0-beta.2",
      "0.11.0-beta.10",
      "0.11.0",
      "0.11.1-beta.1",
      "1.0.0",
    ];
    expect([...sorted].reverse().sort(compareVersions)).toEqual(sorted);
  });
});

describe("the host follows the client's channel", () => {
  it("for a version its own channel does not give", () => {
    const offer = { version: "0.12.0-beta.2", channel: "beta" };
    expect(hostOffer(host("stable", "0.11.0"), client("beta", "0.12.0-beta.2"))).toEqual(offer);
    const ready = client("beta", "0.11.0", "0.12.0-beta.2");
    expect(hostOffer(host("stable", "0.11.0"), ready)).toEqual(offer);
  });

  it("but not for a version it finds by itself", () => {
    expect(hostOffer(host("beta", "0.11.0"), client("beta", "0.12.0-beta.2"))).toBeUndefined();
    expect(hostOffer(host("stable", "0.11.0"), client("beta", "0.12.0"))).toBeUndefined();
  });

  it("nor to an older version", () => {
    expect(hostOffer(host("beta", "0.12.0-beta.2"), client("stable", "0.11.0"))).toBeUndefined();
    expect(hostOffer(host("stable", "0.12.0"), client("beta", "0.12.0-beta.2"))).toBeUndefined();
  });

  it("nor to a version the client's channel left behind", () => {
    const leaving = client("stable", "0.12.0-beta.2");
    expect(hostOffer(host("stable", "0.11.0"), leaving)).toBeUndefined();
  });

  it("nor while the host is busy, or without channels", () => {
    const busy: HostUpdate = { ...host("stable", "0.11.0"), state: { state: "checking" } };
    expect(hostOffer(busy, client("beta", "0.12.0-beta.2"))).toBeUndefined();
    expect(hostOffer(host(undefined, "0.10.8"), client("beta", "0.12.0-beta.2"))).toBeUndefined();
  });
});
