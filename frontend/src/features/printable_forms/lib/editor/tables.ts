import { Fragment, Slice, type Node as PmNode } from "prosemirror-model";
import { Plugin, Selection, TextSelection, type Command, type EditorState, type Transaction } from "prosemirror-state";
import {
  CellSelection,
  TableMap,
  addColumn as addColumnTo,
  addRow as addRowTo,
  goToNextCell,
  isInTable,
  removeColumn as removeColumnFrom,
  removeRow as removeRowFrom,
  selectedRect,
} from "prosemirror-tables";

import type { StylePreset, TableColumn, TableLimits, TableLook } from "../../api/types";
import { afterSelection, sizeBeside } from "./commands";
import { isDocEmpty, tableNode } from "./convert";
import { isBlank } from "./page-look";
import { documentSchema as schema } from "./schema";

export const PRESET_TABLE_LOOKS: Record<StylePreset, TableLook> = { classico: "lines", moderno: "bands", campo: "bands", formal: "grid" };

const NEW_COLUMN: TableColumn = { width: 1, align: "left" };

export type TableAt = { node: PmNode; pos: number; row: number; column: number; look: TableLook; headerRow: boolean; columns: TableColumn[] };

export function tableAt(state: EditorState): TableAt | null {
  if (state.schema !== schema || !isInTable(state)) return null;
  const { table, tableStart, top, left } = selectedRect(state);
  return {
    node: table,
    pos: tableStart - 1,
    row: top,
    column: left,
    look: table.attrs.look as TableLook,
    headerRow: table.attrs.header_row as boolean,
    columns: table.attrs.columns as TableColumn[],
  };
}

export function tablesOf(doc: PmNode): { node: PmNode; pos: number }[] {
  const tables: { node: PmNode; pos: number }[] = [];
  doc.forEach((node, pos) => {
    if (node.type === schema.nodes.table) tables.push({ node, pos });
  });
  return tables;
}

function cellsIn(table: PmNode): number {
  return table.children.reduce((sum, row) => sum + row.childCount, 0);
}

export function cellCount(doc: PmNode, replaced: { from: number; to: number } | null = null): number {
  return tablesOf(doc).reduce((sum, { node, pos }) => (replaced && replaced.from <= pos && pos + node.nodeSize <= replaced.to ? sum : sum + cellsIn(node)), 0);
}

export const TABLE_LIMIT_TEXTS = {
  columns: (n: number) => `A tabela pode ter no máximo ${n} colunas.`,
  rows: (n: number) => `A tabela pode ter no máximo ${n} linhas.`,
  cells: (n: number) => `A tabela pode ter no máximo ${n} células.`,
  document: (n: number) => `O documento pode ter no máximo ${n} células de tabela.`,
};

export function sizeProblem(columns: number, rows: number, otherCells: number, limits: TableLimits): string | null {
  if (columns > limits.table_columns) return TABLE_LIMIT_TEXTS.columns(limits.table_columns);
  if (rows > limits.table_rows) return TABLE_LIMIT_TEXTS.rows(limits.table_rows);
  if (columns * rows > limits.table_cells) return TABLE_LIMIT_TEXTS.cells(limits.table_cells);
  if (otherCells + columns * rows > limits.document_cells) return TABLE_LIMIT_TEXTS.document(limits.document_cells);
  return null;
}

export function addProblems(doc: PmNode, table: TableAt, limits: TableLimits): { row: string | null; column: string | null } {
  const rows = table.node.childCount;
  const columns = table.columns.length;
  const others = cellCount(doc) - cellsIn(table.node);
  return { row: sizeProblem(columns, rows + 1, others, limits), column: sizeProblem(columns + 1, rows, others, limits) };
}

export function emptyTable(columns: number, rows: number, headerRow: boolean, look: TableLook): PmNode {
  return tableNode({
    look,
    header_row: headerRow,
    columns: Array.from({ length: columns }, () => NEW_COLUMN),
    rows: Array.from({ length: rows }, () => Array.from({ length: columns }, () => ({ content: [] }))),
  });
}

