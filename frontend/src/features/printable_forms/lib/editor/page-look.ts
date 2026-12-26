import type { Node as PmNode } from "prosemirror-model";

import { bodyPositions } from "./convert";

export type PageMark = { pos: number; page: number; crossing: boolean };
export type PageLook = { signed: boolean; marks: readonly PageMark[] };
export type BoxPart = "only" | "start" | "middle" | "end";

export const pageStartText = (page: number) => `A página ${page + 1} começa por aqui`;

export function isBlank(node: PmNode): boolean {
  let blank = true;
  node.forEach((child) => {
    if (child.type.name === "hard_break") return;
    if (!child.isText || (child.text ?? "").trim() !== "") blank = false;
  });
  return blank;
}

export function closingStart(doc: PmNode, signed: boolean): number {
  let start = doc.childCount;
  if (!signed) return start;
  while (start > 0) {
    const node = doc.child(start - 1);
    if (node.type.name !== "paragraph" || !(node.attrs.align === "right" || isBlank(node))) break;
    start -= 1;
  }
  return start;
}

export function sectionBoxes(doc: PmNode, signed: boolean): Map<number, BoxPart> {
  const parts = new Map<number, BoxPart>();
  const closing = closingStart(doc, signed);
  let section: number[] = [];
  const close = () => {
    section.forEach((pos, index) => {
      const last = index === section.length - 1;
      parts.set(pos, index === 0 ? (last ? "only" : "start") : last ? "end" : "middle");
    });
    section = [];
  };
  doc.forEach((node, pos, index) => {
    const title = node.type.name === "heading" && node.attrs.level === 1;
    if (title || node.type.name === "page_break" || index === closing) close();
    if (title || (section.length > 0 && node.type.name !== "page_break")) section.push(pos);
  });
  close();
  return parts;
}

export function pageMarks(doc: PmNode, starts: readonly (string | null)[]): PageMark[] {
  const positions = bodyPositions(doc);
  const begin = (start: string | null | undefined): number | null => {
    if (start === "signatures") return positions.length;
    const match = /^body\.(\d+)$/.exec(start ?? "");
    return match && Number(match[1]) < positions.length ? Number(match[1]) : null;
  };
  const marks: PageMark[] = [];
  for (let page = 1; page < starts.length; page += 1) {
    const index = begin(starts[page]);
    if (index !== null) {
      marks.push({ pos: positions[index] ?? doc.content.size, page, crossing: false });
      continue;
    }
    const next = starts.slice(page).map(begin).find((value) => value !== null) ?? positions.length;
    const crossed = positions[next - 1];
    if (crossed !== undefined && !marks.some((mark) => mark.crossing && mark.pos === crossed)) marks.push({ pos: crossed, page, crossing: true });
  }
  return marks;
}
