export type UpdateErrorKind =
  | "unreachable"
  | "notPublished"
  | "invalidResponse"
  | "downloadFailed"
  | "checksumMismatch"
  | "installFailed"
  | "nothingToInstall";

export type UpdateChannel = "stable" | "beta" | "alpha";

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

/** The watched host's own update, in short: the host installs it when the client asks. */
export type HostUpdateState =
  | { state: "idle" }
  | { state: "checking" }
  | { state: "upToDate" }
  | { state: "available"; version: string }
  | { state: "downloading"; version: string; percent: number }
  | { state: "ready"; version: string }
  | { state: "installing"; version: string }
  | { state: "failed"; kind: string }
  | { state: "unknown" };

export interface HostUpdate {
  current: string;
  state: HostUpdateState;
  /** Absent for a host without channels: it cannot move to the client's. */
  channel?: UpdateChannel;
}

export type UpdateInfo = UpdateState & {
  current: string;
  checkedAt: number | null;
  canInstall: boolean;
  /** As published, null before a first check or for an unpublished version. */
  currentNotes: string | null;
  channel: UpdateChannel;
  /** The channel's latest version, older than the installed one. */
  goBackVersion: string | null;
  releasesUrl: string;
};