export function insertTable(table: PmNode, atStart = false): Command {
  return (state, dispatch) => {
    if (!dispatch) return true;
    const pos = atStart || isDocEmpty(state.doc) ? 0 : afterSelection(state);
    const tr = state.tr.insert(pos, table);
    const end = pos + table.nodeSize;
    if (end === tr.doc.content.size) tr.insert(end, schema.nodes.paragraph.create());
    dispatch(tr.setSelection(Selection.near(tr.doc.resolve(pos + 1))).scrollIntoView());
    return true;
  };
}

type Rect = ReturnType<typeof selectedRect>;

function atCell(tr: Transaction, { tableStart }: Rect, row: number, column: number): Transaction {
  const table = tr.doc.nodeAt(tableStart - 1);
  if (!table) return tr;
  const map = TableMap.get(table);
  const cell = map.map[Math.min(row, map.height - 1) * map.width + Math.min(column, map.width - 1)];
  return tr.setSelection(Selection.near(tr.doc.resolve(tableStart + cell + 1))).scrollIntoView();
}

function inTable(change: (state: EditorState, rect: Rect) => Transaction | null): Command {
  return (state, dispatch) => {
    if (!isInTable(state)) return false;
    const tr = change(state, selectedRect(state));
    if (!tr) return false;
    dispatch?.(tr);
    return true;
  };
}

export const addRow = inTable((state, rect) => atCell(addRowTo(state.tr, rect, rect.bottom), rect, rect.bottom, rect.left));

export const addColumn = inTable((state, rect) => {
  const columns = rect.table.attrs.columns as TableColumn[];
  const tr = addColumnTo(state.tr, rect, rect.right);
  tr.setNodeAttribute(rect.tableStart - 1, "columns", [...columns.slice(0, rect.right), NEW_COLUMN, ...columns.slice(rect.right)]);
  return atCell(tr, rect, rect.top, rect.right);
});

export const removeRow = inTable((state, rect) => {
  if (rect.map.height === 1) return null;
  const tr = state.tr;
  removeRowFrom(tr, rect, rect.top);
  return atCell(tr, rect, rect.top, rect.left);
});

export const removeColumn = inTable((state, rect) => {
  if (rect.map.width === 1) return null;
  const tr = state.tr;
  removeColumnFrom(tr, rect, rect.left);
  const columns = (rect.table.attrs.columns as TableColumn[]).filter((_, index) => index !== rect.left);
  tr.setNodeAttribute(rect.tableStart - 1, "columns", columns);
  return atCell(tr, rect, rect.top, rect.left);
});

export const removeTable = inTable((state, { table, tableStart }) => {
  const pos = tableStart - 1;
  const end = pos + table.nodeSize;
  const tr = state.doc.childCount === 1 ? state.tr.replaceWith(pos, end, schema.nodes.paragraph.create()) : state.tr.delete(pos, end);
  return tr.setSelection(Selection.near(tr.doc.resolve(pos))).scrollIntoView();
});

export function moveTable(step: -1 | 1): Command {
  return inTable((state, { table, tableStart }) => {
    const pos = tableStart - 1;
    const beside = sizeBeside(state.doc, state.doc.resolve(pos).index(0), step);
    if (beside === null) return null;
    const target = pos + step * beside;
    const tr = state.tr.delete(pos, pos + table.nodeSize).insert(target, table);
    const shift = target - pos;
    const { selection } = state;
    if (selection instanceof CellSelection) tr.setSelection(CellSelection.create(tr.doc, selection.$anchorCell.pos + shift, selection.$headCell.pos + shift));
    else tr.setSelection(TextSelection.create(tr.doc, selection.anchor + shift, selection.head + shift));
    return tr.scrollIntoView();
  });
}

export function setTable(attrs: { look?: TableLook; header_row?: boolean }): Command {
  return inTable((state, { tableStart }) => {
    const tr = state.tr;
    for (const [name, value] of Object.entries(attrs)) tr.setNodeAttribute(tableStart - 1, name, value);
    return tr;
  });
}

