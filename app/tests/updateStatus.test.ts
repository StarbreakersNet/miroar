import { describe, expect, it } from "vitest";
import {
  downloadPercent,
  hostUpdateStatus,
  isHostUpdateNews,
  isUpdateBusy,
  updateStatus,
} from "@/utils/updateStatus";
import type { UpdateInfo, UpdateState } from "@/types/Update";

function info(state: UpdateState): UpdateInfo {
  return {
    ...state,
    current: "0.1.0",
    checkedAt: null,
    canInstall: true,
    currentNotes: null,
    channel: "stable",
    goBackVersion: null,
    releasesUrl: "",
  };
}

describe("update status", () => {
  it("gives the version and the download percentage", () => {
    const status = updateStatus(
      info({ state: "downloading", version: "0.2.0", notes: "", done: 50, total: 200 })
    );
    expect(status).toEqual({
      key: "update.status.downloading",
      params: { version: "0.2.0", percent: 25 },
    });
  });

  it("translates the error by its code", () => {
    const status = updateStatus(
      info({ state: "failed", error: { kind: "checksumMismatch", message: "" } })
    );
    expect(status.key).toBe("update.errors.checksumMismatch");
    expect(status.type).toBe("error");
  });

  it("clamps the percentage, even with no known size", () => {
    expect(downloadPercent(10, 0)).toBe(0);
    expect(downloadPercent(300, 200)).toBe(100);
  });

  it("blocks a new check while work is in progress", () => {
    expect(isUpdateBusy(info({ state: "checking" }))).toBe(true);
    expect(isUpdateBusy(info({ state: "upToDate" }))).toBe(false);
  });
});

describe("host update status", () => {
  it("gives the host's version and progress", () => {
    const status = hostUpdateStatus({
      current: "0.3.1",
      state: { state: "downloading", version: "0.4.0", percent: 40 },
    });
    expect(status).toEqual({
      key: "update.host.status.downloading",
      params: { version: "0.4.0", percent: 40 },
    });
  });

  it("shows beside the stream only what needs attention", () => {
    expect(isHostUpdateNews({ current: "0.3.1", state: { state: "upToDate" } })).toBe(false);
    expect(
      isHostUpdateNews({ current: "0.3.1", state: { state: "ready", version: "0.4.0" } })
    ).toBe(true);
    expect(isHostUpdateNews({ current: "0.3.1", state: { state: "unknown" } })).toBe(false);
  });
});
