import { describe, expect, it } from "vitest";
import en from "@/locales/en.json";
import fr from "@/locales/fr.json";

function textsOf(value: unknown, path = ""): [string, string][] {
  if (value && typeof value === "object") {
    return Object.entries(value).flatMap(([key, child]) =>
      textsOf(child, path ? `${path}.${key}` : key)
    );
  }
  return [[path, String(value)]];
}

function placeholdersOf(texts: [string, string][]) {
  return texts.map(([path, text]) => [path, text.match(/\{\w+\}/g)]);
}

describe("translations", () => {
  const enTexts = textsOf(en);
  const frTexts = textsOf(fr);

  it("have the same keys and placeholders in French and English", () => {
    expect(placeholdersOf(frTexts)).toEqual(placeholdersOf(enTexts));
  });

  it("use no typographic quotes", () => {
    expect([...enTexts, ...frTexts].filter(([, text]) => /[«»“”]/.test(text))).toEqual([]);
  });
});
