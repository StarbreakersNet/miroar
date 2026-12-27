import type { Locale } from "@/utils/locale";

export const REPOSITORY_URL = "https://github.com/StarbreakersNet/miroar";
export const RELEASES_URL = `${REPOSITORY_URL}/releases`;
export const BASKUL_URL = "https://starbreakersnet.github.io/baskul/";
export const WINDOWS_DOWNLOAD_URL = `${RELEASES_URL}/latest/download/Miroar-Windows-Setup.exe`;
export const MACOS_DOWNLOAD_URL = `${RELEASES_URL}/latest/download/Miroar-macOS.dmg`;

export function guideUrl(locale: Locale) {
  return `${REPOSITORY_URL}/blob/main/docs/user-guide${locale === "fr" ? ".fr" : ""}.md`;
}
