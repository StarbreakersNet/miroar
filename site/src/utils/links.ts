import type { Locale } from "@/utils/locale";

export const REPOSITORY_URL = "https://github.com/StarbreakersNet/miroar";
export const RELEASES_URL = `${REPOSITORY_URL}/releases`;
/** Its own site once it is online: `site.yml` looks for it at each build */
export const BASKUL_URL: string =
  import.meta.env.VITE_BASKUL_URL || "https://github.com/StarbreakersNet/baskul";
export const WINDOWS_DOWNLOAD_URL = `${RELEASES_URL}/latest/download/Miroar-Windows-Setup.exe`;
export const MACOS_DOWNLOAD_URL = `${RELEASES_URL}/latest/download/Miroar-macOS.dmg`;

export function guideUrl(locale: Locale) {
  return `${REPOSITORY_URL}/blob/main/docs/user-guide${locale === "fr" ? ".fr" : ""}.md`;
}
