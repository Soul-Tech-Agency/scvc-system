"use client";

import { baseKeymap } from "prosemirror-commands";
import { history, redo, redoDepth, undo, undoDepth } from "prosemirror-history";
import { keymap } from "prosemirror-keymap";
import type { Node as PmNode, Slice } from "prosemirror-model";
import { EditorState, NodeSelection, Plugin, PluginKey, Selection, TextSelection, type Command } from "prosemirror-state";
import { isInTable, tableEditing } from "prosemirror-tables";
import { Decoration, DecorationSet, EditorView, type NodeView } from "prosemirror-view";
import { useEffect, useImperativeHandle, useRef, type Ref } from "react";

import { buttonVariants } from "@/components/ui/button";
import { cn } from "@/lib/utils";

import type { TableLimits, TableLook } from "../../api/types";
import type { ChipCatalog, ChipInfo } from "../../lib/catalog";
import { enterCommand, lineBreakCommand, markCommand } from "../../lib/editor/commands";
import type { Design } from "../../lib/design";
import { dropsSelectedBlock, dropsUnknownBlock, eraseBeside, imageAt, moveSelectedBlock, pastesSameBreak, removeSelectedBlock, startAfterBlock, type ImageAt } from "../../lib/editor/fixed-blocks";
import { closingStart, pageStartText, sectionBoxes, type PageLook } from "../../lib/editor/page-look";
import { cleanPastedHtml, cleanSlice, cleanText } from "../../lib/editor/paste";
import { UNKNOWN_BLOCK_LABEL, documentSchema, lineSchema } from "../../lib/editor/schema";
import { cellCount, columnsPlugin, pasteInTable, tableAt, tablesOf, tabCommand } from "../../lib/editor/tables";

export type Highlight = { from: number; to: number } | null;

export type EditorSnapshot = { state: EditorState; canUndo: boolean; canRedo: boolean };

export type ProseEditorHandle = {
  focus: () => void;
  run: (command: Command, options?: { focus?: boolean; group?: string }) => boolean;
  insertChip: (type: "variable" | "free_field", value: string, triggerPos?: number | null) => void;
  select: (from: number, to: number) => void;
  selectedImage: () => ImageAt | null;
  setDesign: (design: Design | null, options?: { group?: string; tableLook?: TableLook }) => void;
  setDoc: (doc: PmNode) => void;
  getDoc: () => PmNode | null;
  undo: () => void;
  redo: () => void;
};

export const UNKNOWN_BLOCK_TEXTS = { moveUp: "Mover para cima", moveDown: "Mover para baixo", remove: "Remover trecho" };

export const IMAGE_TEXTS = {
  heading: "Imagem",
  missing: "Imagem não encontrada. Envie a imagem de novo.",
  replace: "Trocar imagem",
  remove: "Remover imagem do documento",
  selected: "Imagem selecionada.",
};

export type EditorImage = { name: string | null; blob: Blob | null; missing: boolean; failed: boolean; message: string | null };
export type EditorImages = Readonly<Record<string, EditorImage | undefined>>;

const NO_IMAGES: EditorImages = {};

export type PasteNotice = { dropped: boolean; over: boolean };

export type ProseEditorProps = {
  variant: "document" | "line";
  initialDoc: PmNode;
  chips: ChipCatalog;
  onChange: (doc: PmNode) => void;
  onSnapshot?: (snapshot: EditorSnapshot) => void;
  onTrigger?: (pos: number) => void;
  onPasteNotice?: (notice: PasteNotice) => void;
  onCard?: () => void;
  onUnknownBlock?: (event: "kept" | "removed") => void;
  images?: EditorImages;
  onImage?: (action: "replace" | "remove" | "kept") => void;
  tables?: { limits: TableLimits; look: TableLook } | null;
  onToolbar?: () => void;
  onAnnounce?: (text: string) => void;
  highlight?: Highlight;
  page?: PageLook | null;
  onLeave?: (edge: "start" | "end") => void;
  readOnly?: boolean;
  id?: string;
  ariaLabel: string;
  ariaDescribedBy?: string;
  ariaInvalid?: boolean;
  className?: string;
  ref?: Ref<ProseEditorHandle>;
};

