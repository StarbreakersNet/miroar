import type { UpdateInfo } from "@/types/Update";

export interface NotesSection {
  title: string;
  items: string[];
}

export type ReleaseNotesKind = "pending" | "current" | "unreleased";

export interface ReleaseNotes {
  kind: ReleaseNotesKind;
  version: string;
  sections: NotesSection[];
}

const UNRELEASED = "Unreleased";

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

// The coming update's notes (GitHub Release body), otherwise those of the running version,
// read from the CHANGELOG.md built into the app; a build of an unreleased version shows
// the "Unreleased" section
export function releaseNotes(info: UpdateInfo, changelog: string): ReleaseNotes | undefined {
  const pending = pendingNotes(info);
  const candidates: ReleaseNotes[] = [
    ...(pending ? [pending] : []),
    ...sectionNotes(changelog, info.current, "current"),
    ...sectionNotes(changelog, UNRELEASED, "unreleased"),
  ];
  return candidates.find(notes => notes.sections.length > 0);
}

function pendingNotes(info: UpdateInfo): ReleaseNotes | undefined {
  if (info.state === "available" || info.state === "downloading" || info.state === "ready") {
    return { kind: "pending", version: info.version, sections: parseNotes(info.notes) };
  }
  return undefined;
}

function sectionNotes(changelog: string, version: string, kind: ReleaseNotesKind) {
  const entry = changelogEntry(changelog, version);
  return entry === undefined ? [] : [{ kind, version, sections: parseNotes(entry) }];
}

// Release notes are shown as text, never as HTML: only the "### Title" and "- item"
// structure of Keep a Changelog is kept, the inline Markdown is stripped
export function parseNotes(markdown: string): NotesSection[] {
  const sections: NotesSection[] = [];
  for (const line of markdown.split(/\r?\n/)) {
    addLine(sections, line);
  }
  return sections.filter(section => section.items.length > 0);
}

function addLine(sections: NotesSection[], line: string) {
  const heading = /^#{1,6}\s+(.*)$/.exec(line.trim());
  const item = /^\s*[-*+]\s+(.*)$/.exec(line);
  const text = line.trim();
  if (heading) {
    sections.push({ title: plainText(heading[1]), items: [] });
  } else if (item) {
    lastSection(sections).items.push(plainText(item[1]));
  } else if (text) {
    appendToLastItem(lastSection(sections), plainText(text));
  }
}

function lastSection(sections: NotesSection[]) {
  if (sections.length === 0) {
    sections.push({ title: "", items: [] });
  }
  return sections[sections.length - 1];
}

function appendToLastItem(section: NotesSection, text: string) {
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
