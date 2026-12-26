import { Fragment, Slice, type Node as PmNode } from "prosemirror-model";

import type { TableLimits, TableLook } from "../../api/types";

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

const DROPPED_TAGS = ["img", "picture", "svg", "video", "audio", "iframe", "object", "embed", "canvas", "style", "script", "meta", "link", "title", "head", "[data-unknown-block]", "[data-document-image]"];
const VISIBLE_STYLE = /(?:^|;)\s*(?:color|background|background-color|font-family|font-size|font|mso-highlight)\s*:/i;

export type CleanedHtml = { html: string; dropped: boolean; over: boolean };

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

function liftCaptions(doc: Document, inCell: boolean): boolean {
  const captions = [...doc.querySelectorAll("caption")];
  for (const caption of captions) {
    const paragraph = doc.createElement("p");
    paragraph.textContent = (caption.textContent ?? "").replace(/\s+/g, " ").trim();
    if (!inCell && paragraph.textContent !== "") caption.closest("table")?.before(paragraph);
    caption.remove();
  }
  return inCell && captions.length > 0;
}

function flattenTable(doc: Document, table: Element): void {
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

export type TablePaste = { limits: TableLimits; room: number; look: TableLook };

const OWN_TABLE = "data-document-table";
const OWN_SLICE = "data-pm-slice";
const CELL_MARKS: Record<string, string> = { STRONG: "strong", B: "strong", EM: "em", I: "em", U: "u" };
const CELL_BLOCKS = new Set(["P", "DIV", "LI", "UL", "OL", "H1", "H2", "H3", "H4", "H5", "H6", "BLOCKQUOTE", "PRE", "TABLE", "TR", "TD", "TH"]);
const CHIP_ATTRIBUTES = ["data-variable", "data-free-field"];

function cellParts(doc: Document, cell: Element, own: boolean): ("break" | Node)[] {
  const parts: ("break" | Node)[] = [];
  const add = (node: Node, marks: readonly string[]) =>
    parts.push(
      marks.reduceRight<Node>((inner, mark) => {
        const element = doc.createElement(mark);
        element.append(inner);
        return element;
      }, node),
    );
  const lineStarts = () => parts.length === 0 || parts[parts.length - 1] === "break";
  const walk = (node: Node, marks: readonly string[]) => {
    if (node.nodeType === Node.TEXT_NODE) {
      const text = (node.textContent ?? "").replace(/\s+/g, " ");
      if (text !== "" && !(text === " " && lineStarts())) add(doc.createTextNode(text), marks);
      return;
    }
    if (!(node instanceof Element)) return;
    const chip = CHIP_ATTRIBUTES.find((attribute) => node.hasAttribute(attribute));
    if (chip) {
      const span = doc.createElement("span");
      span.setAttribute(chip, node.getAttribute(chip) ?? "");
      add(span, marks);
      return;
    }
    if (node.tagName === "BR") {
      parts.push("break");
      return;
    }
    const block = CELL_BLOCKS.has(node.tagName);
    if (block && !lineStarts()) parts.push("break");
    const mark = own ? CELL_MARKS[node.tagName] : undefined;
    for (const child of node.childNodes) walk(child, mark ? [...marks, mark] : marks);
    if (block && !lineStarts()) parts.push("break");
  };
  for (const child of cell.childNodes) walk(child, []);
  while (parts[0] === "break") parts.shift();
  while (parts[parts.length - 1] === "break") parts.pop();
  return parts;
}

function hasText(cell: Element): boolean {
  return (cell.textContent ?? "").trim() !== "";
}

function spanOf(cell: Element, name: "colspan" | "rowspan", room: number): number {
  const value = Number.parseInt(cell.getAttribute(name) ?? "1", 10);
  if (name === "rowspan" && value === 0) return room;
  return Math.min(Number.isNaN(value) || value < 1 ? 1 : value, room);
}

function gridOf(rows: readonly Element[], columns: number): { grid: (Element | null)[][]; over: boolean } {
  const grid: (Element | null)[][] = rows.map(() => []);
  let over = false;
  rows.forEach((row, r) => {
    let column = 0;
    for (const cell of [...row.children].filter((child) => child.matches("td, th"))) {
      while (grid[r][column] !== undefined) column += 1;
      if (column >= columns) {
        over ||= hasText(cell);
        continue;
      }
      const width = spanOf(cell, "colspan", columns - column);
      const height = spanOf(cell, "rowspan", rows.length - r);
      for (let down = 0; down < height; down += 1) for (let across = 0; across < width; across += 1) grid[r + down][column + across] ??= null;
      grid[r][column] = cell;
      column += width;
    }
  });
  return { grid, over };
}

function rebuildTable(doc: Document, table: Element, paste: TablePaste, room: number): { cells: number; over: boolean } {
  const whole = table.hasAttribute(OWN_TABLE);
  const own = whole || table.hasAttribute(OWN_SLICE);
  const all = [...table.querySelectorAll("tr")].filter((row) => row.closest("table") === table);
  const first = all[0];
  if (!first || (!whole && all.length === 1 && first.children.length === 1)) {
    table.replaceWith(...(first?.children[0].childNodes ?? []));
    return { cells: 0, over: false };
  }
  const { limits } = paste;
  const { grid, over: wide } = gridOf(all.slice(0, limits.table_rows), limits.table_columns);
  const width = Math.max(1, ...grid.map((row) => row.length));
  const height = Math.min(grid.length, Math.floor(limits.table_cells / width), Math.floor(room / width));
  if (height <= 0) {
    flattenTable(doc, table);
    return { cells: 0, over: true };
  }
  const header = whole ? table.getAttribute("data-header") === "true" : first.closest("thead") !== null || [...first.children].every((cell) => cell.tagName === "TH");
  const columns = whole ? (table.getAttribute("data-columns") ?? "").split(",").slice(0, width) : [];
  while (columns.length < width) columns.push("1:left");
  const result = doc.createElement("table");
  result.setAttribute("data-look", (whole && table.getAttribute("data-look")) || paste.look);
  result.setAttribute("data-header", String(header));
  result.setAttribute("data-columns", columns.join(","));
  for (const cells of grid.slice(0, height)) {
    const row = doc.createElement("tr");
    for (let column = 0; column < width; column += 1) {
      const text = doc.createElement("p");
      const cell = cells[column];
      for (const part of cell ? cellParts(doc, cell, own) : []) text.append(part === "break" ? doc.createElement("br") : part);
      const target = doc.createElement("td");
      target.append(text);
      row.append(target);
    }
    result.append(row);
  }
  const over = wide || all.slice(height).some(hasText);
  table.replaceWith(result);
  return { cells: width * height, over };
}

function rebuildTables(doc: Document, paste: TablePaste): boolean {
  let room = paste.room;
  let over = false;
  for (const table of [...doc.querySelectorAll("table")]) {
    if (!table.isConnected) continue;
    const result = rebuildTable(doc, table, paste, room);
    room -= result.cells;
    over ||= result.over;
  }
  for (const table of doc.querySelectorAll("table")) {
    while (table.parentElement?.tagName === "DIV") table.parentElement.replaceWith(...table.parentElement.childNodes);
  }
  return over;
}

function resetSliceContext(doc: Document): void {
  const table = doc.querySelector("table") !== null;
  for (const element of doc.querySelectorAll(`[${OWN_SLICE}]`)) {
    if (table) element.removeAttribute(OWN_SLICE);
    else if (element.getAttribute(OWN_SLICE)?.includes('"table"')) element.setAttribute(OWN_SLICE, "1 1 []");
  }
}

export function cleanPastedHtml(html: string, tables: TablePaste | null = null, inCell = false): CleanedHtml {
  const doc = new DOMParser().parseFromString(html, "text/html");
  let dropped = false;
  let over = false;
  for (const tag of DROPPED_TAGS) {
    for (const element of [...doc.querySelectorAll(tag)]) {
      if (!["style", "script", "meta", "link", "title", "head"].includes(tag)) dropped = true;
      element.remove();
    }
  }
  convertWordLists(doc);
  for (const element of [...doc.body.querySelectorAll("*")]) {
    const style = element.getAttribute("style") ?? "";
    if (VISIBLE_STYLE.test(style) || element.tagName === "FONT") dropped = true;
    if (element.tagName === "A" && element.hasAttribute("href")) dropped = true;
  }
  if (liftCaptions(doc, inCell)) dropped = true;
  if (tables) over = rebuildTables(doc, tables);
  else {
    const found = [...doc.querySelectorAll("table")];
    for (const table of found) flattenTable(doc, table);
    if (found.length > 0) dropped = true;
  }
  resetSliceContext(doc);
  return { html: doc.body.innerHTML, dropped, over };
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