const SVG_NS = "http://www.w3.org/2000/svg";
const WARNING_PATHS = ["m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3", "M12 9v4", "M12 17h.01"];

function warningIcon(): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("fill", "none");
  svg.setAttribute("stroke", "currentColor");
  svg.setAttribute("stroke-width", "2");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", "mr-0.5 inline size-3 align-[-1px] text-destructive");
  for (const d of WARNING_PATHS) {
    const path = document.createElementNS(SVG_NS, "path");
    path.setAttribute("d", d);
    svg.append(path);
  }
  return svg;
}

const CHIP_CLASS =
  "mx-px inline rounded-sm border bg-accent px-1.5 text-sm text-accent-foreground [&.ProseMirror-selectednode]:ring-2 [&.ProseMirror-selectednode]:ring-ring";
const CHIP_ERROR_CLASS = "border-dashed border-destructive";

class ChipView implements NodeView {
  dom: HTMLSpanElement;

  constructor(
    private node: PmNode,
    private readonly lookup: () => ChipCatalog,
    private readonly registry: Set<ChipView>,
  ) {
    this.dom = document.createElement("span");
    this.dom.contentEditable = "false";
    this.dom.setAttribute("role", "img");
    this.render();
    registry.add(this);
  }

  info(): ChipInfo {
    const type = this.node.type.name === "variable" ? "variable" : "free_field";
    return this.lookup().chip(type, (this.node.attrs.key ?? this.node.attrs.id) as string);
  }

  render(): void {
    const info = this.info();
    this.dom.className = cn(CHIP_CLASS, info.error && CHIP_ERROR_CLASS);
    this.dom.setAttribute("aria-label", info.aria);
    this.dom.setAttribute("data-chip", this.node.type.name);
    this.dom.setAttribute("data-chip-error", info.error ? "true" : "false");
    this.dom.replaceChildren();
    if (info.error) this.dom.append(warningIcon());
    this.dom.append(document.createTextNode(info.text));
  }

  update(node: PmNode): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.render();
    return true;
  }

  stopEvent(): boolean {
    return false;
  }

  ignoreMutation(): boolean {
    return true;
  }

  destroy(): void {
    this.registry.delete(this);
  }
}

type BoxAction = { label: string; className?: string; onClick: () => void };

function noticeBox(text: string, actions: readonly BoxAction[], className?: string): HTMLElement {
  const box = document.createElement("div");
  box.className = cn("on-surface my-2 flex flex-col gap-2 rounded-lg border bg-card p-3 text-left font-sans text-sm text-card-foreground ring-ring", className);
  const paragraph = document.createElement("p");
  paragraph.textContent = text;
  const buttons = document.createElement("div");
  buttons.className = "flex flex-wrap gap-2 in-aria-readonly:hidden";
  for (const action of actions) {
    const button = document.createElement("button");
    button.type = "button";
    button.className = cn(buttonVariants({ variant: "outline", size: "sm" }), "max-md:h-11", action.className);
    button.textContent = action.label;
    button.addEventListener("click", action.onClick);
    buttons.append(button);
  }
  box.append(paragraph, buttons);
  return box;
}

function selectBlock(view: EditorView, getPos: () => number | undefined): boolean {
  const pos = getPos();
  if (pos === undefined) return false;
  view.dispatch(view.state.tr.setSelection(NodeSelection.create(view.state.doc, pos)));
  return true;
}

const fromButton = (event: Event) => event.target instanceof Element && event.target.closest("button") !== null;

