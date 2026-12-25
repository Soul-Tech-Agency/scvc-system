"use client";

import { baseKeymap } from "prosemirror-commands";
import { history, redo, undo } from "prosemirror-history";
import { keymap } from "prosemirror-keymap";
import type { Node as PmNode } from "prosemirror-model";
import { EditorState, NodeSelection, Plugin, PluginKey, TextSelection } from "prosemirror-state";
import { Decoration, DecorationSet, EditorView, type NodeView } from "prosemirror-view";
import { useEffect, useImperativeHandle, useRef, type Ref } from "react";

import { cn } from "@/lib/utils";

import type { FigureLeaf } from "../../api/types";
import {
  formulaSchema,
  leafOfNode,
  pieceNode,
  plainTextSerializer,
  toPieces,
} from "../../lib/formula-text/document";
import type { FigureInfo } from "../../lib/formula-text/figure-words";
import { findFigure, type NamedFigure } from "../../lib/formula-text/parse";
import { formulaPlainText } from "../../lib/formula-text/print";
import { FIGURE_WORDS } from "../../lib/formula-text/texts";
import { cleanText, isClosedName, nameIn, tokenize, type FormulaPiece, type Place } from "../../lib/formula-text/tokens";

export type FieldState = { doc: PmNode; cursor: number | null; selection: Place; figureAt: number | null };

export type FormulaFieldHandle = {
  focus: () => void;
  replace: (place: Place, piece: FormulaPiece | null) => void;
  changeFigure: (position: number, leaf: FigureLeaf) => void;
  goTo: (position: number) => void;
};

type FieldProps = {
  document: PmNode;
  disabled: boolean;
  infoOf: (leaf: FigureLeaf) => FigureInfo;
  figures: readonly NamedFigure[];
  error: Place | null;
  attributes: Record<string, string | undefined>;
  onState: (state: FieldState) => void;
  onKey: (key: string) => boolean;
  ref?: Ref<FormulaFieldHandle>;
};

const FIGURE_CLASS =
  "mx-px inline-block max-w-full rounded-sm border border-input bg-accent px-1.5 text-accent-foreground wrap-anywhere dark:bg-background [&.ProseMirror-selectednode]:ring-2 [&.ProseMirror-selectednode]:ring-ring";
const errorKey = new PluginKey<Place>("formula-error");

class FigureView implements NodeView {
  dom = document.createElement("span");

  constructor(
    private node: PmNode,
    private readonly infoOf: (leaf: FigureLeaf) => FigureInfo,
    private readonly views: Set<FigureView>,
    onSelect: () => void,
  ) {
    this.dom.contentEditable = "false";
    this.dom.setAttribute("role", "img");
    this.dom.addEventListener("click", onSelect);
    this.render();
    views.add(this);
  }

  render(): void {
    const leaf = leafOfNode(this.node);
    if (!leaf) return;
    const { text, problem } = this.infoOf(leaf);
    this.dom.className = cn(FIGURE_CLASS, problem && "border-dashed border-destructive");
    this.dom.dataset.problem = problem ?? "";
    this.dom.setAttribute("aria-label", text);
    this.dom.title = text.includes(FIGURE_WORDS.hidden) ? FIGURE_WORDS.hiddenHelp : "";
    this.dom.textContent = text;
  }

  update(node: PmNode): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.render();
    return true;
  }

  ignoreMutation(): boolean {
    return true;
  }

  destroy(): void {
    this.views.delete(this);
  }
}

function errorPlugin(): Plugin<Place> {
  return new Plugin<Place>({
    key: errorKey,
    state: {
      init: () => ({ start: 0, end: 0 }),
      apply: (transaction, value) => {
        const next = transaction.getMeta(errorKey) as Place | undefined;
        return next === undefined ? value : next;
      },
    },
    props: {
      decorations(state) {
        const place = errorKey.getState(state);
        if (!place || place.end <= place.start || place.end > state.doc.content.size) return null;
        return DecorationSet.create(state.doc, [
          Decoration.inline(place.start, place.end, {
            class: "bg-destructive/10 underline decoration-destructive decoration-wavy",
            "data-formula-error": "",
          }),
        ]);
      },
    },
  });
}

function namesToFigures(figures: () => readonly NamedFigure[]): Plugin {
  return new Plugin({
    appendTransaction(transactions, _, state) {
      if (!transactions.some((transaction) => transaction.docChanged)) return null;
      const transaction = state.tr;
      for (const token of tokenize(toPieces(state.doc)).reverse()) {
        const leaf = isClosedName(token) ? findFigure(nameIn(token), figures()) : null;
        if (leaf) transaction.replaceWith(token.start, token.end, pieceNode(leaf));
      }
      return transaction.docChanged ? transaction : null;
    },
  });
}

function stateOf({ doc, selection }: EditorState): FieldState {
  const cursor = selection instanceof TextSelection && selection.empty ? selection.head : null;
  const place = { start: selection.from, end: selection.to };
  if (selection instanceof NodeSelection) return { doc, cursor, selection: place, figureAt: selection.from };
  const isAfterFigure = cursor !== null && cursor > 0 && leafOfNode(selection.$head.nodeBefore) !== null;
  return { doc, cursor, selection: place, figureAt: isAfterFigure ? cursor - 1 : null };
}

