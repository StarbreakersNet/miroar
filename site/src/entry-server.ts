import { createSSRApp } from "vue";
import { renderToString } from "vue/server-renderer";
import fontUrl from "@fontsource-variable/jost/files/jost-latin-wght-normal.woff2?url";
import App from "@/App.vue";
import { openPreferredPageScript } from "@/utils/language";
import { LOCALES, MESSAGES, pathOf } from "@/utils/locale";

export async function renderPages() {
  const pages = LOCALES.map(async locale => ({
    locale,
    path: pathOf(locale),
    meta: MESSAGES[locale].meta,
    html: await renderToString(createSSRApp(App, { locale })),
  }));
  return {
    fontUrl,
    base: import.meta.env.BASE_URL,
    languageScript: openPreferredPageScript(),
    pages: await Promise.all(pages),
  };
}