function unknownBlockView(view: EditorView, getPos: () => number | undefined, onRemoved: () => void): NodeView {
  const dom = document.createElement("div");
  dom.contentEditable = "false";
  dom.className = "group/unknown flow-root my-3 flow-root [&.ProseMirror-selectednode>div]:ring-2";
  dom.setAttribute("data-unknown-block", "");
  dom.setAttribute("role", "group");
  dom.setAttribute("aria-label", UNKNOWN_BLOCK_LABEL);
  const run = (command: Command) => {
    if (!selectBlock(view, getPos) || !command(view.state, view.dispatch)) return false;
    view.focus();
    return true;
  };
  const move = (step: -1 | 1, index: number) => () => {
    if (!run(moveSelectedBlock(step))) return;
    const moved = view.nodeDOM(view.state.selection.from);
    if (moved instanceof HTMLElement) moved.querySelectorAll("button")[index]?.focus();
  };
  dom.append(
    noticeBox(UNKNOWN_BLOCK_LABEL, [
      { label: UNKNOWN_BLOCK_TEXTS.moveUp, className: "group-first/unknown:hidden", onClick: move(-1, 0) },
      { label: UNKNOWN_BLOCK_TEXTS.moveDown, className: "group-last/unknown:hidden", onClick: move(1, 1) },
      { label: UNKNOWN_BLOCK_TEXTS.remove, className: "text-destructive", onClick: () => run(removeSelectedBlock) && onRemoved() },
    ]),
  );
  return { dom, stopEvent: fromButton, ignoreMutation: () => true };
}

class ImageView implements NodeView {
  dom: HTMLDivElement;
  private url: string | null = null;
  private blob: Blob | null = null;
  private shown = "";

  constructor(
    private node: PmNode,
    private readonly lookup: () => EditorImages,
    private readonly registry: Set<ImageView>,
    private readonly onAction: (action: "replace" | "remove") => void,
  ) {
    this.dom = document.createElement("div");
    this.dom.contentEditable = "false";
    this.dom.className = "[&.ProseMirror-selectednode>:first-child]:ring-2";
    this.render();
    registry.add(this);
  }

  render(): void {
    const { image_id, width_mm, align } = this.node.attrs as { image_id: string; width_mm: number; align: string };
    const image = this.lookup()[image_id];
    const blob = image?.blob ?? null;
    const look = JSON.stringify([width_mm, align, image?.name, image?.missing, image?.failed, image?.message]);
    if (blob === this.blob && look === this.shown) return;
    this.shown = look;
    if (blob !== this.blob) {
      if (this.url) URL.revokeObjectURL(this.url);
      this.blob = blob;
      this.url = blob ? URL.createObjectURL(blob) : null;
    }
    this.dom.setAttribute("data-document-image", align);
    this.dom.style.setProperty("--image-width", String(width_mm));
    if (image?.missing) {
      this.dom.replaceChildren(
        noticeBox(
          IMAGE_TEXTS.missing,
          [
            { label: IMAGE_TEXTS.replace, onClick: () => this.onAction("replace") },
            { label: IMAGE_TEXTS.remove, className: "text-destructive", onClick: () => this.onAction("remove") },
          ],
          "border-dashed",
        ),
      );
      return;
    }
    const name = image?.name ?? IMAGE_TEXTS.heading;
    let picture: HTMLElement;
    if (this.url) {
      const img = document.createElement("img");
      img.src = this.url;
      img.alt = name;
      img.draggable = false;
      img.addEventListener("load", () => img.style.setProperty("--image-ratio", String(img.naturalWidth / img.naturalHeight)));
      picture = img;
    } else {
      picture = document.createElement("div");
      picture.setAttribute("role", "img");
      picture.setAttribute("aria-label", name);
      picture.textContent = image?.failed ? name : "";
      picture.className = cn("flex min-h-16 items-center justify-center border border-dashed border-current p-2 font-sans text-sm", !image?.failed && "animate-pulse");
    }
    picture.classList.add("ring-ring");
    const parts = [picture];
    if (image?.message) {
      const message = document.createElement("p");
      message.className = "mt-1 w-full font-sans text-sm text-destructive";
      message.textContent = image.message;
      parts.push(message);
    }
    this.dom.replaceChildren(...parts);
  }

  update(node: PmNode): boolean {
    if (node.type !== this.node.type) return false;
    this.node = node;
    this.render();
    return true;
  }

  stopEvent(event: Event): boolean {
    return fromButton(event);
  }

  ignoreMutation(): boolean {
    return true;
  }

