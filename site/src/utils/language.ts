import { LOCALES, type Locale } from "@/utils/locale";

const STORAGE_KEY = "miroar-language";

/**
 * Leaves the main page for the visitor's language: the one they picked, otherwise the browser's.
 * Copied as text into the page, to run before anything shows: it can only use its arguments.
 */
export function openPreferredPage(storageKey: string, home: string, locales: string[]) {
  const others = locales.slice(1);
  let picked: string | null = null;
  try {
    picked = localStorage.getItem(storageKey);
  } catch {
    // Storage is blocked
  }
  const known = [picked ?? "", ...navigator.languages.map(language => language.split("-")[0])];
  const preferred = known.find(language => locales.includes(language)) ?? "";
  // Without storage, only this tells that the visitor has just picked the main language
  const isPickedNow = others.some(locale =>
    document.referrer.startsWith(`${location.origin}${home}${locale}/`)
  );
  if (others.includes(preferred) && !isPickedNow) {
    document.documentElement.style.visibility = "hidden";
    location.replace(`${home}${preferred}/${location.search}${location.hash}`);
  }
}

export function openPreferredPageScript() {
  const values = [STORAGE_KEY, import.meta.env.BASE_URL, LOCALES].map(value =>
    JSON.stringify(value)
  );
  return `(${openPreferredPage})(${values.join(", ")})`;
}

export function rememberLanguage(locale: Locale) {
  try {
    localStorage.setItem(STORAGE_KEY, locale);
  } catch {
    // Storage is blocked: the link still opens the page
  }
}
