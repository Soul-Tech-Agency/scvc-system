"use client";

import { AlertCircle, TriangleAlert } from "lucide-react";
import { useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";

import { useTitleDocuments } from "../api/hooks";
import { settlementInfoOf } from "../lib/info";
import { DOCUMENT_TEXTS, MAX_DOCUMENTS } from "../lib/labels";
import { shortText } from "../../lib/text-limits";
import { AttachDocumentDialog } from "./attach-document-dialog";
import { focusDocumentView, viewButtonId } from "./document-item";
import { SECTION_ID } from "./documents-section";

export const RECEIPT_COLUMN = "Comprovante";

export function SettlementReceiptCell({
  settlement,
  titleId,
  titleDescription,
  restricted,
  layout,
}: {
  settlement: { id: string; settled_on: string; offset: unknown };
  titleId: string;
  titleDescription: string;
  restricted: boolean;
  layout: "line" | "stack";
}) {
  const isOwner = useIsOwner();
  const canSettle = useCan("settlement:create");
  const [attaching, setAttaching] = useState(false);
  const documents = useTitleDocuments(titleId, { enabled: !restricted && settlement.offset === null });
  const info = settlementInfoOf(settlement);
  const date = formatCalendarDate(settlement.settled_on);
  const block = documents.data?.settlements.find((each) => each.settlement_id === settlement.id);
  const divergent = !block?.reversed && (block?.documents ?? []).some((document) => document.warnings.divergence !== null);

  if (restricted || settlement.offset) return null;
  const count = info.documents_count ?? 0;
  const canAttach = isOwner || canSettle;
  const counted = count - (block?.documents.some((document) => document.refund) ? 1 : 0);
  const full = counted >= MAX_DOCUMENTS;
  const stack = layout === "stack";

  const show = () => {
    const section = document.getElementById(SECTION_ID);
    const first = block?.documents[0];
    section?.scrollIntoView({ block: "start" });
    if (first) {
      focusDocumentView(first.id);
      if (count === 1) window.setTimeout(() => document.getElementById(viewButtonId(first.id))?.click(), 0);
    } else section?.querySelector<HTMLElement>("h2")?.focus();
  };

  return (
    <span className={stack ? "flex flex-col items-end gap-2" : "flex flex-wrap items-center gap-x-3 gap-y-1"}>
      {count > 0 ? (
        <Button
          type="button"
          variant="ghost"
          size="sm"
          aria-label={`Ver ${count === 1 ? "o comprovante" : `os ${count} comprovantes`} da baixa de ${date}`}
          className={stack ? "max-md:h-11" : undefined}
          onClick={show}
        >
          {`Ver (${count})`}
        </Button>
      ) : null}
      {divergent ? (
        <Badge variant="warning">
          <TriangleAlert aria-hidden="true" />
          {DOCUMENT_TEXTS.divergence}
        </Badge>
      ) : null}
      {info.receipt_missing ? (
        <span className="flex items-center gap-1 text-warning">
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
          className={stack ? "max-md:h-11 max-md:w-full" : undefined}
          onClick={() => setAttaching(true)}
        >
          {DOCUMENT_TEXTS.attachReceipt}
        </Button>
      ) : null}
      {info.receipt_missing && full ? <span className="text-muted-foreground">{DOCUMENT_TEXTS.receiptLimit}</span> : null}
      {attaching ? (
        <AttachDocumentDialog
          open
          onOpenChange={(next) => !next && setAttaching(false)}
          target={{ kind: "settlement", id: settlement.id, label: `Baixa de ${date}`, dateLabel: date }}
          description={shortText(titleDescription)}
          existingCount={counted}
          onAttached={(created) => {
            if (created) focusDocumentView(created.id);
          }}
        />
      ) : null}
    </span>
  );
}
