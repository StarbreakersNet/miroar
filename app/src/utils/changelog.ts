import type { UpdateInfo } from "@/types/Update";
import type { Locale } from "@/utils/locale";

export interface NotesSection {
  title: string;
  /** Above other sections: "Everything since 0.11.0" above "Added" */
  isGroup: boolean;
  items: string[];
}

interface ParsedSection {
  title: string;
  items: string[];
  /** Of its heading, 0 without one */
  level: number;
}

export type ReleaseNotesKind = "pending" | "current" | "unreleased";

export interface ReleaseNotes {
  kind: ReleaseNotesKind;
  version: string;
  sections: NotesSection[];
}

const UNRELEASED = "Unreleased";
// Written by the release-workflows repository, after the English notes
const FRENCH_NOTES = /<details>\s*<summary>Français<\/summary>([\s\S]*?)<\/details>/;

// Body of a "## [version]" section of CHANGELOG.md, up to the next "## " heading
export function changelogEntry(changelog: string, version: string) {
  const heading = `## [${version}]`;
  const lines = changelog.split(/\r?\n/);
  const start = lines.findIndex(line => line.startsWith(heading));
  if (start >= 0) {
    const rest = lines.slice(start + 1);
    const end = rest.findIndex(line => line.startsWith("## "));
    return (end === -1 ? rest : rest.slice(0, end)).join("\n");
  }
  return undefined;
}

// The coming update's notes, otherwise those of the running version, both as published (GitHub
// Release body): they may have been edited after the build. The changelogs built into the app
// stand in for them before a first check; a build of an unreleased version shows the "Unreleased"
// section. Notes that are not translated are shown in English
export function releaseNotes(
  info: UpdateInfo,
  changelogs: Record<Locale, string>,
  locale: Locale
): ReleaseNotes | undefined {
  const locales = [...new Set<Locale>([locale, "en"])];
  const candidates: ReleaseNotes[] = [
    ...locales.flatMap(language => pendingNotes(info, language)),
    ...locales.map(language => publishedNotes(info, language)),
    ...locales.flatMap(language => sectionNotes(changelogs[language], info.current, "current")),
    ...locales.flatMap(language => sectionNotes(changelogs[language], UNRELEASED, "unreleased")),
  ];
  return candidates.find(notes => notes.sections.length > 0);
}

function pendingNotes(info: UpdateInfo, locale: Locale): ReleaseNotes[] {
  if (info.state === "available" || info.state === "downloading" || info.state === "ready") {
    const notes = localizedBody(info.notes, locale);
    return [{ kind: "pending", version: info.version, sections: parseNotes(notes) }];
  }
  return [];
}

function publishedNotes({ current, currentNotes }: UpdateInfo, locale: Locale): ReleaseNotes {
  const notes = localizedBody(currentNotes ?? "", locale);
  return { kind: "current", version: current, sections: parseNotes(notes) };
}

function localizedBody(body: string, locale: Locale) {
  return locale === "fr" ? (FRENCH_NOTES.exec(body)?.[1] ?? "") : body.replace(FRENCH_NOTES, "");
}

function sectionNotes(changelog: string, version: string, kind: ReleaseNotesKind) {
  const entry = changelogEntry(changelog, version);
  return entry === undefined ? [] : [{ kind, version, sections: parseNotes(entry) }];
}

// Release notes are shown as text, never as HTML: only the "### Title" and "- item"
// structure of Keep a Changelog is kept, the inline Markdown is stripped
export function parseNotes(markdown: string): NotesSection[] {
  const sections: ParsedSection[] = [];
  for (const line of markdown.split(/\r?\n/)) {
    addLine(sections, line);
  }
  const filled = sections.filter(section => section.items.length > 0);
  const deepest = Math.max(...filled.map(section => section.level));
  return sections
    .filter((section, index) => section.items.length > 0 || hasContent(sections, index))
    .map(({ title, items, level }) => ({ title, items, isGroup: level > 0 && level < deepest }));
}

// A title with no item of its own stays when a deeper section has some
function hasContent(sections: ParsedSection[], index: number) {
  const { level } = sections[index];
  const rest = sections.slice(index + 1);
  const end = rest.findIndex(section => section.level <= level);
  return (end === -1 ? rest : rest.slice(0, end)).some(section => section.items.length > 0);
}

function addLine(sections: ParsedSection[], line: string) {
  const heading = /^(#{1,6})\s+(.*)$/.exec(line.trim());
  const item = /^\s*[-*+]\s+(.*)$/.exec(line);
  const text = line.trim();
  if (heading) {
    sections.push({ title: plainText(heading[2]), items: [], level: heading[1].length });
  } else if (item) {
    lastSection(sections).items.push(plainText(item[1]));
  } else if (text) {
    appendToLastItem(lastSection(sections), plainText(text));
  }
}

function lastSection(sections: ParsedSection[]) {
  if (sections.length === 0) {
    sections.push({ title: "", items: [], level: 0 });
  }
  return sections[sections.length - 1];
}

function appendToLastItem(section: ParsedSection, text: string) {
  const last = section.items.length - 1;
  if (last >= 0) {
    section.items[last] = `${section.items[last]} ${text}`;
  } else {
    section.items.push(text);
  }
}

function plainText(markdown: string) {
  return markdown
    .replace(/!?\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/(\*\*|__|`)/g, "")
    .trim();
}