export function setColumn(column: number, change: Partial<TableColumn>): Command {
  return inTable((state, { table, tableStart }) => {
    const columns = (table.attrs.columns as TableColumn[]).map((each, index) => (index === column ? { ...each, ...change } : each));
    return state.tr.setNodeAttribute(tableStart - 1, "columns", columns);
  });
}

function leaveTable(step: -1 | 1): Command {
  return inTable((state, { table, tableStart }) => {
    const pos = step < 0 ? tableStart - 1 : tableStart - 1 + table.nodeSize;
    const $pos = state.doc.resolve(pos);
    const tr = state.tr;
    const missing = !(step < 0 ? $pos.nodeBefore : $pos.nodeAfter);
    if (missing) tr.insert(pos, schema.nodes.paragraph.create());
    return tr.setSelection(Selection.near(tr.doc.resolve(missing && step < 0 ? pos + 1 : pos), step)).scrollIntoView();
  });
}

export function tabCommand(step: -1 | 1): Command {
  return (state, dispatch) => goToNextCell(step)(state, dispatch) || leaveTable(step)(state, dispatch);
}

function inlineOfSlice(slice: Slice): PmNode[] {
  const lines: PmNode[][] = [];
  slice.content.descendants((node) => {
    if (!node.isTextblock) return true;
    if (node.content.size > 0) lines.push([...node.children]);
    return false;
  });
  return lines.flatMap((line, index) => (index === 0 ? line : [schema.nodes.hard_break.create(), ...line]));
}

function pasteText(slice: Slice): Command {
  return (state, dispatch) => {
    const content = Fragment.from(inlineOfSlice(slice));
    if (content.size === 0) return true;
    const tr = state.tr;
    if (state.selection instanceof CellSelection) {
      const { $anchorCell } = state.selection;
      tr.setSelection(TextSelection.create(tr.doc, $anchorCell.pos + 2, $anchorCell.pos + ($anchorCell.nodeAfter?.nodeSize ?? 4) - 2));
    }
    dispatch?.(tr.replaceSelection(new Slice(content, 0, 0)).scrollIntoView());
    return true;
  };
}

function pasteCells(pasted: PmNode): Command {
  return inTable((state, { map, top, left, table, tableStart }) => {
    const tr = state.tr;
    for (let row = Math.min(pasted.childCount, map.height - top) - 1; row >= 0; row -= 1) {
      for (let column = Math.min(pasted.child(row).childCount, map.width - left) - 1; column >= 0; column -= 1) {
        const cell = map.map[(top + row) * map.width + left + column];
        const start = tableStart + cell + 2;
        const size = table.nodeAt(cell)?.child(0).content.size ?? 0;
        tr.replaceWith(start, start + size, pasted.child(row).child(column).child(0).content);
      }
    }
    return tr.scrollIntoView();
  });
}

export function pasteInTable(state: EditorState, slice: Slice): { command: Command; dropped: boolean; over: boolean } {
  const blocks = slice.content.content.filter((node) => !node.isTextblock || !isBlank(node));
  const only = blocks.length === 1 ? blocks[0] : null;
  if (only?.type !== schema.nodes.table) return { command: pasteText(slice), dropped: blocks.some((node) => node.type === schema.nodes.image), over: false };
  const { map, top, left } = selectedRect(state);
  return { command: pasteCells(only), dropped: false, over: top + only.childCount > map.height || left + only.child(0).childCount > map.width };
}

export function columnsPlugin(): Plugin {
  return new Plugin({
    appendTransaction(transactions, _, state) {
      if (!transactions.some((tr) => tr.docChanged)) return null;
      const tr = state.tr;
      for (const { node, pos } of tablesOf(state.doc)) {
        const columns = node.attrs.columns as TableColumn[];
        const { width } = TableMap.get(node);
        if (columns.length !== width) tr.setNodeAttribute(pos, "columns", Array.from({ length: width }, (_, index) => columns[index] ?? NEW_COLUMN));
      }
      return tr.docChanged ? tr : null;
    },
  });
}
