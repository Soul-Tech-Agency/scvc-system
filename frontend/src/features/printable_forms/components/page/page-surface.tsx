"use client";

import { Plus } from "lucide-react";
import type { CSSProperties, KeyboardEvent, ReactNode } from "react";

import { ErrorState } from "@/components/shared/error-state";
import { Skeleton } from "@/components/ui/skeleton";
import { cn } from "@/lib/utils";

import type { DocumentFont, PlainInline, SignatureLine, Spacing } from "../../api/types";
import type { ChipCatalog } from "../../lib/catalog";
import { FOOTER_COMPANY_LABELS, PRESETS, type Design } from "../../lib/design";
import "./page-surface.css";
import { BlobImage } from "./blob-image";
import { DOCUMENT_FONTS, useDocumentFont } from "./use-document-font";

export const SURFACE_TEXTS = {
  addHeader: "Adicionar cabeçalho",
  addFooter: "Adicionar rodapé",
  header: "Cabeçalho",
  footer: "Rodapé",
  untitled: "(sem título)",
  signatures: "Assinaturas",
  fontFailed: "Não foi possível carregar a fonte do documento.",
  pageNumber: (total: number | null) => `Página 1 de ${total ?? "__"}`,
};

export type SurfaceZoom = "fit" | "100" | "150";
export type SurfacePart = "header" | "footer";

const ZOOM_CLASS: Record<SurfaceZoom, string> = { fit: "document-fit", "100": "document-full", "150": "document-large" };

const METRICS: Record<DocumentFont, { cap: number; rise: number; bullet: number }> = {
  dejavu_sans: { cap: 0.76, rise: 0.692, bullet: 0.59 },
  liberation_sans: { cap: 0.688, rise: 0.693, bullet: 0.35 },
  liberation_serif: { cap: 0.655, rise: 0.675, bullet: 0.35 },
};

const SPACING: Record<Spacing, { leading: number; factor: number }> = {
  compact: { leading: 0.5, factor: 0.6 },
  normal: { leading: 0.65, factor: 1 },
  wide: { leading: 0.9, factor: 1.5 },
};

function plainText(inlines: readonly PlainInline[], chips: ChipCatalog): string {
  return inlines
    .map((inline) => (inline.type === "text" ? inline.text : `[${chips.chip(inline.type, inline.type === "variable" ? inline.key : inline.id).text}]`))
    .join("");
}

function Part({
  part,
  label,
  selected,
  disabled,
  onSelect,
  onCard,
  onText,
  className,
  children,
}: {
  part: SurfacePart;
  label: string;
  selected: boolean;
  disabled: boolean;
  onSelect: (part: SurfacePart) => void;
  onCard: () => void;
  onText: () => void;
  className?: string;
  children: ReactNode;
}) {
  const keys = (event: KeyboardEvent) => {
    if (event.key === "Enter" && event.altKey) {
      event.preventDefault();
      onSelect(part);
      onCard();
    } else if (event.key === (part === "header" ? "ArrowDown" : "ArrowUp")) {
      event.preventDefault();
      onText();
    }
  };
  return (
    <button
      type="button"
      data-page-part={part}
      aria-label={label}
      aria-pressed={selected}
      disabled={disabled}
      onClick={() => onSelect(part)}
      onKeyDown={keys}
      className={cn("block w-full text-left outline-none focus-visible:ring-2 focus-visible:ring-ring", selected && "ring-2 ring-ring", className)}
    >
      {children}
    </button>
  );
}