  destroy(): void {
    if (this.url) URL.revokeObjectURL(this.url);
    this.registry.delete(this);
  }
}

const decorationKey = new PluginKey<Highlight>("printable-forms-decorations");

function decorationsPlugin(): Plugin<Highlight> {
  return new Plugin<Highlight>({
    key: decorationKey,
    state: {
      init: () => null,
      apply: (tr, value) => {
        const meta = tr.getMeta(decorationKey) as Highlight | undefined;
        if (meta !== undefined) return meta;
        if (!value || !tr.docChanged) return value;
        const from = tr.mapping.map(value.from);
        const to = tr.mapping.map(value.to);
        return to > from ? { from, to } : null;
      },
    },
    props: {
      decorations(state) {
        const decorations: Decoration[] = [];
        let list: { node: PmNode; pos: number }[] = [];
        const closeList = () => {
          list.forEach(({ node, pos }, index) => {
            const marker = node.attrs.style === "numbered" ? `${index + 1}.` : "•";
            decorations.push(Decoration.node(pos, pos + node.nodeSize, { "data-marker": marker, style: `--marker-digits: ${String(list.length).length}` }));
          });
          list = [];
        };
        state.doc.forEach((node, pos) => {
          if (node.type.name !== "list_item") return closeList();
          if (list.length > 0 && list[0].node.attrs.style !== node.attrs.style) closeList();
          list.push({ node, pos });
        });
        closeList();
        state.doc.forEach((node, pos) => {
          if (node.type.name !== "table" || !node.attrs.header_row) return;
          node.child(0).forEach((cell, offset) => {
            decorations.push(Decoration.node(pos + 2 + offset, pos + 2 + offset + cell.nodeSize, { role: "columnheader" }));
          });
        });
        const highlight = decorationKey.getState(state);
        if (highlight) {
          decorations.push(
            Decoration.inline(highlight.from, highlight.to, {
              class: "bg-destructive/10 underline decoration-destructive decoration-wavy",
              "data-unprintable": "true",
            }),
          );
        }
        return DecorationSet.create(state.doc, decorations);
      },
    },
  });
}

const pageKey = new PluginKey<PageLook | null>("printable-forms-page");

function pageEndRule(page: number): HTMLElement {
  const rule = document.createElement("div");
  rule.contentEditable = "false";
  rule.setAttribute("aria-hidden", "true");
  rule.setAttribute("data-page-end-rule", String(page));
  rule.textContent = pageStartText(page);
  return rule;
}

function pagePlugin(): Plugin<PageLook | null> {
  return new Plugin<PageLook | null>({
    key: pageKey,
    state: {
      init: () => null,
      apply: (tr, value) => {
        const meta = tr.getMeta(pageKey) as PageLook | null | undefined;
        if (meta !== undefined) return meta;
        if (!value || !tr.docChanged) return value;
        const marks = value.marks.flatMap((mark) => {
          const mapped = tr.mapping.mapResult(mark.pos);
          return mapped.deletedAfter ? [] : [{ ...mark, pos: mapped.pos }];
        });
        return { ...value, marks };
      },
    },
    props: {
      decorations(state) {
        const look = pageKey.getState(state);
        if (!look) return null;
        const decorations: Decoration[] = [];
        for (const [pos, part] of sectionBoxes(state.doc, look.signed)) {
          const node = state.doc.nodeAt(pos);
          if (node) decorations.push(Decoration.node(pos, pos + node.nodeSize, { "data-box": part }));
        }
        const closing = closingStart(state.doc, look.signed);
        const first = closing < state.doc.childCount ? state.doc.child(closing) : null;
        if (first && first.content.size > 0) {
          const pos = state.doc.children.slice(0, closing).reduce((sum, node) => sum + node.nodeSize, 0);
          decorations.push(Decoration.node(pos, pos + first.nodeSize, { "data-closing": "true" }));
        }
        for (const { pos, page, crossing } of look.marks) {
          if (state.doc.resolve(pos).depth !== 0) continue;
          const node = state.doc.nodeAt(pos);
          if (!crossing) decorations.push(Decoration.widget(pos, () => pageEndRule(page), { side: -1, key: `page-end-${page}`, ignoreSelection: true }));
          else if (node) decorations.push(Decoration.node(pos, pos + node.nodeSize, { "data-page-end": pageStartText(page) }));
        }
        return DecorationSet.create(state.doc, decorations);
      },
    },
  });
}

