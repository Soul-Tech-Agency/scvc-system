"use client";

import { Info } from "lucide-react";
import { useId } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage } from "@/lib/api/api-error";
import type { NumberFieldValue } from "@/lib/form-schemas";
import { monthEnd } from "@/lib/month";

import { useBillToClose } from "../api/period-close";
import type { BillToClose, Reconciliation } from "../api/types";
import { BILL_TEXTS } from "../lib/texts";
import { shortText } from "../../lib/text-limits";

export type PrintedTotal = { amount: NumberFieldValue; inCredit: boolean };

export const NO_PRINTED_TOTAL: PrintedTotal = { amount: null, inCredit: false };

export function printedCents({ amount, inCredit }: PrintedTotal): number | null {
  if (typeof amount !== "number") return null;
  return inCredit && amount !== 0 ? -amount : amount;
}

function NotPrinted({ bill }: { bill: BillToClose }) {
  const last = monthEnd(bill.month);
  const dueOn = bill.not_printed_due_on;
  return (
    <>
      <Alert variant="info" role="note">
        <Info aria-hidden="true" />
        <AlertDescription>
          {bill.not_printed.length > 0 && dueOn
            ? BILL_TEXTS.notPrinted(bill.closes_on, last, dueOn)
            : BILL_TEXTS.nothingNotPrinted(bill.closes_on, last)}
        </AlertDescription>
      </Alert>
      {bill.not_printed.length > 0 ? (
        <div className="flex flex-col surface">
          <ul aria-label={BILL_TEXTS.notPrintedCaption} className="flex flex-col divide-y">
            {bill.not_printed.map((line) => (
              <li
                key={`${line.entry_id}-${line.installment}`}
                className="flex items-start justify-between gap-3 px-3 py-2 text-sm"
              >
                <span className="flex min-w-0 flex-col">
                  <span className="wrap-anywhere">{shortText(line.description)}</span>
                  {line.occurred_on ? (
                    <span className="text-muted-foreground">
                      <DateTime value={line.occurred_on} format="date" />
                    </span>
                  ) : null}
                </span>
                <Money value={line.amount} />
              </li>
            ))}
          </ul>
          <p className="flex justify-between gap-3 border-t px-3 py-2 text-sm font-semibold">
            <span>{BILL_TEXTS.notPrintedTotal}</span>
            <Money value={bill.not_printed_total} />
          </p>
        </div>
      ) : null}
    </>
  );
}

function TypedTotal({
  accountId,
  month,
  printed,
  onChange,
}: {
  accountId: string;
  month: string;
  printed: PrintedTotal;
  onChange: (printed: PrintedTotal) => void;
}) {
  const id = useId();
  const bill = useBillToClose(accountId, month);
  return (
    <>
      <div className="flex max-w-md flex-col gap-2">
        <Label htmlFor={`${id}-total`}>{BILL_TEXTS.total(month)}</Label>
        <MoneyInput
          id={`${id}-total`}
          value={printed.amount}
          onChange={(amount) => onChange({ ...printed, amount })}
          aria-required
          aria-describedby={`${id}-help`}
          className="max-md:h-11"
        />
        <p id={`${id}-help`} className="text-sm text-muted-foreground">
          {BILL_TEXTS.totalHelp}
        </p>
        <div className="flex min-h-11 items-center gap-2">
          <Checkbox
            id={`${id}-credit`}
            checked={printed.inCredit}
            onCheckedChange={(checked) => onChange({ ...printed, inCredit: checked === true })}
          />
          <Label htmlFor={`${id}-credit`} className="font-normal">
            {BILL_TEXTS.inCredit}
          </Label>
        </div>
      </div>
      {bill.isPending ? (
        <Skeleton className="h-16" />
      ) : bill.isError ? (
        <ErrorAlert message={errorMessage(bill.error)} onRetry={() => void bill.refetch()} />
      ) : (
        <>
          {bill.data.credit_in > 0 ? <p className="text-sm">{BILL_TEXTS.creditIn(bill.data.credit_in)}</p> : null}
          <NotPrinted bill={bill.data} />
        </>
      )}
    </>
  );
}

export function CardBillClosing({
  data,
  accountId,
  month,
  isOwner,
  printed,
  onChange,
}: {
  data: Reconciliation;
  accountId: string;
  month: string;
  isOwner: boolean;
  printed: PrintedTotal;
  onChange: (printed: PrintedTotal) => void;
}) {
  const compared = data.close?.compared_balance_cents ?? null;
  return (
    <section aria-labelledby="fatura-impressa" className="flex flex-col gap-3">
      <h2 id="fatura-impressa" className="text-base font-semibold">
        {BILL_TEXTS.section}
      </h2>
      {data.state === "closed" ? (
        compared === null ? null : <p className="tabular-nums">{BILL_TEXTS.summary(compared)}</p>
      ) : isOwner ? (
        <TypedTotal accountId={accountId} month={month} printed={printed} onChange={onChange} />
      ) : (
        <p className="text-sm text-muted-foreground">{BILL_TEXTS.ownerTypes}</p>
      )}
    </section>
  );
}
