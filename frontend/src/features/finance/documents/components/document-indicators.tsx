"use client";

import { AlertCircle, FileX, Paperclip, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { Badge } from "@/components/ui/badge";

import type { TitleDocumentInfo } from "../api/types";
import { DOCUMENT_TEXTS, documentCountLabel, missingReceiptLine } from "../lib/labels";

/** Lines under the heading of the section; also drawn alone when the documents are restricted to Folha. */
export function DocumentIndicatorLines({
  info,
  missingCount,
  hasOwnInvoice,
}: {
  info: TitleDocumentInfo;
  missingCount: number | null;
  hasOwnInvoice: boolean;
}) {
  const { indicators } = info;
  const otherSource = !indicators.missing_invoice && !hasOwnInvoice && !info.documents_restricted;
  if (!indicators.missing_invoice && !indicators.missing_receipt && !indicators.receipt_mismatch && !otherSource) return null;
  return (
    <ul className="flex flex-col gap-1 text-sm" aria-label="Pendências de documentos">
      {indicators.missing_invoice ? (
        <li className="flex items-center gap-1.5 text-muted-foreground">
          <FileX aria-hidden="true" className="size-4 shrink-0" />
          {DOCUMENT_TEXTS.noInvoice}
        </li>
      ) : null}
      {otherSource ? (
        <li className="flex items-center gap-1.5 text-muted-foreground">
          <Paperclip aria-hidden="true" className="size-4 shrink-0" />
          <span>
            {"Nota fiscal: registrada em "}
            <Link href="/fiscal/notas" className="font-medium underline">
              Notas fiscais
            </Link>
          </span>
        </li>
      ) : null}
      {indicators.missing_receipt ? (
        <li className="flex items-center gap-1.5 text-warning">
          <AlertCircle aria-hidden="true" className="size-4 shrink-0" />
          {missingReceiptLine(missingCount)}
        </li>
      ) : null}
      {indicators.receipt_mismatch ? (
        <li className="flex items-center gap-1.5 text-warning">
          <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
          {DOCUMENT_TEXTS.mismatchLine}
        </li>
      ) : null}
    </ul>
  );
}

/** The markers of a row in the contas lists: only what needs attention, plus a muted count. */
export function TitleDocumentMarkers({ info }: { info: TitleDocumentInfo }) {
  const { indicators } = info;
  const count = info.documents_restricted ? null : info.documents_count;
  if (!indicators.missing_receipt && !indicators.receipt_mismatch && !count) return null;
  return (
    <span className="flex flex-col items-start gap-1 text-sm">
      {indicators.missing_receipt ? (
        <span className="flex items-center gap-1 text-warning">
          <AlertCircle aria-hidden="true" className="size-4 shrink-0" />
          {DOCUMENT_TEXTS.noReceipt}
        </span>
      ) : null}
      {indicators.receipt_mismatch ? (
        <Badge variant="warning">
          <TriangleAlert aria-hidden="true" />
          {DOCUMENT_TEXTS.divergence}
        </Badge>
      ) : null}
      {count ? (
        <span className="flex items-center gap-1 text-muted-foreground">
          <Paperclip aria-hidden="true" className="size-4 shrink-0" />
          <span aria-hidden="true">{count}</span>
          <span className="sr-only">{documentCountLabel(count)}</span>
        </span>
      ) : null}
    </span>
  );
}