function leaveCommand(edge: "start" | "end", onLeave: () => ((edge: "start" | "end") => void) | undefined): Command {
  return (state, _dispatch, view) => {
    const leave = onLeave();
    if (!leave || !view) return false;
    const { $from, empty } = state.selection;
    const outer = [0, ...(isInTable(state) ? [1] : [])].every((depth) =>
      edge === "start" ? $from.index(depth) === 0 : $from.index(depth) === $from.node(depth).childCount - 1,
    );
    if (!outer || (!empty && !(state.selection instanceof NodeSelection)) || !view.endOfTextblock(edge === "start" ? "up" : "down")) return false;
    leave(edge);
    return true;
  };
}

function onKeysOf(command: Command, own: Command): Record<string, Command> {
  return Object.fromEntries(Object.entries(baseKeymap).flatMap(([key, base]) => (base === command ? [[key, own]] : [])));
}

function typeAfterBlock(view: EditorView, text: string): boolean {
  if (!startAfterBlock(view.state, view.dispatch)) return false;
  view.dispatch(view.state.tr.insertText(text).scrollIntoView());
  return true;
}

function isCoarsePointer(): boolean {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(pointer: coarse)").matches;
}

function plainOfSlice(slice: Slice, chips: ChipCatalog): string {
  const lines: string[] = [];
  let current = "";
  slice.content.forEach(function walk(node: PmNode) {
    if (node.isText) current += node.text ?? "";
    else if (node.type.name === "variable" || node.type.name === "free_field") {
      const type = node.type.name === "variable" ? "variable" : "free_field";
      current += `[${chips.chip(type, (node.attrs.key ?? node.attrs.id) as string).text}]`;
    } else if (node.type.name === "hard_break") current += "\n";
    else if (node.type.name === "table_row") {
      node.forEach((cell, _, column) => {
        if (column > 0) current += "\t";
        cell.child(0).forEach(walk);
      });
      lines.push(current);
      current = "";
    } else if (node.type.name === "table") node.forEach(walk);
    else if (node.isBlock) {
      if (current !== "" || lines.length > 0) {
        lines.push(current);
        current = "";
      }
      node.forEach(walk);
      if (["page_break", "unknown_block", "image"].includes(node.type.name)) return;
      lines.push(current);
      current = "";
    }
  });
  if (current !== "") lines.push(current);
  return lines.join("\n");
}

function snapshotOf(state: EditorState): EditorSnapshot {
  return { state, canUndo: undoDepth(state) > 0, canRedo: redoDepth(state) > 0 };
}

