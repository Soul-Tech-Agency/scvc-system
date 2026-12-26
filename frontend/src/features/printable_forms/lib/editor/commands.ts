import { chainCommands, createParagraphNear, setBlockType, splitBlockAs, toggleMark } from "prosemirror-commands";
import type { MarkType, Node as PmNode } from "prosemirror-model";
import { NodeSelection, TextSelection, type Command, type EditorState } from "prosemirror-state";
import { isInTable } from "prosemirror-tables";

import type { Align, Mark } from "../../api/types";
import { PARAGRAPH_ALIGN, TITLE_ALIGN, documentSchema as schema } from "./schema";

export type Style = "paragraph" | "heading1" | "heading2";
export type ListStyle = "numbered" | "bulleted";

type BlockAt = { node: PmNode; pos: number };

export function selectedBlocks(state: EditorState): BlockAt[] {
  const { from, to } = state.selection;
  const blocks: BlockAt[] = [];
  state.doc.nodesBetween(from, to, (node, pos) => {
    if (node.isBlock && node.type !== schema.nodes.doc) {
      blocks.push({ node, pos });
      return false;
    }
    return true;
  });
  if (blocks.length === 0) {
    const $from = state.selection.$from;
    if ($from.depth >= 1) blocks.push({ node: $from.node(1), pos: $from.before(1) });
  }
  return blocks;
}

function textBlocks(state: EditorState): BlockAt[] {
  return selectedBlocks(state).filter((block) => block.node.isTextblock);
}

export function styleOf(node: PmNode): Style | null {
  if (node.type === schema.nodes.heading) return node.attrs.level === 1 ? "heading1" : "heading2";
  if (node.isTextblock) return "paragraph";
  return null;
}

function defaultAlign(style: Style): Align | null {
  if (style === "paragraph") return PARAGRAPH_ALIGN;
  if (style === "heading1") return TITLE_ALIGN;
  return null;
}

export function setStyle(style: Style): Command {
  return (state, dispatch) => {
    const blocks = textBlocks(state);
    if (blocks.length === 0) return false;
    if (dispatch) {
      const tr = state.tr;
      for (const { node, pos } of blocks) {
        const oldDefault = defaultAlign(styleOf(node) ?? "paragraph");
        const newDefault = defaultAlign(style);
        const current = node.attrs.align as Align;
        const align = oldDefault !== null && current === oldDefault && newDefault !== null ? newDefault : current;
        if (style === "paragraph") tr.setNodeMarkup(pos, schema.nodes.paragraph, { align });
        else tr.setNodeMarkup(pos, schema.nodes.heading, { level: style === "heading1" ? 1 : 2, align });
      }
      dispatch(tr.scrollIntoView());
    }
    return true;
  };
}

export function listRun(doc: PmNode, at: BlockAt): BlockAt[] {
  if (at.node.type !== schema.nodes.list_item) return [at];
  const all: BlockAt[] = [];
  doc.forEach((node, pos) => all.push({ node, pos }));
  const index = all.findIndex((entry) => entry.pos === at.pos);
  const same = (entry: BlockAt | undefined) =>
    entry !== undefined && entry.node.type === schema.nodes.list_item && entry.node.attrs.style === at.node.attrs.style;
  let start = index;
  while (same(all[start - 1])) start -= 1;
  let end = index;
  while (same(all[end + 1])) end += 1;
  return all.slice(start, end + 1);
}

export function sizeBeside(doc: PmNode, index: number, step: -1 | 1): number | null {
  const node = doc.maybeChild(index + step);
  if (!node) return null;
  let pos = 0;
  for (let each = 0; each < index + step; each += 1) pos += doc.child(each).nodeSize;
  return listRun(doc, { node, pos }).reduce((sum, entry) => sum + entry.node.nodeSize, 0);
}

export function afterSelection({ selection: { $to, to } }: EditorState): number {
  return $to.depth > 0 ? $to.after(1) : to;
}

export function setAlign(align: Align): Command {
  return (state, dispatch) => {
    const blocks = textBlocks(state);
    if (blocks.length === 0) return false;
    if (dispatch) {
      const tr = state.tr;
      const touched = new Map<number, PmNode>();
      for (const block of blocks) for (const entry of listRun(state.doc, block)) touched.set(entry.pos, entry.node);
      for (const [pos, node] of touched) tr.setNodeMarkup(pos, undefined, { ...node.attrs, align });
      dispatch(tr);
    }
    return true;
  };
}

