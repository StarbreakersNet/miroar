/** A number as the user reads it: "17,8" in French, "17.8" in English */
export function formatFigure(value: number, locale: string, digits = 0) {
  return value.toLocaleString(locale, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
}
