import { execFileSync } from "node:child_process";
import path from "node:path";

import type { Locator } from "@playwright/test";

type Column = { at: number; x: number };
type Line = { x: number; y: number; text: string; columns: Column[] };
type Box = { x: number; top: number; width: number; height: number };
type PdfPage = { lines: { y: number; parts: [number, string][] }[]; images: Box[] };

export type Part = { name: string; list: boolean; justified: boolean; page: number; endPage: number; lines: Line[]; image: Box | null };
export type SheetLayout = { parts: Part[]; starts: { page: number; before: string }[]; height: number; footer: Line[] };

const FOOTER_FROM = 771.09;
const LEFT = 70.866;
const HEIGHT = 841.89;
const INSIDE = "inside a block";
const COLUMN = "td, .document-signature p, .document-footer span";

export async function sheetLayout(sheet: Locator): Promise<SheetLayout> {
  return sheet.evaluate((element, { LEFT: left, INSIDE, COLUMN }) => {
    const box = element.getBoundingClientRect();
    const scale = 595.276 / box.width;
    const context = document.createElement("canvas").getContext("2d");
    const ascents = new Map<string, number>();
    const ascentOf = (node: Element) => {
      const { fontFamily, fontSize, fontStyle, fontWeight } = getComputedStyle(node);
      const font = `${fontStyle} ${fontWeight} ${fontSize} ${fontFamily}`;
      const known = ascents.get(font);
      if (known !== undefined || !context) return known ?? 0;
      context.font = font;
      const ascent = Math.round(context.measureText("x").fontBoundingBoxAscent);
      ascents.set(font, ascent);
      return ascent;
    };
    const linesOf = (node: Element) => {
      const lines: { y: number; parts: [number, string, boolean][] }[] = [];
      let last: Element | null = null;
      const walker = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
      const range = document.createRange();
      for (let text = walker.nextNode(); text; text = walker.nextNode()) {
        const value = text.textContent ?? "";
        const ascent = ascentOf(text.parentElement ?? node);
        for (let index = 0; index < value.length; index += 1) {
          if (value[index].trim() === "") continue;
          const column = text.parentElement?.closest(COLUMN) ?? null;
          const begins = column !== null && column !== last;
          last = column;
          range.setStart(text, index);
          range.setEnd(text, index + 1);
          const rect = range.getBoundingClientRect();
          const y = (rect.top + ascent - box.top) * scale;
          const line = lines.find((each) => Math.abs(each.y - y) < 0.6);
          const part: [number, string, boolean] = [(rect.left - box.left) * scale - left, value[index], begins];
          if (line) line.parts.push(part);
          else lines.push({ y, parts: [part] });
        }
      }
      return lines
        .sort((one, other) => one.y - other.y)
        .map(({ y, parts }) => {
          parts.sort((one, other) => one[0] - other[0]);
          return { x: parts[0][0], y, text: parts.map((part) => part[1]).join(""), columns: parts.flatMap(([x, , begins], at) => (begins ? [{ at, x }] : [])) };
        });
    };
    const imageOf = (image: Element) => {
      const rect = image.getBoundingClientRect();
      return { x: (rect.left - box.left) * scale - left, top: (rect.top - box.top) * scale, width: rect.width * scale, height: rect.height * scale };
    };
    const parts: Part[] = [];
    const starts: { page: number; before: string }[] = [];
    let page = 0;
    const waiting: number[] = [];
    const add = (name: string, node: Element, image: Element | null) => {
      parts.push({ name, list: node.hasAttribute("data-list"), justified: getComputedStyle(node).textAlign === "justify", page, endPage: page, lines: image ? [] : linesOf(node), image: image ? imageOf(image) : null });
      for (const start of waiting.splice(0)) starts.push({ page: start, before: name });
    };
    const logo = element.querySelector(".document-logo");
    if (logo) add("logo", logo, logo);
    for (const name of ["title", "subtitle"]) {
      const node = element.querySelector(`.document-${name}`);
      if (node) add(name, node, null);
    }
    [...(element.querySelector(".ProseMirror")?.children ?? [])].forEach((node, index) => {
      if (node.hasAttribute("data-page-end-rule")) {
        page = Number(node.getAttribute("data-page-end-rule"));
        waiting.push(page + 1);
      } else if (!node.hasAttribute("data-page-break") && node.textContent !== "") add(`${index}: ${node.textContent?.slice(0, 24)}`, node, null);
      else if (node.hasAttribute("data-document-image")) add(`${index}: image`, node, node.querySelector("img"));
      const crossed = /\d+/.exec(node.getAttribute("data-page-end") ?? "");
      if (crossed) {
        starts.push({ page: Number(crossed[0]), before: INSIDE });
        page = Number(crossed[0]) - 1;
        parts[parts.length - 1].endPage = page;
      }
    });
    const signatures = element.querySelector(".document-signatures");
    if (signatures) add("signatures", signatures, null);
    const footer = element.querySelector(".document-footer");
    return { parts, starts, height: box.height * scale, footer: footer ? linesOf(footer) : [] };
  }, { LEFT, INSIDE, COLUMN });
}

export function pdfPages(file: string): PdfPage[] {
  return JSON.parse(execFileSync(process.execPath, [path.join(__dirname, "pdf-layout.mjs"), file], { encoding: "utf8", maxBuffer: 1 << 26 })) as PdfPage[];
}

