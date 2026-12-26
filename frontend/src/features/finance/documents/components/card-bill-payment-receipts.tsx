"use client";

import { useId, useRef, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";

import type { CardBillPayment } from "../../api/card-bills";
import { paymentText } from "../../lib/card-bill-texts";
import { useCardBillPaymentDocuments } from "../api/hooks";
import type { FinanceDocument } from "../api/types";
import { DOCUMENT_TEXTS, MAX_DOCUMENTS } from "../lib/labels";
import { AttachDocumentDialog, type AttachTarget } from "./attach-document-dialog";
import { DocumentItem, focusDocumentView, type DocumentContext } from "./document-item";

export function CardBillPaymentReceipts({
  payment,
  billTitle,
  companyId,
}: {
  payment: CardBillPayment;
  billTitle: string;
  companyId: string | undefined;
}) {
  const isOwner = useIsOwner();
  const canChange = useCan("settlement:create");
  const documents = useCardBillPaymentDocuments(payment.id, companyId, { enabled: !payment.documents_restricted });
  const [attaching, setAttaching] = useState(false);
  const headingId = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const dateLabel = formatCalendarDate(payment.paid_on);
  const label = paymentText(payment);
  const target: AttachTarget = { kind: "card_bill_payment", id: payment.id, label, dateLabel };
  const count = documents.data?.length ?? 0;
  const contextOf = (document: FinanceDocument): DocumentContext => ({
    attachTarget: target,
    unlinkTarget: { kind: "card_bill_payment", dateLabel },
    ownLink: document.card_bill_payments?.find((link) => link.card_bill_payment_id === payment.id) ?? null,
    canChange,
    isOwner,
    reversed: payment.reversed,
    settlementLabel: null,
  });

  return (
    <section aria-labelledby={headingId} className="flex flex-col items-start gap-2">
      <h3 id={headingId} ref={heading} tabIndex={-1} className="text-sm font-semibold wrap-anywhere">
        {label}
      </h3>
      {payment.documents_restricted ? (
        <p className="text-sm text-muted-foreground">{DOCUMENT_TEXTS.paymentRestricted}</p>
      ) : documents.isPending ? (
        <Skeleton className="h-18 w-3/5" />
      ) : documents.isLoadingError ? (
        <ErrorAlert message={errorMessage(documents.error)} onRetry={() => void documents.refetch()} />
      ) : (
        <>
          {count === 0 ? (
            <p className="text-sm text-muted-foreground">{DOCUMENT_TEXTS.noneInPayment}</p>
          ) : (
            <ul aria-labelledby={headingId} className="flex w-full flex-col gap-3">
              {documents.data.map((document) => (
                <DocumentItem
                  key={document.id}
                  document={document}
                  context={contextOf(document)}
                  onChanged={(next) => {
                    if (next) focusDocumentView(next.id);
                    else heading.current?.focus();
                  }}
                />
              ))}
            </ul>
          )}
          {canChange && !payment.reversed ? (
            count >= MAX_DOCUMENTS ? (
              <p className="text-sm text-muted-foreground">{DOCUMENT_TEXTS.paymentLimit}</p>
            ) : (
              <Button
                type="button"
                variant="outline"
                size="sm"
                aria-label={`${DOCUMENT_TEXTS.attachReceipt} ao pagamento de ${dateLabel}`}
                className="max-md:h-11 max-md:w-full"
                onClick={() => setAttaching(true)}
              >
                {DOCUMENT_TEXTS.attachReceipt}
              </Button>
            )
          ) : null}
        </>
      )}
      {attaching ? (
        <AttachDocumentDialog
          open
          onOpenChange={(next) => !next && setAttaching(false)}
          target={target}
          description={billTitle}
          existingCount={count}
          onAttached={(created) => {
            if (created) focusDocumentView(created.id);
          }}
        />
      ) : null}
    </section>
  );
}
