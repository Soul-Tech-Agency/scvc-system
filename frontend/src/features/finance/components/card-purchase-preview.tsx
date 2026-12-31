"use client";

import { TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage } from "@/lib/api/api-error";
import { closedMonthText } from "@/lib/month";
import { useDebouncedCallback } from "@/lib/use-debounced-callback";

import { useCardPurchaseBills } from "../api/card-bills";
import {
  CARD_TEXTS,
  chargeReopensBillText,
  entersBillText,
  laterBillReopensText,
  purchaseBillText,
  reopensBillText,
} from "../lib/card-texts";

function Warning({ text }: { text: string }) {
  return (
    <Alert variant="warning" role="note">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{text}</AlertDescription>
    </Alert>
  );
}

export function CardPurchasePreview({
  cardId,
  available,
  amount,
  settledOn,
  installments,
  companyId,
  isCharge = false,
}: {
  cardId: string;
  available: number | null;
  amount: number;
  settledOn: string;
  installments: number;
  companyId: string | undefined;
  isCharge?: boolean;
}) {
  const paidText = isCharge ? chargeReopensBillText : reopensBillText;
  const [asked, setAsked] = useState({ amount, settled_on: settledOn, installments });
  const { run: ask } = useDebouncedCallback(setAsked, 300);
  useEffect(() => {
    ask({ amount, settled_on: settledOn, installments });
  }, [ask, amount, settledOn, installments]);
  const preview = useCardPurchaseBills(cardId, asked, companyId);
  const stale = asked.amount !== amount || asked.settled_on !== settledOn || asked.installments !== installments;
  const bills = preview.data?.bills ?? [];
  const warnsPaid = (bill: (typeof bills)[number]) =>
    bill.paid && bill.open_amount !== 0 && preview.data?.refused === false;
  return (
    <div aria-live="polite" className="flex flex-col gap-2 text-sm">
      {preview.isError ? (
        <ErrorAlert message={errorMessage(preview.error)} onRetry={() => void preview.refetch()} />
      ) : preview.isPending || stale ? (
        <Skeleton className="h-5 w-3/4" />
      ) : (
        <>
          {bills.length === 1 ? (
            <p>{entersBillText(bills[0].due_on)}</p>
          ) : (
            <ul
              aria-label={CARD_TEXTS.purchaseBills}
              tabIndex={0}
              className="flex max-h-64 flex-col gap-1 overflow-y-auto rounded-sm tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
              {bills.map((bill) => (
                <li key={bill.installment} className="flex flex-col gap-1">
                  {purchaseBillText(bill.installment, bills.length, bill.due_on, bill.amount)}
                  {warnsPaid(bill) ? <Warning text={paidText(bill.open_amount)} /> : null}
                </li>
              ))}
            </ul>
          )}
          {bills.length === 1 && warnsPaid(bills[0]) ? (
            <Warning text={paidText(bills[0].open_amount)} />
          ) : null}
          {preview.data.refused ? (
            <Warning text={closedMonthText(asked.settled_on.slice(0, 7))} />
          ) : (
            preview.data.reopened.map((bill) => <Warning key={bill.due_on} text={laterBillReopensText(bill)} />)
          )}
        </>
      )}
      {available !== null && amount > available ? <Warning text={CARD_TEXTS.overLimit} /> : null}
    </div>
  );
}