export function FormulaField({ document: initial, error, ref, ...current }: FieldProps) {
  const errorStart = error?.start ?? 0;
  const errorEnd = error?.end ?? 0;
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView | null>(null);
  const views = useRef(new Set<FigureView>());
  const first = useRef(initial);
  const props = useRef(current);
  const copied = useRef<{ text: string; pieces: FormulaPiece[] } | null>(null);

  useEffect(() => {
    const { infoOf } = props.current;
    props.current = current;
    view.current?.setProps({});
    if (infoOf !== current.infoOf) for (const figure of views.current) figure.render();
  });

  useEffect(() => {
    if (!host.current) return;
    const nameOf = (leaf: FigureLeaf) => props.current.infoOf(leaf).text;
    const editor: EditorView = new EditorView(host.current, {
      state: EditorState.create({
        doc: first.current,
        selection: TextSelection.atEnd(first.current),
        plugins: [
          history(),
          keymap({ "Mod-z": undo, "Mod-y": redo, "Shift-Mod-z": redo }),
          keymap(baseKeymap),
          errorPlugin(),
          namesToFigures(() => props.current.figures),
        ],
      }),
      nodeViews: {
        figure: (node, nodeEditor, getPos) =>
          new FigureView(
            node,
            (leaf) => props.current.infoOf(leaf),
            views.current,
            () => {
              const position = getPos();
              if (position === undefined) return;
              nodeEditor.dispatch(nodeEditor.state.tr.setSelection(NodeSelection.create(nodeEditor.state.doc, position)));
            },
          ),
      },
      attributes: () => {
        const attributes: Record<string, string> = {
          class: "min-h-7 whitespace-pre-wrap break-words outline-none [&_.ProseMirror-separator]:inline!",
          tabindex: "0",
          autocapitalize: "off",
          autocorrect: "off",
          spellcheck: "false",
        };
        for (const [name, value] of Object.entries(props.current.attributes)) if (value) attributes[name] = value;
        return attributes;
      },
      editable: () => !props.current.disabled,
      handleKeyDown: (_, event) => props.current.onKey(event.key) || event.key === "Enter",
      handlePaste: (_, event) => {
        const text = cleanText(event.clipboardData?.getData("text/plain") ?? "");
        const { from, to } = editor.state.selection;
        const hasStart = editor.state.doc.textBetween(0, from, "", "x").trim() === "=";
        const [head, ...rest] = copied.current?.text === text ? copied.current.pieces : [text];
        const pasted = [hasStart && typeof head === "string" ? head.replace(/^\s*=\s*/, "") : head, ...rest]
          .filter((piece) => piece !== "")
          .map(pieceNode);
        if (pasted.length === 0) return true;
        const { tr } = editor.state;
        tr.replaceWith(from, to, pasted);
        const end = from + pasted.reduce((size, node) => size + node.nodeSize, 0);
        tr.setSelection(TextSelection.create(tr.doc, end));
        editor.dispatch(tr.setMeta("paste", true).scrollIntoView());
        return true;
      },
      handleDrop: () => true,
      clipboardSerializer: plainTextSerializer(nameOf),
      clipboardTextSerializer: (slice) => {
        const pieces = toPieces(slice.content);
        const text = formulaPlainText(pieces, nameOf);
        copied.current = { text: cleanText(text), pieces };
        return text;
      },
      dispatchTransaction: (transaction) => {
        const before = editor.state;
        editor.updateState(before.apply(transaction));
        if (before.doc !== editor.state.doc || !before.selection.eq(editor.state.selection)) {
          props.current.onState(stateOf(editor.state));
        }
      },
    });
    view.current = editor;
    return () => {
      editor.destroy();
      view.current = null;
    };
  }, []);

  useEffect(() => {
    const editor = view.current;
    editor?.dispatch(editor.state.tr.setMeta(errorKey, { start: errorStart, end: errorEnd }));
  }, [errorStart, errorEnd]);

  useImperativeHandle(ref, () => ({
    focus: () => view.current?.focus(),
    replace({ start, end }, piece) {
      const editor = view.current;
      if (!editor) return;
      const { tr } = editor.state;
      const node = piece ? pieceNode(piece) : null;
      if (node) tr.replaceWith(start, end, node);
      else if (end > start) tr.delete(start, end);
      tr.setSelection(TextSelection.create(tr.doc, start + (node?.nodeSize ?? 0)));
      editor.dispatch(tr.scrollIntoView());
    },
    changeFigure(position, leaf) {
      const editor = view.current;
      if (editor?.state.doc.nodeAt(position)?.type !== formulaSchema.nodes.figure) return;
      editor.dispatch(editor.state.tr.setNodeAttribute(position, "leaf", leaf));
    },
    goTo(position) {
      const editor = view.current;
      if (!editor) return;
      editor.dispatch(editor.state.tr.setSelection(TextSelection.create(editor.state.doc, position)).scrollIntoView());
      editor.focus();
    },
  }));

  return <div ref={host} />;
}