export function activeList(state: EditorState): ListStyle | null {
  const blocks = textBlocks(state);
  const [first] = blocks;
  if (!first || first.node.type !== schema.nodes.list_item) return null;
  const style = first.node.attrs.style as ListStyle;
  return blocks.every((block) => block.node.type === schema.nodes.list_item && block.node.attrs.style === style) ? style : null;
}

export function toggleList(style: ListStyle): Command {
  return (state, dispatch) => {
    const blocks = textBlocks(state);
    if (blocks.length === 0) return false;
    const off = activeList(state) === style;
    if (dispatch) {
      const tr = state.tr;
      for (const { node, pos } of blocks) {
        const align = node.attrs.align as Align;
        if (off) tr.setNodeMarkup(pos, schema.nodes.paragraph, { align });
        else tr.setNodeMarkup(pos, schema.nodes.list_item, { style, align });
      }
      dispatch(tr);
    }
    return true;
  };
}

export const insertPageBreak: Command = (state, dispatch) => {
  const after = afterSelection(state);
  if (dispatch) {
    const tr = state.tr;
    tr.insert(after, schema.nodes.page_break.create());
    const next = tr.doc.nodeAt(after + 1);
    if (!next || !next.isTextblock) tr.insert(after + 1, schema.nodes.paragraph.create());
    tr.setSelection(TextSelection.create(tr.doc, after + 2));
    dispatch(tr.scrollIntoView());
  }
  return true;
};

const splitByRules = splitBlockAs((node) =>
  node.type === schema.nodes.heading
    ? { type: schema.nodes.paragraph, attrs: { align: PARAGRAPH_ALIGN } }
    : { type: node.type, attrs: node.attrs },
);

const leaveEmptyItem: Command = (state, dispatch) => {
  const { $from, empty } = state.selection;
  const parent = $from.parent;
  if (!empty || parent.type !== schema.nodes.list_item || parent.content.size > 0) return false;
  return setBlockType(schema.nodes.paragraph, { align: parent.attrs.align as Align })(state, dispatch);
};


export const lineBreakCommand: Command = (state, dispatch) => {
  if (state.selection instanceof NodeSelection && state.selection.node.isBlock) return false;
  if (dispatch) dispatch(state.tr.replaceSelectionWith(schema.nodes.hard_break.create()).scrollIntoView());
  return true;
};

const breakInCell: Command = (state, dispatch) => isInTable(state) && lineBreakCommand(state, dispatch);

export const enterCommand: Command = chainCommands(breakInCell, leaveEmptyItem, splitByRules, createParagraphNear);

export function markCommand(mark: Mark): Command {
  return toggleMark(schema.marks[mark]);
}

function markIn(state: EditorState, type: MarkType): boolean {
  const { from, to, empty, $from } = state.selection;
  if (empty) return type.isInSet(state.storedMarks ?? $from.marks()) !== undefined;
  let seen = false;
  let all = true;
  state.doc.nodesBetween(from, to, (node) => {
    if (node.isInline && node.type !== schema.nodes.hard_break) {
      seen = true;
      if (!type.isInSet(node.marks)) all = false;
    }
    return true;
  });
  return seen && all;
}

export type ToolbarState = {
  marks: Mark[];
  style: Style | null;
  align: Align | null;
  list: ListStyle | null;
  inTable: boolean;
};

export function toolbarState(state: EditorState): ToolbarState {
  const marks = (["bold", "italic", "underline"] as const).filter((mark) => markIn(state, schema.marks[mark]));
  const blocks = textBlocks(state);
  const styles = blocks.map((block) => styleOf(block.node));
  const aligns = blocks.map((block) => block.node.attrs.align as Align);
  return {
    marks,
    style: styles.length > 0 && styles.every((style) => style === styles[0]) ? styles[0] : null,
    align: aligns.length > 0 && aligns.every((align) => align === aligns[0]) ? aligns[0] : null,
    list: activeList(state),
    inTable: isInTable(state),
  };
}