export function ProseEditor({
  variant,
  initialDoc,
  chips,
  onChange,
  onSnapshot,
  onTrigger,
  onPasteNotice,
  onCard,
  onUnknownBlock,
  images = NO_IMAGES,
  onImage,
  tables = null,
  onToolbar,
  onAnnounce,
  highlight = null,
  page = null,
  onLeave,
  readOnly = false,
  id,
  ariaLabel,
  ariaDescribedBy,
  ariaInvalid,
  className,
  ref,
}: ProseEditorProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);
  const registry = useRef(new Set<ChipView>());
  const imageViews = useRef(new Set<ImageView>());
  const props = useRef({ onLeave, chips, onChange, onSnapshot, onTrigger, onPasteNotice, onCard, onUnknownBlock, images, onImage, tables, onToolbar, onAnnounce, readOnly, ariaLabel, ariaDescribedBy, ariaInvalid, id });
  const pasted = useRef<PasteNotice>({ dropped: false, over: false });
  const initial = useRef(initialDoc);

  useEffect(() => {
    props.current = { onLeave, chips, onChange, onSnapshot, onTrigger, onPasteNotice, onCard, onUnknownBlock, images, onImage, tables, onToolbar, onAnnounce, readOnly, ariaLabel, ariaDescribedBy, ariaInvalid, id };
    viewRef.current?.setProps({});
  });

  useEffect(() => {
    for (const view of registry.current) view.render();
  }, [chips]);

  useEffect(() => {
    for (const view of imageViews.current) view.render();
  }, [images]);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    const schema = variant === "document" ? documentSchema : lineSchema;
    const keys: Record<string, Command> =
      variant === "document"
        ? {
            ...onKeysOf(baseKeymap.Backspace, eraseBeside(-1)),
            ...onKeysOf(baseKeymap.Delete, eraseBeside(1)),
            Enter: enterCommand,
            "Shift-Enter": lineBreakCommand,
            "Mod-b": markCommand("bold"),
            "Mod-i": markCommand("italic"),
            "Mod-u": markCommand("underline"),
            "Mod-z": undo,
            "Mod-y": redo,
            "Shift-Mod-z": redo,
            Tab: tabCommand(1),
            "Shift-Tab": tabCommand(-1),
            "Alt-Enter": (state) => {
              if (!props.current.onCard || !(isInTable(state) || imageAt(state))) return false;
              props.current.onCard();
              return true;
            },
            ArrowUp: leaveCommand("start", () => props.current.onLeave),
            ArrowDown: leaveCommand("end", () => props.current.onLeave),
          }
        : { Enter: () => true, "Shift-Enter": () => true, "Mod-z": undo, "Mod-y": redo, "Shift-Mod-z": redo };
    keys["Alt-F10"] = () => {
      props.current.onToolbar?.();
      return true;
    };
    const chipView = (node: PmNode) => new ChipView(node, () => props.current.chips, registry.current);
    const doc = initial.current.type.schema === schema ? initial.current : (schema.topNodeType.createAndFill() ?? initial.current);
    const view: EditorView = new EditorView(host, {
      state: EditorState.create({
        doc,
        selection: Selection.findFrom(doc.resolve(0), 1, true) ?? undefined,
        plugins: [history(), keymap(keys), keymap(baseKeymap), decorationsPlugin(), ...(variant === "document" ? [pagePlugin(), tableEditing(), columnsPlugin()] : [])],
      }),
      nodeViews: {
        variable: chipView,
        free_field: chipView,
        unknown_block: (_node, blockView, getPos) => unknownBlockView(blockView, getPos, () => props.current.onUnknownBlock?.("removed")),
        image: (node, imageView, getPos) =>
          new ImageView(node, () => props.current.images, imageViews.current, (action) => {
            if (selectBlock(imageView, getPos)) props.current.onImage?.(action);
          }),
      },
      editable: () => !props.current.readOnly,
      attributes: () => {
        const current = props.current;
        const attributes: Record<string, string> = {
          role: "textbox",
          "aria-label": current.ariaLabel,
          class: cn(
            "min-h-full whitespace-pre-wrap break-words outline-none",
            variant === "line" && "min-h-9 [&>p]:m-0",
          ),
        };
        if (variant === "document") attributes["aria-multiline"] = "true";
        if (current.ariaDescribedBy) attributes["aria-describedby"] = current.ariaDescribedBy;
        if (current.ariaInvalid) attributes["aria-invalid"] = "true";
        if (current.id) attributes.id = current.id;
        if (current.readOnly) attributes["aria-readonly"] = "true";
        return attributes;
      },
      handleTextInput: (inputView, from, _to, text) => {
        const typed = typeAfterBlock(inputView, text);
        const at = typed ? inputView.state.selection.from - text.length : from;
        if (text === "[" && !isCoarsePointer() && props.current.onTrigger) {
          const trigger = props.current.onTrigger;
          window.setTimeout(() => trigger(at), 0);
        }
        return typed;
      },
      handleDOMEvents: {
        paste: () => {
          pasted.current = { dropped: false, over: false };
          return false;
        },
        compositionstart: (inputView) => {
          startAfterBlock(inputView.state, inputView.dispatch);
          return false;
        },
        beforeinput: (inputView, event) => {
          const done =
            event.inputType === "deleteContentBackward"
              ? inputView.state.selection instanceof NodeSelection && eraseBeside(-1)(inputView.state, inputView.dispatch)
              : event.inputType === "insertText" && !!event.data && typeAfterBlock(inputView, event.data);
          if (!done) return false;
          event.preventDefault();
          return true;
        },
      },
      transformPastedHTML: (html) => {
        const tables = props.current.tables;
        const room = tables && !isInTable(view.state) ? tables.limits.document_cells - cellCount(view.state.doc, view.state.selection) : Number.POSITIVE_INFINITY;
        const cleaned = cleanPastedHtml(html, tables && { ...tables, room }, isInTable(view.state));
        pasted.current = { dropped: cleaned.dropped, over: cleaned.over };
        return cleaned.html;
      },
      transformPastedText: (text) => (variant === "line" ? cleanText(text).replace(/\s*\n\s*/g, " ") : cleanText(text)),
      transformPasted: (slice) => cleanSlice(slice, (type, value) => props.current.chips.knows(type, value)),
      handlePaste: (pasteView, event, slice) => {
        if (variant === "line") {
          const text = event.clipboardData?.getData("text/plain") ?? "";
          if (text === "") return false;
          const clean = cleanText(text).replace(/\s*\n\s*/g, " ");
          pasteView.dispatch(pasteView.state.tr.insertText(clean));
          return true;
        }
        const inCell = isInTable(pasteView.state) ? pasteInTable(pasteView.state, slice) : null;
        pasted.current.dropped ||= inCell?.dropped === true;
        pasted.current.over ||= inCell?.over === true;
        const found = pasted.current;
        window.setTimeout(() => {
          if (pasted.current === found) pasted.current = { dropped: false, over: false };
          if (found.dropped || found.over) props.current.onPasteNotice?.(found);
        }, 0);
        if (pastesSameBreak(pasteView.state, slice)) return true;
        if (slice.size > 0) startAfterBlock(pasteView.state, pasteView.dispatch);
        return inCell !== null && inCell.command(pasteView.state, pasteView.dispatch);
      },
      handleDrop: (dropView, event) => {
        const data = event.dataTransfer;
        event.preventDefault();
        if (!data || data.files.length > 0 || dropView.dragging) return true;
        const html = data.getData("text/html");
        const text = data.getData("text/plain");
        if (variant === "document" && html) dropView.pasteHTML(html);
        else if (text) dropView.pasteText(text);
        return true;
      },
      clipboardTextSerializer: (slice) => plainOfSlice(slice, props.current.chips),
      dispatchTransaction: (tr) => {
        const before = view.state;
        if (dropsUnknownBlock(before.doc, tr)) {
          view.updateState(before);
          Object.assign(pasted.current, { dropped: false, over: false });
          props.current.onUnknownBlock?.("kept");
          return;
        }
        if (dropsSelectedBlock(before, tr)) {
          view.updateState(before);
          Object.assign(pasted.current, { dropped: false, over: false });
          if (tr.getMeta("uiEvent") === "cut" && imageAt(before)) props.current.onImage?.("kept");
          return;
        }
        const next = before.apply(tr);
        view.updateState(next);
        if (tr.docChanged) {
          if (before.selection instanceof NodeSelection && ["variable", "free_field"].includes(before.selection.node.type.name)) {
            const removed = tr.mapping.mapResult(before.selection.from, 1).deletedAfter;
            if (removed) {
              const node = before.selection.node;
              const type = node.type.name === "variable" ? "variable" : "free_field";
              const info = props.current.chips.chip(type, (node.attrs.key ?? node.attrs.id) as string);
              props.current.onAnnounce?.(`Variável removida: ${info.text.replace(" › ", ", ")}`);
            }
          }
          props.current.onChange(next.doc);
        }
        const cell = tableAt(next);
        const left = tableAt(before);
        if (cell && (cell.row !== left?.row || cell.column !== left.column || cell.pos !== left.pos)) {
          props.current.onAnnounce?.(`Linha ${cell.row + 1}, coluna ${cell.column + 1}`);
        }
        const image = imageAt(next);
        if (image && image.pos !== imageAt(before)?.pos) props.current.onAnnounce?.(IMAGE_TEXTS.selected);
        props.current.onSnapshot?.(snapshotOf(next));
      },
    });
    viewRef.current = view;
    props.current.onSnapshot?.(snapshotOf(view.state));
    return () => {
      view.destroy();
      viewRef.current = null;
    };
  }, [variant]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view) return;
    const current = decorationKey.getState(view.state);
    if (current?.from === highlight?.from && current?.to === highlight?.to) return;
    view.dispatch(view.state.tr.setMeta(decorationKey, highlight).setMeta("addToHistory", false));
  }, [highlight]);

  useEffect(() => {
    const view = viewRef.current;
    if (!view || variant !== "document" || pageKey.getState(view.state) === page) return;
    view.dispatch(view.state.tr.setMeta(pageKey, page).setMeta("addToHistory", false));
  }, [page, variant]);

  useImperativeHandle(ref, () => ({
    focus: () => viewRef.current?.focus(),
    run: (command, { focus = true, group } = {}) => {
      const view = viewRef.current;
      if (!view) return false;
      const done = command(view.state, (tr) => view.dispatch(group ? tr.setMeta("composition", group) : tr), view);
      if (focus) view.focus();
      return done;
    },
    insertChip: (type, value, triggerPos = null) => {
      const view = viewRef.current;
      if (!view) return;
      if (triggerPos === null) startAfterBlock(view.state, view.dispatch);
      const schema = view.state.schema;
      const node = schema.nodes[type].create(type === "variable" ? { key: value } : { id: value });
      let tr = view.state.tr;
      if (triggerPos !== null && tr.doc.textBetween(triggerPos, Math.min(triggerPos + 1, tr.doc.content.size)) === "[") {
        tr = tr.delete(triggerPos, triggerPos + 1).setSelection(TextSelection.create(tr.doc, triggerPos));
      }
      const marks = variant === "document" ? (view.state.storedMarks ?? view.state.selection.$from.marks()) : [];
      tr = tr.replaceSelectionWith(node.mark(marks), false);
      const before = view.state.doc;
      view.dispatch(tr.scrollIntoView());
      view.focus();
      if (view.state.doc === before) return;
      const info = props.current.chips.chip(type, value);
      props.current.onAnnounce?.(`Variável inserida: ${info.text.replace(" › ", ", ")}.`);
    },
    select: (from, to) => {
      const view = viewRef.current;
      if (!view) return;
      const node = view.state.doc.nodeAt(from);
      const selection =
        node && node.isAtom && to - from === node.nodeSize
          ? NodeSelection.create(view.state.doc, from)
          : node?.type.name === "table"
            ? TextSelection.near(view.state.doc.resolve(from + 1))
            : TextSelection.create(view.state.doc, from, to);
      view.dispatch(view.state.tr.setSelection(selection).scrollIntoView());
      view.focus();
    },
    selectedImage: () => (viewRef.current ? imageAt(viewRef.current.state) : null),
    setDesign: (design, { group, tableLook } = {}) => {
      const view = viewRef.current;
      if (!view) return;
      const tr = view.state.tr.setDocAttribute("design", design);
      if (tableLook) for (const { pos } of tablesOf(tr.doc)) tr.setNodeAttribute(pos, "look", tableLook);
      view.dispatch(group ? tr.setMeta("composition", group) : tr);
    },
    setDoc: (doc) => {
      const view = viewRef.current;
      if (!view) return;
      const state = EditorState.create({ doc, plugins: view.state.plugins, selection: TextSelection.atStart(doc) });
      view.updateState(state);
      props.current.onSnapshot?.(snapshotOf(state));
    },
    getDoc: () => viewRef.current?.state.doc ?? null,
    undo: () => {
      const view = viewRef.current;
      if (view) undo(view.state, view.dispatch);
    },
    redo: () => {
      const view = viewRef.current;
      if (view) redo(view.state, view.dispatch);
    },
  }));

  return <div ref={hostRef} className={className} />;
}
