import { Fragment, Slice, type Node as PmNode } from "prosemirror-model";

const INVISIBLE_RANGES: readonly [number, number][] = [
  [0x00, 0x08],
  [0x0b, 0x1f],
  [0x7f, 0x9f],
  [0xad, 0xad],
  [0x200b, 0x200f],
  [0x2028, 0x202e],
  [0x2060, 0x2064],
  [0x2066, 0x206f],
  [0xfeff, 0xfeff],
];

function isInvisible(code: number): boolean {
  return INVISIBLE_RANGES.some(([from, to]) => code >= from && code <= to);
}

const TAB = /\t/g;

export function cleanText(text: string): string {
  return Array.from(text.replace(TAB, " ").replace(/\r\n?/g, "\n"))
    .filter((char) => char === "\n" || !isInvisible(char.codePointAt(0) ?? 0))
    .join("");
}

const DROPPED_TAGS = ["img", "picture", "svg", "video", "audio", "iframe", "object", "embed", "canvas", "style", "script", "meta", "link", "title", "head"];
const VISIBLE_STYLE = /(?:^|;)\s*(?:color|background|background-color|font-family|font-size|font|mso-highlight)\s*:/i;

export type CleanedHtml = { html: string; dropped: boolean };

function markerText(element: Element): string | null {
  const ignored = [...element.querySelectorAll("span")].find((span) => /mso-list\s*:\s*ignore/i.test(span.getAttribute("style") ?? ""));
  if (!ignored) return null;
  const text = ignored.textContent ?? "";
  ignored.remove();
  return text.trim();
}

function convertWordLists(doc: Document): void {
  for (const paragraph of [...doc.querySelectorAll("p")]) {
    const className = paragraph.getAttribute("class") ?? "";
    const style = paragraph.getAttribute("style") ?? "";
    if (!/MsoListParagraph/i.test(className) && !/mso-list\s*:/i.test(style)) continue;
    const marker = markerText(paragraph);
    const item = doc.createElement("li");
    item.setAttribute("data-list", marker !== null && /^\(?\w{1,3}[.)]$/.test(marker) ? "numbered" : "bulleted");
    const align = paragraph.style.textAlign;
    if (align) item.style.textAlign = align;
    while (paragraph.firstChild) item.append(paragraph.firstChild);
    paragraph.replaceWith(item);
  }
}

function flattenTables(doc: Document): boolean {
  const tables = [...doc.querySelectorAll("table")];
  for (const table of tables) {
    const paragraphs: HTMLElement[] = [];
    for (const cell of [...table.querySelectorAll("td, th")]) {
      if (cell.closest("table") !== table) continue;
      const text = [...cell.childNodes]
        .map((node) => node.textContent ?? "")
        .join(" ")
        .replace(/\s+/g, " ")
        .trim();
      if (text === "") continue;
      const paragraph = doc.createElement("p");
      paragraph.textContent = text;
      paragraphs.push(paragraph);
    }
    table.replaceWith(...paragraphs);
  }
  return tables.length > 0;
}

export function cleanPastedHtml(html: string): CleanedHtml {
  const doc = new DOMParser().parseFromString(html, "text/html");
  let dropped = false;
  for (const tag of DROPPED_TAGS) {
    for (const element of [...doc.querySelectorAll(tag)]) {
      if (!["style", "script", "meta", "link", "title", "head"].includes(tag)) dropped = true;
      element.remove();
    }
  }
  convertWordLists(doc);
  if (flattenTables(doc)) dropped = true;
  for (const element of [...doc.body.querySelectorAll("*")]) {
    const style = element.getAttribute("style") ?? "";
    if (VISIBLE_STYLE.test(style) || element.tagName === "FONT") dropped = true;
    if (element.tagName === "A" && element.hasAttribute("href")) dropped = true;
  }
  return { html: doc.body.innerHTML, dropped };
}

export type ChipFilter = (type: "variable" | "free_field", value: string) => boolean;

function cleanFragment(fragment: Fragment, keepChip: ChipFilter): Fragment {
  const nodes: PmNode[] = [];
  fragment.forEach((node) => {
    if (node.type.name === "variable" || node.type.name === "free_field") {
      const type = node.type.name === "variable" ? "variable" : "free_field";
      if (keepChip(type, (node.attrs.key ?? node.attrs.id) as string)) nodes.push(node);
      return;
    }
    if (node.isText) {
      const text = cleanText(node.text ?? "").replace(/\n/g, " ");
      if (text !== "") nodes.push(node.type.schema.text(text, node.marks));
      return;
    }
    nodes.push(node.copy(cleanFragment(node.content, keepChip)));
  });
  return Fragment.fromArray(nodes);
}

export function cleanSlice(slice: Slice, keepChip: ChipFilter): Slice {
  return new Slice(cleanFragment(slice.content, keepChip), slice.openStart, slice.openEnd);
}
