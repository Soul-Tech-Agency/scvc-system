"use client";

import { Inbox } from "lucide-react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { TextLink } from "@/components/shared/text-link";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { errorMessage } from "@/lib/api/api-error";

import type { Transaction } from "@/features/finance/api/transactions";
import { PayrollLine } from "@/features/finance/components/payroll-line";

import { useMonthMovements } from "../api/period-close";
import { monthTransactionsPath } from "../lib/paths";
import { RECONCILIATION_TEXTS, formatShortDate } from "../lib/texts";
import { shortText } from "../../lib/text-limits";
import { Signed } from "./reconciliation-lists";

function signedAmount(transaction: Transaction): number {
  return transaction.direction === "out" ? -Math.abs(transaction.amount) : Math.abs(transaction.amount);
}

export function CashMovements({ accountId, month }: { accountId: string; month: string }) {
  const movements = useMonthMovements(accountId, month);
  const rows = movements.data?.data ?? [];
  const total = movements.data?.meta.total ?? rows.length;

  return (
    <section aria-labelledby="cash-movements" className="flex flex-col gap-3">
      <h2 id="cash-movements" className="text-base font-semibold">
        {RECONCILIATION_TEXTS.movements(month, total)}
      </h2>
      {movements.isPending ? (
        <div className="flex flex-col gap-2" aria-busy="true">
          {Array.from({ length: 4 }, (_, index) => (
            <Skeleton key={index} className="h-10 w-full" />
          ))}
        </div>
      ) : movements.isError ? (
        <ErrorAlert message={errorMessage(movements.error)} onRetry={() => void movements.refetch()} />
      ) : rows.length > 0 ? (
        <div className="surface">
          <Table className="max-md:block max-md:[&_tbody]:block max-md:[&_thead]:sr-only max-md:[&_tr]:flex max-md:[&_tr]:flex-wrap">
            <caption className="sr-only">{RECONCILIATION_TEXTS.movements(month, total)}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.date}
                </TableHead>
                <TableHead scope="col" className="bg-muted">
                  {RECONCILIATION_TEXTS.description}
                </TableHead>
                <TableHead scope="col" className="bg-muted text-right">
                  {RECONCILIATION_TEXTS.amount}
                </TableHead>
                <TableHead scope="col" className="bg-muted text-right">
                  {RECONCILIATION_TEXTS.balanceAfter}
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {rows.map((transaction) => (
                <TableRow key={transaction.id}>
                  <TableCell className="tabular-nums max-md:order-2">{formatShortDate(transaction.occurred_on)}</TableCell>
                  <TableCell className="whitespace-normal wrap-anywhere max-md:order-1 max-md:w-full">
                    {transaction.payroll_hidden ? <PayrollLine text={transaction.description} /> : shortText(transaction.description)}
                  </TableCell>
                  <TableCell className="text-right max-md:order-3 max-md:ml-auto">
                    <Signed value={signedAmount(transaction)} />
                  </TableCell>
                  <TableCell className="text-right text-muted-foreground max-md:order-4 max-md:w-full">
                    <Signed value={transaction.balance_after} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <EmptyState
          icon={Inbox}
          headingLevel={3}
          title={RECONCILIATION_TEXTS.noMovementsTitle(month)}
          description={RECONCILIATION_TEXTS.noMovementsText}
          action={<TextLink href={monthTransactionsPath(accountId, month)}>{RECONCILIATION_TEXTS.fullStatement}</TextLink>}
        />
      )}
      {movements.isSuccess && rows.length === 0 ? null : (
        <p className="text-sm">
          {total > rows.length ? (
            <>
              <span className="text-muted-foreground tabular-nums max-sm:block">
                {RECONCILIATION_TEXTS.partialList(rows.length, total)}
              </span>
              <span aria-hidden="true" className="text-muted-foreground max-sm:hidden">
                {" · "}
              </span>
            </>
          ) : null}
          <TextLink href={monthTransactionsPath(accountId, month)} className="max-sm:inline-flex max-sm:min-h-11 max-sm:items-center">
            {RECONCILIATION_TEXTS.fullStatement}
          </TextLink>
        </p>
      )}
    </section>
  );
}
