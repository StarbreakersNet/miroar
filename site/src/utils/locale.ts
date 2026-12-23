import en from "@/locales/en.json";
import fr from "@/locales/fr.json";

export type Messages = typeof en;
export type Locale = "en" | "fr";

/** The first one is served at the root of the site, the others in their own folder. */
export const LOCALES: Locale[] = ["en", "fr"];

export const MESSAGES: Record<Locale, Messages> = { en, fr };

export function pathOf(locale: Locale) {
  return locale === LOCALES[0] ? "" : `${locale}/`;
}

export function localeOfPath(pathname: string): Locale {
  return LOCALES.find(locale => pathname.includes(`/${locale}/`)) ?? LOCALES[0];
}

export function otherLocale(locale: Locale): Locale {
  return locale === "en" ? "fr" : "en";
}
