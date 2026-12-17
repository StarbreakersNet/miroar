import { describe, expect, it } from "vitest";
import { downloadPercent, isUpdateBusy, updateStatus } from "@/utils/updateStatus";
import type { UpdateInfo, UpdateState } from "@/types/Update";

function info(state: UpdateState): UpdateInfo {
  return { ...state, current: "0.1.0", checkedAt: null, canInstall: true, releasesUrl: "" };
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
