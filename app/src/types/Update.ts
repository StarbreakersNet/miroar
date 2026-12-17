export type UpdateErrorKind =
  | "unreachable"
  | "notPublished"
  | "invalidResponse"
  | "downloadFailed"
  | "checksumMismatch"
  | "installFailed"
  | "nothingToInstall";

export interface UpdateError {
  kind: UpdateErrorKind;
  message: string;
}

export interface UpdateRelease {
  version: string;
  notes: string;
  url: string;
}

export type UpdateState =
  | { state: "idle" }
  | { state: "checking" }
  | { state: "upToDate" }
  | ({ state: "available" } & UpdateRelease)
  | { state: "downloading"; version: string; notes: string; done: number; total: number }
  | ({ state: "ready" } & UpdateRelease)
  | { state: "installing"; version: string }
  | { state: "failed"; error: UpdateError };

export type UpdateInfo = UpdateState & {
  current: string;
  checkedAt: number | null;
  canInstall: boolean;
  releasesUrl: string;
};
