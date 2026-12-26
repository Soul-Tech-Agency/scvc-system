import type { Mark as PmMark, Node as PmNode, Schema } from "prosemirror-model";

import type { Align, BodyBlock, ImageBlock, Inline, Mark, PlainInline, TableBlock, TableColumn, TableLook } from "../../api/types";
import type { Design } from "../design";
import { documentSchema, lineSchema } from "./schema";

const MARK_ORDER: readonly Mark[] = ["bold", "italic", "underline"];

export function scalarLength(text: string): number {
  return [...text].length;
}

export function scalarToUnits(text: string, scalarOffset: number): number {
  return [...text].slice(0, scalarOffset).join("").length;
}

function marksOf(node: PmNode): Mark[] | undefined {
  const names = node.marks.map((mark) => mark.type.name as Mark);
  const sorted = MARK_ORDER.filter((mark) => names.includes(mark));
  return sorted.length > 0 ? sorted : undefined;
}

function pmMarks(schema: Schema, marks: Mark[] | undefined): PmMark[] {
  return (marks ?? []).filter((mark) => schema.marks[mark]).map((mark) => schema.marks[mark].create());
}

function withMarks<T extends object>(value: T, marks: Mark[] | undefined): T & { marks?: Mark[] } {
  return marks ? { ...value, marks } : value;
}

export function inlineOf(node: PmNode): Inline | null {
  if (node.isText) return withMarks({ type: "text" as const, text: node.text ?? "" }, marksOf(node));
  if (node.type.name === "variable") return withMarks({ type: "variable" as const, key: node.attrs.key as string }, marksOf(node));
  if (node.type.name === "free_field") return withMarks({ type: "free_field" as const, id: node.attrs.id as string }, marksOf(node));
  if (node.type.name === "hard_break") return { type: "line_break" };
  return null;
}

function contentOf(node: PmNode): Inline[] {
  const result: Inline[] = [];
  node.forEach((child) => {
    const inline = inlineOf(child);
    if (inline && !(inline.type === "text" && inline.text === "")) result.push(inline);
  });
  return result;
}

function inlineNodes(content: readonly Inline[]): PmNode[] {
  const schema = documentSchema;
  const nodes: PmNode[] = [];
  for (const inline of content) {
    if (inline.type === "text") {
      if (inline.text !== "") nodes.push(schema.text(inline.text, pmMarks(schema, inline.marks)));
    } else if (inline.type === "variable") {
      nodes.push(schema.nodes.variable.create({ key: inline.key }, null, pmMarks(schema, inline.marks)));
    } else if (inline.type === "free_field") {
      nodes.push(schema.nodes.free_field.create({ id: inline.id }, null, pmMarks(schema, inline.marks)));
    } else {
      nodes.push(schema.nodes.hard_break.create());
    }
  }
  return nodes;
}

export function tableNode({ look, header_row, columns, rows }: Omit<TableBlock, "type">): PmNode {
  const { table, table_row, table_cell, cell_text } = documentSchema.nodes;
  return table.create(
    { look, header_row, columns },
    rows.map((row) => table_row.create(null, row.map((cell) => table_cell.create(null, cell_text.create(null, inlineNodes(cell.content)))))),
  );
}

const BLOCK_KEYS: Record<BodyBlock["type"], readonly string[]> = {
  heading: ["type", "level", "align", "content"],
  paragraph: ["type", "align", "content"],
  list: ["type", "style", "align", "items"],
  page_break: ["type"],
  image: ["type", "image_id", "width_mm", "align"],
  table: ["type", "look", "header_row", "columns", "rows"],
};

const INLINE_KEYS: Record<Inline["type"], readonly string[]> = {
  text: ["type", "text", "marks"],
  variable: ["type", "key", "marks"],
  free_field: ["type", "id", "marks"],
  line_break: ["type"],
};

function hasOnly(value: object, keys: readonly string[] | undefined): boolean {
  return keys !== undefined && Object.keys(value).every((key) => keys.includes(key));
}

function isKnownInline(inline: Inline): boolean {
  return hasOnly(inline, INLINE_KEYS[inline.type]) && (inline.type === "line_break" || (inline.marks ?? []).every((mark) => MARK_ORDER.includes(mark)));
}

