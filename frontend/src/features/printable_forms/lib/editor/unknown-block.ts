import { closeHistory, isHistoryTransaction } from "prosemirror-history";
import type { Node as PmNode } from "prosemirror-model";
import { NodeSelection, Selection, type Command, type EditorState, type Transaction } from "prosemirror-state";

import { sizeBeside } from "./commands";
import { documentSchema as schema } from "./schema";

const REMOVAL = "unknown-block-removal";

function unknownBlocks(doc: PmNode): unknown[] {
  return doc.children.filter((node) => node.type === schema.nodes.unknown_block).map((node) => node.attrs.block as unknown);
}

export function dropsUnknownBlock(before: PmNode, tr: Transaction): boolean {
  if (!tr.docChanged || tr.getMeta(REMOVAL) || isHistoryTransaction(tr)) return false;
  const kept = new Set(unknownBlocks(tr.doc));
  return unknownBlocks(before).some((block) => !kept.has(block));
}

function selectedUnknown({ selection }: EditorState): NodeSelection | null {
  return selection instanceof NodeSelection && selection.node.type === schema.nodes.unknown_block ? selection : null;
}

export function moveUnknownBlock(step: -1 | 1): Command {
  return (state, dispatch) => {
    const selection = selectedUnknown(state);
    const beside = selection && sizeBeside(state.doc, selection.$from.index(0), step);
    if (!selection || beside === null) return false;
    const { from, to, node } = selection;
    const target = from + step * beside;
    const tr = state.tr.delete(from, to).insert(target, node);
    dispatch?.(tr.setSelection(NodeSelection.create(tr.doc, target)).scrollIntoView());
    return true;
  };
}

export const removeUnknownBlock: Command = (state, dispatch) => {
  const selection = selectedUnknown(state);
  if (!selection) return false;
  const { from, to } = selection;
  const tr = state.doc.childCount === 1 ? state.tr.replaceWith(from, to, schema.nodes.paragraph.create()) : state.tr.delete(from, to);
  dispatch?.(closeHistory(tr).setMeta(REMOVAL, true).setSelection(Selection.near(tr.doc.resolve(from))).scrollIntoView());
  return true;
};
