import { describe, expect, it } from "vitest";
import { downloadPercent, isUpdateBusy, updateStatus } from "@/utils/updateStatus";
import type { UpdateInfo, UpdateState } from "@/types/Update";

function info(state: UpdateState): UpdateInfo {
  return { ...state, current: "0.1.0", checkedAt: null, canInstall: true, releasesUrl: "" };
}

describe("état des mises à jour", () => {
  it("donne la version et le pourcentage du téléchargement", () => {
    const status = updateStatus(
      info({ state: "downloading", version: "0.2.0", done: 50, total: 200 })
    );
    expect(status).toEqual({
      key: "update.status.downloading",
      params: { version: "0.2.0", percent: 25 },
    });
  });

  it("traduit l'erreur par son code", () => {
    const status = updateStatus(
      info({ state: "failed", error: { kind: "checksumMismatch", message: "" } })
    );
    expect(status.key).toBe("update.errors.checksumMismatch");
    expect(status.type).toBe("error");
  });

  it("borne le pourcentage, même sans taille connue", () => {
    expect(downloadPercent(10, 0)).toBe(0);
    expect(downloadPercent(300, 200)).toBe(100);
  });

  it("bloque une nouvelle recherche pendant le travail en cours", () => {
    expect(isUpdateBusy(info({ state: "checking" }))).toBe(true);
    expect(isUpdateBusy(info({ state: "upToDate" }))).toBe(false);
  });
});