function isKnownBlock(block: BodyBlock): boolean {
  if (!hasOnly(block, BLOCK_KEYS[block.type])) return false;
  if (block.type === "page_break" || block.type === "image") return true;
  if (block.type === "table" && !block.columns.every((column) => hasOnly(column, ["width", "align"]))) return false;
  const parts = block.type === "table" ? block.rows.flat() : block.type === "list" ? block.items : [{ content: block.content }];
  return parts.every((part) => hasOnly(part, ["content"]) && part.content.every(isKnownInline));
}

export function isDocEmpty(doc: PmNode): boolean {
  return doc.childCount === 1 && doc.firstChild?.type.name === "paragraph" && doc.firstChild.content.size === 0;
}

export function bodyToDoc(body: readonly BodyBlock[], design: Design | null = null): PmNode {
  const schema = documentSchema;
  const blocks: PmNode[] = [];
  for (const block of body) {
    if (!isKnownBlock(block)) blocks.push(schema.nodes.unknown_block.create({ block }));
    else if (block.type === "paragraph") blocks.push(schema.nodes.paragraph.create({ align: block.align }, inlineNodes(block.content)));
    else if (block.type === "heading") blocks.push(schema.nodes.heading.create({ level: block.level, align: block.align }, inlineNodes(block.content)));
    else if (block.type === "list") {
      for (const item of block.items) {
        blocks.push(schema.nodes.list_item.create({ style: block.style, align: block.align }, inlineNodes(item.content)));
      }
    } else if (block.type === "table") blocks.push(tableNode(block));
    else if (block.type === "image") blocks.push(schema.nodes.image.create({ image_id: block.image_id, width_mm: block.width_mm, align: block.align }));
    else blocks.push(schema.nodes.page_break.create());
  }
  if (blocks.length === 0) blocks.push(schema.nodes.paragraph.create());
  return schema.nodes.doc.create({ design }, blocks);
}

type BlockIndex = { node: PmNode; pos: number; path: string };

function walkBody(doc: PmNode): { body: BodyBlock[]; index: BlockIndex[] } {
  const body: BodyBlock[] = [];
  const index: BlockIndex[] = [];
  if (isDocEmpty(doc)) return { body, index };
  doc.forEach((node, pos) => {
    const name = node.type.name;
    if (name === "list_item") {
      const style = node.attrs.style as "numbered" | "bulleted";
      const last = body[body.length - 1];
      const previous = index[index.length - 1];
      const continues = last?.type === "list" && last.style === style && previous?.node.type.name === "list_item";
      if (continues && last.type === "list") {
        index.push({ node, pos, path: `body.${body.length - 1}.items.${last.items.length}` });
        last.items.push({ content: contentOf(node) });
      } else {
        index.push({ node, pos, path: `body.${body.length}.items.0` });
        body.push({ type: "list", style, align: node.attrs.align as Align, items: [{ content: contentOf(node) }] });
      }
      return;
    }
    index.push({ node, pos, path: `body.${body.length}` });
    if (name === "table") {
      const rows: TableBlock["rows"] = [];
      node.forEach((row, rowPos, r) => {
        rows.push([]);
        row.forEach((cell, cellPos, c) => {
          const text = cell.child(0);
          index.push({ node: text, pos: pos + rowPos + cellPos + 3, path: `body.${body.length}.rows.${r}.${c}` });
          rows[r].push({ content: contentOf(text) });
        });
      });
      body.push({ type: "table", look: node.attrs.look as TableLook, header_row: node.attrs.header_row as boolean, columns: node.attrs.columns as TableColumn[], rows });
      return;
    }
    if (name === "paragraph") body.push({ type: "paragraph", align: node.attrs.align as Align, content: contentOf(node) });
    else if (name === "heading") body.push({ type: "heading", level: node.attrs.level as 1 | 2, align: node.attrs.align as Align, content: contentOf(node) });
    else if (name === "unknown_block") body.push(node.attrs.block as BodyBlock);
    else if (name === "image") body.push({ type: "image", ...(node.attrs as Omit<ImageBlock, "type">) });
    else body.push({ type: "page_break" });
  });
  return { body, index };
}

export function docToBody(doc: PmNode): BodyBlock[] {
  return walkBody(doc).body;
}

export function bodyPositions(doc: PmNode): number[] {
  const positions: number[] = [];
  for (const { path, pos } of walkBody(doc).index) if (/^body\.\d+(\.items\.0)?$/.test(path)) positions.push(pos);
  return positions;
}

