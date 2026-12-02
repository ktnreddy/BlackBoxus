// Builds the "What's new" page from the release notes in docs/releases.
//
// Only published releases are listed. The Website workflow passes them in
// RELEASES as JSON, [{"tag":"v0.3.0","date":"2026-12-03"}], read from
// GitHub; a draft's notes stay off the site until it is published. Without
// RELEASES (a local build), every note is listed, undated.
//
// The notes use a small part of Markdown, converted here: paragraphs,
// "## " headings, "- " and "1. " lists, **bold**, `code` and [links](url).
// Everything is escaped first, so a note can't add markup of its own.
import { readFileSync, readdirSync } from "node:fs";

const NOTES = "../../docs/releases";
const SITE = "https://blackboxus.pages.dev";

/** The sections that say what changed; the rest is about installing. */
const KEEP = /^(What's in it|New|Changed|Fixed|Known limits)$/;

const escape = (text) =>
  text.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function inline(text) {
  return escape(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, label, url) => {
      // Links to this site become site paths.
      const href = url.startsWith(SITE) ? url.slice(SITE.length) || "/" : url;
      return `<a href="${href}">${label}</a>`;
    });
}

/** Converts one block of lines (a paragraph or a list) to HTML. */
function block(lines) {
  if (lines.every((l) => /^- /.test(l))) {
    return `<ul>${lines.map((l) => `<li>${inline(l.slice(2))}</li>`).join("")}</ul>`;
  }
  if (lines.every((l) => /^\d+\. /.test(l))) {
    return `<ol>${lines.map((l) => `<li>${inline(l.replace(/^\d+\. /, ""))}</li>`).join("")}</ol>`;
  }
  return `<p>${inline(lines.join(" "))}</p>`;
}

/** The release's summary (its first paragraph) and the kept sections. */
function render(markdown) {
  const parts = markdown.replace(/\r/g, "").split(/^## /m);
  const intro = (parts.shift() ?? "").trim().split(/\n\s*\n/)[0] ?? "";
  let html = `<p class="lead">${inline(intro.replace(/\n/g, " "))}</p>`;
  for (const part of parts) {
    const [heading = "", ...rest] = part.split("\n");
    if (!KEEP.test(heading.trim())) continue;
    html += `<h3>${inline(heading.trim())}</h3>`;
    for (const chunk of rest.join("\n").trim().split(/\n\s*\n/)) {
      const lines = chunk.split("\n").filter((l) => l.trim() && !l.startsWith(">") && !l.startsWith("|"));
      if (lines.length) html += block(lines);
    }
  }
  return html;
}

const versionOf = (file) => file.replace(/^v|\.md$/g, "").split(".").map(Number);
const newestFirst = (a, b) => {
  const [x, y] = [versionOf(a), versionOf(b)];
  for (let i = 0; i < 3; i++) if (x[i] !== y[i]) return (y[i] ?? 0) - (x[i] ?? 0);
  return 0;
};

/** The page body for the "What's new" page. */
export function whatsNew() {
  const published = process.env.RELEASES ? JSON.parse(process.env.RELEASES) : null;
  const dates = new Map((published ?? []).map((r) => [r.tag, r.date]));
  const files = readdirSync(NOTES)
    .filter((f) => /^v\d+\.\d+\.\d+\.md$/.test(f))
    .filter((f) => !published || dates.has(f.replace(/\.md$/, "")))
    .sort(newestFirst);
  if (files.length === 0) throw new Error("no release notes to list");
  return files
    .map((file) => {
      const tag = file.replace(/\.md$/, "");
      const date = dates.get(tag);
      const when = date
        ? `<p class="small"><time datetime="${escape(date)}">${new Date(`${date}T00:00:00Z`).toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric", timeZone: "UTC" })}</time></p>`
        : "";
      return `<section class="release" id="${tag.replace(/\./g, "-")}"><h2>BlackBoxus ${escape(tag.slice(1))}</h2>${when}${render(readFileSync(`${NOTES}/${file}`, "utf8"))}</section>`;
    })
    .join("\n");
}
