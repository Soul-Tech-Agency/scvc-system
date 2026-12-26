"use client";

import {
  AlignCenter,
  AlignJustify,
  AlignLeft,
  AlignRight,
  Bold,
  Braces,
  Italic,
  Keyboard,
  List,
  ListOrdered,
  MoreHorizontal,
  Redo2,
  SeparatorHorizontal,
  Underline,
  Undo2,
  type LucideIcon,
} from "lucide-react";
import { Toolbar } from "radix-ui";
import { useId, type ReactNode, type Ref } from "react";

import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";

import type { Align, Mark } from "../../api/types";
import type { ListStyle, Style, ToolbarState } from "../../lib/editor/commands";

export const TOOLBAR_TEXTS = {
  label: "Formatação do texto",
  style: "Estilo do texto",
  styles: { heading1: "Título", heading2: "Subtítulo", paragraph: "Parágrafo" } as Record<Style, string>,
  marks: { bold: "Negrito", italic: "Itálico", underline: "Sublinhado" } as Record<Mark, string>,
  shortcuts: { bold: "Ctrl+B", italic: "Ctrl+I", underline: "Ctrl+U" } as Record<Mark, string>,
  aligns: { left: "Alinhar à esquerda", center: "Centralizar", right: "Alinhar à direita", justify: "Justificar" } as Record<Align, string>,
  lists: { numbered: "Lista numerada", bulleted: "Lista com marcadores" } as Record<ListStyle, string>,
  pageBreak: "Quebra de página",
  undo: "Desfazer",
  redo: "Refazer",
  insertVariable: "Inserir variável",
  variable: "Variável",
  notInTable: "Não vale dentro de uma tabela.",
  help: "Atalhos do teclado",
  more: "Mais formatação",
  helpInTable: "Tab muda de célula.",
  helpItems: [
    "Negrito (Ctrl+B)",
    "Itálico (Ctrl+I)",
    "Sublinhado (Ctrl+U)",
    "[ abre as variáveis",
    "Shift+Enter quebra a linha",
    "Alt+F10 vai para a barra de ferramentas",
    "Esc volta para o texto",
  ],
};

const MARK_ICONS: Record<Mark, LucideIcon> = { bold: Bold, italic: Italic, underline: Underline };
const ALIGN_ICONS: Record<Align, LucideIcon> = { left: AlignLeft, center: AlignCenter, right: AlignRight, justify: AlignJustify };
const LIST_ICONS: Record<ListStyle, LucideIcon> = { numbered: ListOrdered, bulleted: List };

const ITEM_CLASS =
  "inline-flex h-8 min-w-8 items-center justify-center rounded-md px-1.5 text-sm hover:bg-accent focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 aria-disabled:opacity-50 data-[state=on]:bg-accent data-[state=on]:text-accent-foreground max-md:h-11 max-md:min-w-11";

export type ToolbarActions = {
  setStyle: (style: Style) => void;
  toggleMark: (mark: Mark) => void;
  setAlign: (align: Align) => void;
  toggleList: (style: ListStyle) => void;
  pageBreak: () => void;
  undo: () => void;
  redo: () => void;
  insertVariable: () => void;
  backToText: () => void;
};

function Tip({ label, shortcut, children }: { label: string; shortcut?: string; children: ReactNode }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>{children}</TooltipTrigger>
      <TooltipContent>{shortcut ? `${label} (${shortcut})` : label}</TooltipContent>
    </Tooltip>
  );
}

