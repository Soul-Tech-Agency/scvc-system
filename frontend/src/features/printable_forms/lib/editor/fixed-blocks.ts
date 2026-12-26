import { closeHistory, isHistoryTransaction } from "prosemirror-history";
import type { Node as PmNode, Slice } from "prosemirror-model";
import { NodeSelection, Selection, TextSelection, type Command, type EditorState, type Transaction } from "prosemirror-state";

import type { ImageBlock } from "../../api/types";
import { IMAGE_WIDTH } from "../design";
import { afterSelection, sizeBeside } from "./commands";
import { isDocEmpty } from "./convert";
import { documentSchema as schema } from "./schema";

const REMOVAL = "fixed-block-removal";
const FIXED = [schema.nodes.unknown_block, schema.nodes.image, schema.nodes.page_break];

function unknownBlocks(doc: PmNode): unknown[] {
  return doc.children.filter((node) => node.type === schema.nodes.unknown_block).map((node) => node.attrs.block as unknown);
}

export function dropsUnknownBlock(before: PmNode, tr: Transaction): boolean {
  if (!tr.docChanged || tr.getMeta(REMOVAL) || isHistoryTransaction(tr)) return false;
  const kept = new Set(unknownBlocks(tr.doc));
  return unknownBlocks(before).some((block) => !kept.has(block));
}

function selectedBlock({ selection }: EditorState): NodeSelection | null {
  return selection instanceof NodeSelection && FIXED.includes(selection.node.type) ? selection : null;
}

export function dropsSelectedBlock(before: EditorState, tr: Transaction): boolean {
  const selection = selectedBlock(before);
  if (!selection || !tr.docChanged || tr.getMeta(REMOVAL) || isHistoryTransaction(tr)) return false;
  if (selection.node.type === schema.nodes.page_break && tr.getMeta("uiEvent") === "cut") return false;
  return tr.mapping.mapResult(selection.from).deletedAfter && !tr.doc.children.includes(selection.node);
}

export function pastesSameBreak(state: EditorState, { content }: Slice): boolean {
  return selectedBlock(state)?.node.type === schema.nodes.page_break && content.childCount === 1 && content.firstChild?.type === schema.nodes.page_break;
}

export const startAfterBlock: Command = (state, dispatch) => {
  const selection = selectedBlock(state);
  if (!selection) return false;
  const { to } = selection;
  const next = state.doc.nodeAt(to);
  const tr = state.tr;
  if (next?.type !== schema.nodes.paragraph || next.content.size > 0) tr.insert(to, schema.nodes.paragraph.create());
  dispatch?.(tr.setSelection(TextSelection.create(tr.doc, to + 1)).scrollIntoView());
  return true;
};

export function eraseBeside(step: -1 | 1): Command {
  return (state, dispatch) => {
    const selected = selectedBlock(state);
    if (selected) return selected.node.type !== schema.nodes.unknown_block && removeSelectedBlock(state, dispatch);
    const { $from, empty } = state.selection;
    const { size } = $from.parent.content;
    if (!empty || $from.depth !== 1 || size === 0 || $from.parentOffset !== (step < 0 ? 0 : size)) return false;
    const pos = step < 0 ? $from.before() : $from.after();
    const image = step < 0 ? state.doc.resolve(pos).nodeBefore : state.doc.nodeAt(pos);
    if (image?.type !== schema.nodes.image) return false;
    dispatch?.(state.tr.setSelection(NodeSelection.create(state.doc, step < 0 ? pos - image.nodeSize : pos)).scrollIntoView());
    return true;
  };
}

export function moveSelectedBlock(step: -1 | 1): Command {
  return (state, dispatch) => {
    const selection = selectedBlock(state);
    const beside = selection && sizeBeside(state.doc, selection.$from.index(0), step);
    if (!selection || beside === null) return false;
    const { from, to, node } = selection;
    const target = from + step * beside;
    const tr = state.tr.delete(from, to).insert(target, node);
    dispatch?.(tr.setSelection(NodeSelection.create(tr.doc, target)).scrollIntoView());
    return true;
  };
}

export const removeSelectedBlock: Command = (state, dispatch) => {
  const selection = selectedBlock(state);
  if (!selection) return false;
  const { from, to } = selection;
  const tr = state.doc.childCount === 1 ? state.tr.replaceWith(from, to, schema.nodes.paragraph.create()) : state.tr.delete(from, to);
  dispatch?.(closeHistory(tr).setMeta(REMOVAL, true).setSelection(Selection.near(tr.doc.resolve(from))).scrollIntoView());
  return true;
};

export type ImageAt = Omit<ImageBlock, "type"> & { pos: number; index: number };

export function imageAt(state: EditorState): ImageAt | null {
  const selection = selectedBlock(state);
  if (selection?.node.type !== schema.nodes.image) return null;
  return { ...(selection.node.attrs as Omit<ImageBlock, "type">), pos: selection.from, index: selection.$from.index(0) };
}

export function imageIds(doc: PmNode): string[] {
  return doc.children.filter((node) => node.type === schema.nodes.image).map((node) => node.attrs.image_id as string);
}

export function insertImage(imageId: string): Command {
  return (state, dispatch) => {
    if (!dispatch) return true;
    const pos = isDocEmpty(state.doc) ? 0 : afterSelection(state);
    const node = schema.nodes.image.create({ image_id: imageId, width_mm: IMAGE_WIDTH.default, align: "center" });
    const tr = state.tr.insert(pos, node);
    const end = pos + node.nodeSize;
    if (end === tr.doc.content.size) tr.insert(end, schema.nodes.paragraph.create());
    dispatch(tr.setSelection(NodeSelection.create(tr.doc, pos)).scrollIntoView());
    return true;
  };
}

export function setImage(change: Partial<Omit<ImageBlock, "type">>): Command {
  return (state, dispatch) => {
    const image = imageAt(state);
    if (!image) return false;
    const tr = state.tr;
    for (const [name, value] of Object.entries(change)) tr.setNodeAttribute(image.pos, name, value);
    dispatch?.(tr.setSelection(NodeSelection.create(tr.doc, image.pos)));
    return true;
  };
}