export function pdfParts(pages: PdfPage[], sheet: Part[]): Part[] {
  const letters = pages.flatMap(({ lines }, page) =>
    lines
      .filter(({ y }) => y < FOOTER_FROM)
      .flatMap((line) => line.parts.flatMap(([x, text]) => [...text.replace(/[\s\u200b\u2060]/g, "")].map((letter) => ({ letter, page, line, x })))),
  );
  const images = pages.flatMap((page, index) => page.images.map((image) => ({ ...image, x: image.x - LEFT, page: index })));
  let next = 0;
  return sheet.map(({ name, list, justified, lines, image }) => {
    if (image) {
      const found = images.shift();
      if (!found) throw new Error(`${name}: the PDF has no such image`);
      const { page, ...box } = found;
      return { name, list, justified, page, endPage: page, lines: [], image: box };
    }
    const found: { page: number; line: PdfPage["lines"][number]; x: number; text: string; columns: Column[] }[] = [];
    const wanted = lines.flatMap((line) => [...line.text].map((letter, at) => ({ letter, begins: line.columns.some((column) => column.at === at) })));
    for (const { letter, begins } of wanted) {
      while (list && letters[next] && letters[next].letter !== letter && /[\d.•]/.test(letters[next].letter)) next += 1;
      const drawn = letters[next];
      if (drawn?.letter !== letter) {
        throw new Error(`${name}: the PDF reads "${letters.slice(next, next + 30).map((each) => each.letter).join("")}" where the page has "${letter}"`);
      }
      if (found.at(-1)?.line !== drawn.line) found.push({ page: drawn.page, line: drawn.line, x: drawn.x, text: "", columns: [] });
      const last = found[found.length - 1];
      if (begins) last.columns.push({ at: last.text.length, x: drawn.x - LEFT });
      last.text += letter;
      next += 1;
    }
    return {
      name,
      list,
      justified,
      page: found[0]?.page ?? 0,
      endPage: found.at(-1)?.page ?? 0,
      lines: found.map(({ line, x, text, columns }) => ({ x: x - LEFT, y: line.y, text, columns })),
      image: null,
    };
  });
}

const topOf = (part: Part) => part.image?.top ?? part.lines[0].y;
const bottomOf = (part: Part) => (part.image ? part.image.top + part.image.height : (part.lines.at(-1)?.y ?? 0));

export type Difference = { name: string; what: string; page: number; print: number };

export function measuresOf(sheet: Part[], print: Part[]): Difference[] {
  let origin = { print: 0, sheet: 0, page: 0 };
  return sheet.flatMap((part, index) => {
    const drawn = print[index];
    const rows: Difference[] = [];
    const compare = (what: string, page: number, printed: number) => rows.push({ name: part.name, what, page, print: printed });
    if (drawn.page > origin.page) origin = { print: topOf(drawn), sheet: topOf(part), page: drawn.page };
    compare("top", topOf(part) - origin.sheet, topOf(drawn) - origin.print);
    if (part.justified) origin.sheet += bottomOf(part) - topOf(part) - (bottomOf(drawn) - topOf(drawn));
    if (part.image && drawn.image) {
      compare("x", part.image.x, drawn.image.x);
      compare("width", part.image.width, drawn.image.width);
      compare("height", part.image.height, drawn.image.height);
    } else {
      compare("x", part.lines[0].x, drawn.lines[0].x);
      const columns = drawn.lines.flatMap((line) => line.columns);
      part.lines.flatMap((line) => line.columns).forEach(({ x }, column) => compare(`x of column ${column + 1}`, x, columns[column].x));
      if (!part.justified) compare("lines", part.lines.length, drawn.lines.length);
      if (!part.justified && drawn.page === drawn.endPage) compare("first to last line", bottomOf(part) - topOf(part), bottomOf(drawn) - topOf(drawn));
    }
    const before = print[index - 1];
    if (before && before.endPage === drawn.page && part.page === sheet[index - 1].endPage) {
      compare("gap above", topOf(part) - bottomOf(sheet[index - 1]), topOf(drawn) - bottomOf(before));
    }
    return rows;
  });
}

export function footerMeasures({ height, footer }: SheetLayout, pages: PdfPage[]): Difference[] {
  const print = pages[0].lines.filter(({ y }) => y >= FOOTER_FROM);
  return [
    { name: "footer", what: "lines", page: footer.length, print: print.length },
    ...footer.slice(0, print.length).flatMap(({ x, y, columns }, index) => {
      const { y: printed, parts } = print[index];
      const name = `footer ${index + 1}`;
      const number = columns.length > 1 ? parts.find(([, text]) => text.startsWith("Página")) : undefined;
      return [
        { name, what: "x", page: x, print: parts[0][0] - LEFT },
        { name, what: "distance to the end of the page", page: height - y, print: HEIGHT - printed },
        ...(columns.length > 1 ? [{ name, what: "x of the page number", page: columns[1].x, print: (number?.[0] ?? 0) - LEFT }] : []),
      ];
    }),
  ];
}

export function startsOf(print: Part[]): { page: number; before: string }[] {
  return Array.from({ length: print.at(-1)?.endPage ?? 0 }, (_, index) => ({
    page: index + 2,
    before: print.find((part) => part.page === index + 1)?.name ?? INSIDE,
  }));
}