export type PathTarget = { from: number; to: number; kind: "block" | "text" | "chip" | "other" };

export function pathToRange(doc: PmNode, path: string, offset?: number): PathTarget | null {
  const { index } = walkBody(doc);
  const match = /^(body\.\d+(?:\.items\.\d+|\.rows\.\d+\.\d+)?)(?:\.content\.(\d+)|\.image_id|\.width_mm)?$/.exec(path);
  if (!match) return null;
  const [, blockPath, contentIndex] = match;
  const listBlock = /^body\.\d+$/.test(blockPath) ? index.find((entry) => entry.path === `${blockPath}.items.0`) : undefined;
  const entry = index.find((each) => each.path === blockPath) ?? listBlock;
  if (!entry) return null;
  if (contentIndex === undefined) return { from: entry.pos, to: entry.pos + entry.node.nodeSize, kind: "block" };
  let position = entry.pos + 1;
  let at = 0;
  let found: PathTarget | null = null;
  entry.node.forEach((child) => {
    if (found) return;
    if (child.isText && child.text === "") return;
    if (at === Number(contentIndex)) {
      if (child.isText) {
        const text = child.text ?? "";
        if (offset !== undefined) {
          const start = position + scalarToUnits(text, offset);
          const char = [...text][offset] ?? "";
          found = { from: start, to: start + char.length, kind: "text" };
        } else found = { from: position, to: position + child.nodeSize, kind: "text" };
      } else {
        found = { from: position, to: position + child.nodeSize, kind: child.isAtom && child.type.name !== "hard_break" ? "chip" : "other" };
      }
    }
    at += 1;
    position += child.nodeSize;
  });
  return found;
}

export type DocCounts = { chars: number; chips: number; blocks: number };

export function countDoc(doc: PmNode): DocCounts {
  const design = doc.attrs.design as Design | null;
  let chars = [design?.header?.title, design?.header?.subtitle, design?.footer?.text].reduce((sum, text) => sum + scalarLength(text ?? ""), 0);
  let chips = 0;
  if (isDocEmpty(doc)) return { chars, chips: 0, blocks: 0 };
  doc.descendants((node) => {
    if (node.isText) chars += scalarLength(node.text ?? "");
    else if (node.type.name === "hard_break") chars += 1;
    else if (node.type.name === "variable" || node.type.name === "free_field") {
      chars += 1;
      chips += 1;
    }
    return true;
  });
  return { chars, chips, blocks: doc.childCount };
}

export type ChipRef = { pos: number; type: "variable" | "free_field"; value: string };

export function chipsOf(doc: PmNode): ChipRef[] {
  const result: ChipRef[] = [];
  doc.descendants((node, pos) => {
    if (node.type.name === "variable") result.push({ pos, type: "variable", value: node.attrs.key as string });
    if (node.type.name === "free_field") result.push({ pos, type: "free_field", value: node.attrs.id as string });
    return true;
  });
  return result;
}

export function plainToDoc(inlines: readonly PlainInline[]): PmNode {
  const schema = lineSchema;
  const nodes: PmNode[] = [];
  for (const inline of inlines) {
    if (inline.type === "text") {
      if (inline.text !== "") nodes.push(schema.text(inline.text));
    } else if (inline.type === "variable") nodes.push(schema.nodes.variable.create({ key: inline.key }));
    else nodes.push(schema.nodes.free_field.create({ id: inline.id }));
  }
  return schema.nodes.doc.create(null, schema.nodes.line.create(null, nodes));
}

export function docToPlain(doc: PmNode): PlainInline[] {
  const result: PlainInline[] = [];
  doc.descendants((node) => {
    if (node.isText && node.text) result.push({ type: "text", text: node.text });
    else if (node.type.name === "variable") result.push({ type: "variable", key: node.attrs.key as string });
    else if (node.type.name === "free_field") result.push({ type: "free_field", id: node.attrs.id as string });
    return true;
  });
  return result;
}

export function plainTextLength(inlines: readonly PlainInline[]): number {
  return inlines.reduce((sum, inline) => sum + (inline.type === "text" ? scalarLength(inline.text) : 0), 0);
}

export function plainChipCount(inlines: readonly PlainInline[]): number {
  return inlines.filter((inline) => inline.type !== "text").length;
}
