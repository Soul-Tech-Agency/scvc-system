"use client";

import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useEffect, useRef, useState } from "react";

import { Money } from "@/components/shared/formatted-values";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useCan } from "@/lib/account/active-company-context";

import type { PaidAtOldAmount, PaidMonth } from "../api/salary-change";
import {
  NEW_PAYMENT_PATH,
  PAID_DIALOG,
  formatMonthLabel,
  paidDescription,
  paidListAsText,
  severalText,
  totalText,
} from "../lib/salary-change";

const COPIED_MS = 3_000;

export type PaidMonthsResult = {
  firstName: string;
  amount: number;
  startMonth: string;
  paid: PaidAtOldAmount;
};

function PaidLine({ month }: { month: PaidMonth }) {
  const label = formatMonthLabel(month.reference_month);
  if (month.several_salaries) {
    return (
      <li className="flex flex-col gap-1">
        <span>{`Salário ${label}`}</span>
        <span className="flex items-start gap-2 text-sm">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warning" />
          {severalText(month)}
        </span>
      </li>
    );
  }
  return (
    <li className="flex flex-col gap-0.5 sm:block">
      <span>{`Salário ${label}: `}</span>
      <span className="tabular-nums">
        {"pago "}
        <Money value={month.paid_amount ?? 0} />
        {" · "}
      </span>
      <span className="font-medium tabular-nums">
        {"faltam "}
        <Money value={month.missing_amount ?? 0} />
      </span>
    </li>
  );
}

export function PaidMonthsDialog({
  result,
  onDone,
}: {
  result: PaidMonthsResult | null;
  onDone: () => void;
}) {
  const canRegister = useCan("employee_payment:create");
  const title = useRef<HTMLHeadingElement>(null);
  const [copied, setCopied] = useState(false);
  const timer = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    },
    [],
  );

  const description = result ? paidDescription(result.firstName, result.amount, result.startMonth) : "";

  const copy = async () => {
    if (!result) return;
    try {
      await navigator.clipboard.writeText(paidListAsText(description, result.paid));
    } catch {
      return;
    }
    setCopied(true);
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => setCopied(false), COPIED_MS);
  };

  return (
    <Dialog open={result !== null} onOpenChange={(open) => (open ? undefined : onDone())}>
      <DialogContent
        className="flex max-h-[calc(100svh-2rem)] flex-col max-sm:w-[calc(100%-2rem)] sm:max-w-md"
        onOpenAutoFocus={(event) => {
          event.preventDefault();
          title.current?.focus();
        }}
      >
        <DialogHeader>
          <DialogTitle ref={title} tabIndex={-1} className="outline-none">
            {PAID_DIALOG.title}
          </DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        {result ? (
          <div className="flex min-h-0 flex-col gap-3 overflow-y-auto">
            <ul aria-label={PAID_DIALOG.listLabel} className="flex flex-col gap-2 text-sm">
              {result.paid.months.map((month) => (
                <PaidLine key={month.reference_month} month={month} />
              ))}
            </ul>
            {result.paid.total_missing > 0 ? (
              <p className="border-t pt-3 text-sm font-medium tabular-nums">{totalText(result.paid.total_missing)}</p>
            ) : null}
            <p className="text-sm">{PAID_DIALOG.nothingLaunched}</p>
            <p className="text-sm text-muted-foreground">{PAID_DIALOG.onlyNow}</p>
          </div>
        ) : null}
        <p role="status" className="sr-only">
          {copied ? PAID_DIALOG.copiedStatus : ""}
        </p>
        <DialogFooter className="max-sm:[&>*]:h-11 max-sm:[&>*]:w-full">
          <Button type="button" variant="outline" onClick={() => void copy()}>
            {copied ? PAID_DIALOG.copied : PAID_DIALOG.copy}
          </Button>
          {canRegister ? (
            <Button asChild variant="outline">
              <Link href={NEW_PAYMENT_PATH}>{PAID_DIALOG.register}</Link>
            </Button>
          ) : null}
          <Button type="button" onClick={onDone}>
            {PAID_DIALOG.done}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