export function EditorToolbar({
  state,
  canUndo,
  canRedo,
  actions,
  controls,
  phone,
  disabled = false,
  insertMenu,
  tableMenu,
  ref,
}: {
  state: ToolbarState;
  canUndo: boolean;
  canRedo: boolean;
  actions: ToolbarActions;
  controls: string;
  phone: boolean;
  disabled?: boolean;
  insertMenu?: ReactNode;
  tableMenu?: ReactNode;
  ref?: Ref<HTMLDivElement>;
}) {
  const reasonId = useId();
  const marks = (["bold", "italic", "underline"] as const).map((mark) => {
    const Icon = MARK_ICONS[mark];
    return (
      <Tip key={mark} label={TOOLBAR_TEXTS.marks[mark]} shortcut={TOOLBAR_TEXTS.shortcuts[mark]}>
        <Toolbar.ToggleItem
          value={mark}
          aria-label={TOOLBAR_TEXTS.marks[mark]}
          aria-keyshortcuts={TOOLBAR_TEXTS.shortcuts[mark].replace("Ctrl", "Control")}
          className={ITEM_CLASS}
          onMouseDown={(event) => event.preventDefault()}
          onClick={() => actions.toggleMark(mark)}
        >
          <Icon aria-hidden="true" className="size-4" />
        </Toolbar.ToggleItem>
      </Tip>
    );
  });

  const blocked = disabled || state.inTable;
  const blockedReason = state.inTable ? { title: TOOLBAR_TEXTS.notInTable, "aria-describedby": reasonId } : {};

  const textItems = (
    <>
      {state.inTable ? <p className="px-3 text-sm text-muted-foreground">{TOOLBAR_TEXTS.notInTable}</p> : null}
      {(["left", "center", "right", "justify"] as const).map((align) => (
        <Toolbar.Button key={align} className={cn(ITEM_CLASS, "w-full justify-start px-3")} disabled={blocked} onClick={() => actions.setAlign(align)}>
          {TOOLBAR_TEXTS.aligns[align]}
        </Toolbar.Button>
      ))}
      {(["numbered", "bulleted"] as const).map((style) => (
        <Toolbar.Button key={style} className={cn(ITEM_CLASS, "w-full justify-start px-3")} disabled={blocked} onClick={() => actions.toggleList(style)}>
          {TOOLBAR_TEXTS.lists[style]}
        </Toolbar.Button>
      ))}
      <Toolbar.Button className={cn(ITEM_CLASS, "w-full justify-start px-3")} onClick={actions.pageBreak}>
        {TOOLBAR_TEXTS.pageBreak}
      </Toolbar.Button>
      <Toolbar.Button className={cn(ITEM_CLASS, "w-full justify-start px-3")} aria-disabled={!canUndo} onClick={() => canUndo && actions.undo()}>
        {TOOLBAR_TEXTS.undo}
      </Toolbar.Button>
      <Toolbar.Button className={cn(ITEM_CLASS, "w-full justify-start px-3")} aria-disabled={!canRedo} onClick={() => canRedo && actions.redo()}>
        {TOOLBAR_TEXTS.redo}
      </Toolbar.Button>
    </>
  );

  return (
    <Toolbar.Root
      ref={ref}
      aria-label={TOOLBAR_TEXTS.label}
      aria-controls={controls}
      onKeyDown={(event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          actions.backToText();
        }
      }}
      className={cn("sticky top-0 z-10 flex flex-wrap items-center gap-1", insertMenu ? "surface p-1.5" : "border-b bg-background p-1")}
    >
      <Select value={state.style ?? ""} onValueChange={(value) => actions.setStyle(value as Style)} disabled={blocked}>
        <Toolbar.Button asChild>
          <SelectTrigger aria-label={TOOLBAR_TEXTS.style} {...blockedReason} className={cn("h-8 w-32 max-md:h-11", insertMenu && "max-md:w-28")}>
            <SelectValue />
          </SelectTrigger>
        </Toolbar.Button>
        <SelectContent>
          {(["heading1", "heading2", "paragraph"] as const).map((style) => (
            <SelectItem key={style} value={style}>
              {TOOLBAR_TEXTS.styles[style]}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
      <Toolbar.ToggleGroup type="multiple" value={state.marks} className="flex gap-1" disabled={disabled}>
        {marks}
      </Toolbar.ToggleGroup>
      {phone ? (
        <Popover>
          <PopoverTrigger asChild>
            <Toolbar.Button className={ITEM_CLASS} aria-label={TOOLBAR_TEXTS.more} disabled={disabled}>
              <MoreHorizontal aria-hidden="true" className="size-4" />
            </Toolbar.Button>
          </PopoverTrigger>
          <PopoverContent className="flex w-60 flex-col gap-1 p-2">{textItems}</PopoverContent>
        </Popover>
      ) : (
        <>
          <Toolbar.Separator className="mx-1 h-6 w-px bg-border" />
          <Toolbar.ToggleGroup type="single" value={state.align ?? ""} className="flex gap-1" disabled={blocked} {...blockedReason}>
            {(["left", "center", "right", "justify"] as const).map((align) => {
              const Icon = ALIGN_ICONS[align];
              return (
                <Tip key={align} label={TOOLBAR_TEXTS.aligns[align]}>
                  <Toolbar.ToggleItem
                    value={align}
                    aria-label={TOOLBAR_TEXTS.aligns[align]}
                    className={ITEM_CLASS}
                    onMouseDown={(event) => event.preventDefault()}
                    onClick={() => actions.setAlign(align)}
                  >
                    <Icon aria-hidden="true" className="size-4" />
                  </Toolbar.ToggleItem>
                </Tip>
              );
            })}
          </Toolbar.ToggleGroup>
          <Toolbar.Separator className="mx-1 h-6 w-px bg-border" />
          {(["numbered", "bulleted"] as const).map((style) => {
            const Icon = LIST_ICONS[style];
            return (
              <Tip key={style} label={TOOLBAR_TEXTS.lists[style]}>
                <Toolbar.Button
                  aria-label={TOOLBAR_TEXTS.lists[style]}
                  aria-pressed={state.list === style}
                  data-state={state.list === style ? "on" : "off"}
                  className={ITEM_CLASS}
                  disabled={blocked}
                  {...blockedReason}
                  onMouseDown={(event) => event.preventDefault()}
                  onClick={() => actions.toggleList(style)}
                >
                  <Icon aria-hidden="true" className="size-4" />
                </Toolbar.Button>
              </Tip>
            );
          })}
          <Toolbar.Separator className="mx-1 h-6 w-px bg-border" />
          <Tip label={TOOLBAR_TEXTS.pageBreak}>
            <Toolbar.Button aria-label={TOOLBAR_TEXTS.pageBreak} className={cn(ITEM_CLASS, "border")} disabled={disabled} onClick={actions.pageBreak}>
              <SeparatorHorizontal aria-hidden="true" className="size-4" />
            </Toolbar.Button>
          </Tip>
          <Toolbar.Separator className="mx-1 h-6 w-px bg-border" />
          <Tip label={TOOLBAR_TEXTS.undo} shortcut="Ctrl+Z">
            <Toolbar.Button
              aria-label={TOOLBAR_TEXTS.undo}
              aria-disabled={!canUndo}
              aria-keyshortcuts="Control+Z"
              className={ITEM_CLASS}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => canUndo && actions.undo()}
            >
              <Undo2 aria-hidden="true" className="size-4" />
            </Toolbar.Button>
          </Tip>
          <Tip label={TOOLBAR_TEXTS.redo} shortcut="Ctrl+Y">
            <Toolbar.Button
              aria-label={TOOLBAR_TEXTS.redo}
              aria-disabled={!canRedo}
              aria-keyshortcuts="Control+Y Control+Shift+Z"
              className={ITEM_CLASS}
              onMouseDown={(event) => event.preventDefault()}
              onClick={() => canRedo && actions.redo()}
            >
              <Redo2 aria-hidden="true" className="size-4" />
            </Toolbar.Button>
          </Tip>
        </>
      )}
      <Toolbar.Separator className="mx-1 h-6 w-px bg-border max-md:hidden" />
      {insertMenu}
      <Toolbar.Button asChild>
        <Button
          type="button"
          variant="outline"
          size="sm"
          className={cn("h-8 max-md:h-11", !insertMenu && "max-md:order-last max-md:w-full")}
          aria-label={TOOLBAR_TEXTS.insertVariable}
          disabled={disabled}
          onClick={actions.insertVariable}
        >
          <Braces aria-hidden="true" data-icon="inline-start" />
          {phone && insertMenu ? TOOLBAR_TEXTS.variable : TOOLBAR_TEXTS.insertVariable}
        </Button>
      </Toolbar.Button>
      {tableMenu}
      {state.inTable ? (
        <span id={reasonId} className="sr-only">
          {TOOLBAR_TEXTS.notInTable}
        </span>
      ) : null}
      {phone ? null : (
        <Popover>
          <Tip label={TOOLBAR_TEXTS.help}>
            <PopoverTrigger asChild>
              <Toolbar.Button aria-label={TOOLBAR_TEXTS.help} className={ITEM_CLASS}>
                <Keyboard aria-hidden="true" className="size-4" />
              </Toolbar.Button>
            </PopoverTrigger>
          </Tip>
          <PopoverContent className="w-72">
            <p className="mb-2 text-sm font-medium">{TOOLBAR_TEXTS.help}</p>
            <ul className="flex flex-col gap-1 text-sm">
              {[...TOOLBAR_TEXTS.helpItems, ...(insertMenu ? [TOOLBAR_TEXTS.helpInTable] : [])].map((item) => (
                <li key={item}>{item}</li>
              ))}
            </ul>
          </PopoverContent>
        </Popover>
      )}
    </Toolbar.Root>
  );
}
