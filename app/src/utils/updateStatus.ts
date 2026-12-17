import type { UpdateInfo } from "@/types/Update";

export interface UpdateStatus {
  key: string;
  params: Record<string, string | number>;
  type?: "success" | "warning" | "error";
}

export function updateStatus(info: UpdateInfo): UpdateStatus {
  switch (info.state) {
    case "idle":
      return { key: "update.status.idle", params: {} };
    case "checking":
      return { key: "update.status.checking", params: {} };
    case "upToDate":
      return { key: "update.status.upToDate", params: {}, type: "success" };
    case "available":
      return { key: "update.status.available", params: { version: info.version }, type: "warning" };
    case "downloading":
      return {
        key: "update.status.downloading",
        params: { version: info.version, percent: downloadPercent(info.done, info.total) },
      };
    case "ready":
      return { key: "update.status.ready", params: { version: info.version }, type: "success" };
    case "installing":
      return { key: "update.status.installing", params: { version: info.version } };
    case "failed":
      return { key: `update.errors.${info.error.kind}`, params: {}, type: "error" };
  }
}

export function downloadPercent(done: number, total: number) {
  return total > 0 ? Math.min(100, Math.floor((done / total) * 100)) : 0;
}

export function isUpdateBusy(info: UpdateInfo) {
  return ["checking", "downloading", "installing"].includes(info.state);
}