export function PageSurface({
  design,
  logo,
  zoom,
  chips,
  signatures,
  pageCount,
  dimmed,
  selected,
  locked,
  onSelect,
  onCard,
  onText,
  children,
}: {
  design: Design | null;
  logo: Blob | undefined;
  zoom: SurfaceZoom;
  chips: ChipCatalog;
  signatures: { lines: SignatureLine[] } | null;
  pageCount: number | null;
  dimmed: boolean;
  selected: SurfacePart | null;
  locked: boolean;
  onSelect: (part: SurfacePart) => void;
  onCard: () => void;
  onText: () => void;
  children: ReactNode;
}) {
  const style = design?.style ?? PRESETS.classico;
  const font = useDocumentFont(style.font);
  const header = design?.header ?? null;
  const footer = design?.footer ?? null;
  const { cap, rise, bullet } = METRICS[style.font];
  const { leading, factor } = SPACING[style.spacing];
  const variables = {
    "--family": `"${DOCUMENT_FONTS[style.font].family}", ${style.font === "liberation_serif" ? "serif" : "sans-serif"}`,
    "--accent-print": style.accent,
    "--cap": cap,
    "--rise": rise,
    "--bullet": bullet,
    "--leading": leading,
    "--factor": factor,
  } as CSSProperties;
  const part = { disabled: locked, onSelect, onCard, onText };
  const absent = cn("document-absent", "flex items-center justify-center gap-1 border border-dashed border-current opacity-80");
  const footerLines = footer
    ? [footer.company.map((item) => `[${FOOTER_COMPANY_LABELS[item]}]`).join(" · "), footer.text ?? ""].filter((line) => line !== "")
    : [];

  return (
    <div className={cn("document-region", "relative min-w-0 overflow-x-auto")} aria-busy={font.ready ? undefined : "true"}>
      {font.failed ? <ErrorState title={SURFACE_TEXTS.fontFailed} onRetry={font.retry} /> : null}
      {font.ready || font.failed ? null : (
        <div className={cn("document-fit", "absolute inset-x-0 top-0 mx-auto flex flex-col gap-3 bg-paper p-8")} data-testid="sheet-loading">
          {Array.from({ length: 10 }, (_, index) => (
            <Skeleton key={index} className="h-4" />
          ))}
        </div>
      )}
      <div
        data-sheet=""
        style={variables}
        className={cn("document-sheet", !design && "document-first-layout", ZOOM_CLASS[zoom], "mx-auto flex flex-col border bg-paper text-paper-foreground", !font.ready && !font.failed && "invisible")}
      >
        {header ? (
          <Part
            {...part}
            part="header"
            selected={selected === "header"}
            label={`${SURFACE_TEXTS.header}: ${header.title.trim() || SURFACE_TEXTS.untitled}`}
            className="document-header document-header-filled"
          >
            <BlobImage blob={logo} alt="" className="document-logo" />
            <span className="block min-w-0 flex-1">
              <span className={cn("document-title", "block")}>{header.title.trim() || SURFACE_TEXTS.untitled}</span>
              {header.subtitle ? <span className={cn("document-subtitle", "block")}>{header.subtitle}</span> : null}
            </span>
          </Part>
        ) : locked ? null : (
          <Part {...part} part="header" selected={selected === "header"} label={SURFACE_TEXTS.addHeader} className={cn("document-header", absent)}>
            <Plus aria-hidden="true" className="size-4" />
            {SURFACE_TEXTS.addHeader}
          </Part>
        )}
        <div className={cn("document-body", style.section === "ruled" && "document-ruled", style.section === "boxed" && "document-boxed", dimmed && "document-dimmed")}>{children}</div>
        {signatures ? (
          <div role="group" aria-label={SURFACE_TEXTS.signatures} className={cn("document-signatures", "grid auto-cols-fr grid-flow-col text-center")}>
            {signatures.lines.map((line, index) => (
              <div key={index} className="document-signature">
                <p className="font-bold">{plainText(line.label, chips)}</p>
                <p className="document-caption">{plainText(line.caption, chips)}</p>
              </div>
            ))}
          </div>
        ) : null}
        <div className={cn("document-footer", "mt-auto")}>
          {footer ? (
            <Part {...part} part="footer" selected={selected === "footer"} label={`${SURFACE_TEXTS.footer}: ${footerLines.join(". ")}`}>
              {footerLines.map((line, index) => (
                <span key={index} className="block">
                  {line}
                </span>
              ))}
            </Part>
          ) : locked ? null : (
            <Part {...part} part="footer" selected={selected === "footer"} label={SURFACE_TEXTS.addFooter} className={absent}>
              <Plus aria-hidden="true" className="size-4" />
              {SURFACE_TEXTS.addFooter}
            </Part>
          )}
          <p className="flex justify-between">
            <span>Nº ____</span>
            <span>{SURFACE_TEXTS.pageNumber(pageCount)}</span>
          </p>
        </div>
      </div>
    </div>
  );
}
