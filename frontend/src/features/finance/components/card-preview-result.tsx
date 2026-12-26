"use client";

import { CircleCheck, TriangleAlert } from "lucide-react";
import type { ReactNode, Ref } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { Money } from "@/components/shared/formatted-values";
import { LINK_CLASS } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatCalendarDate } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import type { CardAccountBill, CardAccountConversion, CardAccountPayment, CardAccountPreview } from "../api/card-accounts";
import {
  CARD_PREVIEW_TEXTS as TEXTS,
  billsCountText,
  creditForNextText,
  creditLeftText,
  creditReceivedText,
  differenceText,
  firstMovementsText,
  paysBillText,
  undecidedBlockerText,
} from "../lib/card-preview-texts";

export type CardPreviewOutcome = {
  account: CardAccountPreview;
  conversion: CardAccountConversion;
  accountsBalance: number;
  openPayables: number;
};

function BlockerAction({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return (
    <button type="button" className={cn(LINK_CLASS, "text-foreground underline max-md:block max-md:min-h-11")} onClick={onClick}>
      {children}
    </button>
  );
}

function Blocker({
  blocker,
  outcome,
  onSeeMovements,
  onCheckDebt,
}: {
  blocker: string;
  outcome: CardPreviewOutcome;
  onSeeMovements: () => void;
  onCheckDebt: () => void;
}) {
  switch (blocker) {
    case "undecided":
      return (
        <>
          {undecidedBlockerText(outcome.account.undecided?.count ?? 0)}{" "}
          <BlockerAction onClick={onSeeMovements}>{TEXTS.seeMovements}</BlockerAction>
        </>
      );
    case "starting_credit":
      return TEXTS.startingCredit;
    case "credit_left":
      return creditLeftText(outcome.conversion.credit_left);
    case "difference": {
      const hasDebt = outcome.account.starting_debt > 0;
      return (
        <>
          {differenceText(outcome.conversion.difference, hasDebt)}{" "}
          {hasDebt ? <BlockerAction onClick={onCheckDebt}>{TEXTS.check}</BlockerAction> : null}
        </>
      );
    }
    default:
      return TEXTS.unknownBlocker;
  }
}

function Comparison({ outcome }: { outcome: CardPreviewOutcome }) {
  const rows = [
    [TEXTS.accountsBalance, outcome.accountsBalance, outcome.conversion.accounts_balance_after],
    [TEXTS.openPayables, outcome.openPayables, outcome.conversion.open_payables_after],
  ] as const;
  return (
    <div className="flex flex-col gap-2">
      <div className="rounded-lg border">
        <Table>
          <caption className="sr-only">{TEXTS.compareCaption}</caption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">
                <span className="sr-only">{TEXTS.figure}</span>
              </TableHead>
              <TableHead scope="col" className="text-right">
                {TEXTS.today}
              </TableHead>
              <TableHead scope="col" className="text-right">
                {TEXTS.withBills}
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map(([label, today, after]) => (
              <TableRow key={label}>
                <TableHead scope="row" className="h-auto py-2 whitespace-normal">
                  {label}
                </TableHead>
                <TableCell className="text-right">
                  <Money value={today} />
                </TableCell>
                <TableCell className="text-right font-medium">
                  <Money value={after} />
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
      <p className="text-sm text-muted-foreground">{TEXTS.compareNote}</p>
    </div>
  );
}

function BillCredits({ bill }: { bill: CardAccountBill }) {
  return (
    <>
      {bill.credit_in > 0 ? (
        <span className="block text-sm text-muted-foreground tabular-nums">{creditReceivedText(bill.credit_in)}</span>
      ) : null}
      {bill.credit_out > 0 ? (
        <span className="block text-sm text-muted-foreground tabular-nums">{creditForNextText(bill.credit_out)}</span>
      ) : null}
    </>
  );
}

const billHelper = createDataTableColumnHelper<CardAccountBill>();
const BILL_COLUMNS = billHelper.columns([
  billHelper.display({
    id: "closes",
    header: TEXTS.closes,
    cell: (info) => formatCalendarDate(info.row.original.closes_on),
  }),
  billHelper.display({
    id: "due",
    header: TEXTS.due,
    cell: (info) => formatCalendarDate(info.row.original.due_on),
  }),
  billHelper.display({
    id: "total",
    header: TEXTS.total,
    meta: { align: "right", className: "whitespace-normal" },
    cell: (info) => (
      <>
        <Money value={info.row.original.total} />
        <BillCredits bill={info.row.original} />
      </>
    ),
  }),
  billHelper.display({
    id: "paid",
    header: TEXTS.paid,
    meta: { align: "right" },
    cell: (info) => <Money value={info.row.original.paid} />,
  }),
  billHelper.display({
    id: "open",
    header: TEXTS.open,
    meta: { align: "right" },
    cell: (info) => <Money value={info.row.original.open_amount} />,
  }),
]);

function BillRow({ bill }: { bill: CardAccountBill }) {
  const amounts = [
    [TEXTS.total, bill.total],
    [TEXTS.paid, bill.paid],
    [TEXTS.open, bill.open_amount],
  ] as const;
  return (
    <div className="flex flex-col gap-1 text-sm">
      <span className="font-medium">{`${TEXTS.closes} ${formatCalendarDate(bill.closes_on)}`}</span>
      <span className="text-muted-foreground">{`${TEXTS.due} ${formatCalendarDate(bill.due_on)}`}</span>
      {amounts.map(([label, value]) => (
        <span key={label} className="flex justify-between gap-3">
          <span>{label}</span>
          <Money value={value} />
        </span>
      ))}
      <BillCredits bill={bill} />
    </div>
  );
}

const paymentHelper = createDataTableColumnHelper<CardAccountPayment>();
const PAYMENT_COLUMNS = paymentHelper.columns([
  paymentHelper.display({
    id: "date",
    header: TEXTS.date,
    cell: (info) => formatCalendarDate(info.row.original.paid_on),
  }),
  paymentHelper.display({
    id: "bill",
    header: TEXTS.bill,
    cell: (info) => paysBillText(info.row.original.bill_month),
  }),
  paymentHelper.display({
    id: "amount",
    header: TEXTS.amount,
    meta: { align: "right" },
    cell: (info) => <Money value={info.row.original.amount} />,
  }),
]);

function BillsAndPayments({
  outcome: { account, conversion },
  headingLevel,
}: {
  outcome: CardPreviewOutcome;
  headingLevel: 4 | 5;
}) {
  const paymentCount = account.payments?.count ?? 0;
  const Heading = headingLevel === 4 ? "h4" : "h5";
  return (
    <>
      {conversion.bills.length > 0 ? (
        <div className="flex flex-col gap-2">
          <Heading className="font-semibold">{TEXTS.bills}</Heading>
          <p className="text-sm">{billsCountText(conversion.bills.length, conversion.entries)}</p>
          <DataTable<CardAccountBill>
            caption={TEXTS.bills}
            columns={BILL_COLUMNS}
            data={conversion.bills}
            getRowId={(bill) => bill.month}
            isPending={false}
            empty={null}
            mobileRow={(bill) => <BillRow bill={bill} />}
          />
          <p className="text-sm text-muted-foreground">{TEXTS.oneInstallment}</p>
        </div>
      ) : null}
      {conversion.payments.length > 0 ? (
        <div className="flex flex-col gap-2">
          <Heading className="font-semibold">{TEXTS.payments}</Heading>
          <DataTable<CardAccountPayment>
            caption={TEXTS.payments}
            columns={PAYMENT_COLUMNS}
            data={conversion.payments}
            getRowId={(payment) => payment.transaction_id}
            isPending={false}
            empty={null}
            mobileRow={(payment) => (
              <div className="flex flex-col gap-1 text-sm">
                <span className="flex justify-between gap-3">
                  <span>{formatCalendarDate(payment.paid_on)}</span>
                  <Money value={payment.amount} />
                </span>
                <span className="text-muted-foreground">{paysBillText(payment.bill_month)}</span>
              </div>
            )}
          />
          {paymentCount > conversion.payments.length ? (
            <p className="text-sm">{firstMovementsText(conversion.payments.length, paymentCount)}</p>
          ) : null}
        </div>
      ) : null}
    </>
  );
}

export function CardPreviewResult({
  outcome,
  headingRef,
  onSeeMovements,
  onCheckDebt,
}: {
  outcome: CardPreviewOutcome;
  headingRef: Ref<HTMLHeadingElement>;
  onSeeMovements: () => void;
  onCheckDebt: () => void;
}) {
  const { conversion } = outcome;
  const Icon = conversion.convertible ? CircleCheck : TriangleAlert;
  const hasPreview = conversion.bills.length > 0 || conversion.payments.length > 0;
  return (
    <>
      <Alert variant={conversion.convertible ? "success" : "warning"} role="group">
        <Icon aria-hidden="true" />
        <AlertDescription className="flex flex-col gap-2">
          <h3
            ref={headingRef}
            tabIndex={-1}
            className="rounded-sm font-medium focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          >
            {conversion.convertible ? TEXTS.convertible : TEXTS.blocked}
          </h3>
          {conversion.convertible ? null : (
            <ul className="flex list-disc flex-col gap-1 pl-4">
              {(conversion.blockers.length > 0 ? conversion.blockers : ["unknown"]).map((blocker) => (
                <li key={blocker}>
                  <Blocker
                    blocker={blocker}
                    outcome={outcome}
                    onSeeMovements={onSeeMovements}
                    onCheckDebt={onCheckDebt}
                  />
                </li>
              ))}
            </ul>
          )}
        </AlertDescription>
      </Alert>
      {conversion.convertible ? <Comparison outcome={outcome} /> : null}
      {!conversion.convertible && hasPreview ? <h4 className="text-base font-semibold">{TEXTS.incomplete}</h4> : null}
      <BillsAndPayments outcome={outcome} headingLevel={conversion.convertible ? 4 : 5} />
    </>
  );
}
