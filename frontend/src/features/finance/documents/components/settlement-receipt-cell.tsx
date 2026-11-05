"use client";

import { AlertCircle, TriangleAlert } from "lucide-react";
import { useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";

import { settlementInfoOf } from "../lib/info";
import { DOCUMENT_TEXTS, MAX_DOCUMENTS } from "../lib/labels";
import { AttachDocumentDialog } from "./attach-document-dialog";
import { focusDocumentView } from "./document-item";
import { SECTION_ID } from "./documents-section";

export const RECEIPT_COLUMN = "Comprovante";

/** The "Comprovante" cell of a baixa in the Baixas table (desktop) and its line (phone). */
export function SettlementReceiptCell({
  settlement,
  titleDescription,
  restricted,
  wide = false,
}: {
  settlement: { id: string; settled_on: string; offset: unknown };
  titleDescription: string;
  restricted: boolean;
  wide?: boolean;
}) {
  const isOwner = useIsOwner();
  const canSettle = useCan("settlement:create");
  const [attaching, setAttaching] = useState(false);
  const info = settlementInfoOf(settlement);
  const date = formatCalendarDate(settlement.settled_on);

  if (restricted) {
    return (
      <>
        <span aria-hidden="true">—</span>
        <span className="sr-only">Sem informação de comprovante</span>
      </>
    );
  }
  if (settlement.offset) {
    return (
      <>
        <span aria-hidden="true">—</span>
        <span className="sr-only">{DOCUMENT_TEXTS.offset}</span>
      </>
    );
  }
  const count = info.documents_count ?? 0;
  const canAttach = isOwner || canSettle;
  const full = count >= MAX_DOCUMENTS;

  return (
    <span className={wide ? "flex flex-col items-start gap-2" : "flex flex-wrap items-center justify-end gap-2"}>
      {count > 0 ? (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          aria-label={`Ver ${count === 1 ? "o comprovante" : `os ${count} comprovantes`} da baixa de ${date}`}
          className={wide ? "max-md:h-11" : undefined}
          onClick={() => {
            const section = document.getElementById(SECTION_ID);
            section?.scrollIntoView({ block: "start" });
            section?.querySelector<HTMLElement>("h2")?.focus();
          }}
        >
          {`Ver (${count})`}
        </Button>
      ) : null}
      {info.receipt_missing ? (
        <span className="flex items-center gap-1 text-sm text-warning">
          <AlertCircle aria-hidden="true" className="size-4 shrink-0" />
          {DOCUMENT_TEXTS.noReceipt}
        </span>
      ) : null}
      {info.receipt_missing && canAttach && !full ? (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          aria-label={`${DOCUMENT_TEXTS.attachReceipt} à baixa de ${date}`}
          className={wide ? "max-md:h-11 max-md:w-full" : undefined}
          onClick={() => setAttaching(true)}
        >
          {DOCUMENT_TEXTS.attachReceipt}
        </Button>
      ) : null}
      {info.receipt_missing && full ? <span className="text-sm text-muted-foreground">{DOCUMENT_TEXTS.receiptLimit}</span> : null}
      {attaching ? (
        <AttachDocumentDialog
          open
          onOpenChange={(next) => !next && setAttaching(false)}
          target={{ kind: "settlement", id: settlement.id, label: `Baixa de ${date}`, dateLabel: date }}
          description={titleDescription}
          existingCount={count}
          onAttached={(created) => {
            if (created) focusDocumentView(created.id);
          }}
        />
      ) : null}
    </span>
  );
}

export function ReceiptDivergenceBadge() {
  return (
    <Badge variant="warning">
      <TriangleAlert aria-hidden="true" />
      {DOCUMENT_TEXTS.divergence}
    </Badge>
  );
}
