"use client";

import { TriangleAlert, Undo2 } from "lucide-react";
import { useRef, useState, type ReactNode, type RefObject } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { errorMessage } from "@/lib/api/api-error";
import { usePageError } from "@/lib/page-hold";
import { cn } from "@/lib/utils";

import {
  printedTotal,
  useCardBill,
  type CardBill,
  type CardBillCarry,
  type CardBillDetail,
  type CardBillLine,
  type CardBillPayment,
} from "../api/card-bills";
import { useCard } from "../api/cards";
import { DOCUMENT_TEXTS } from "../documents/lib/labels";
import { CARD_BILL_TEXTS, billTitle, installmentText, paidOfText, undoPaymentLabel } from "../lib/card-bill-texts";
import { CARD_ENTRY_TEXTS, carriedText, lineActionsLabel, shiftText } from "../lib/card-entry-texts";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS, cardBillsPath, titlePath } from "../lib/paths";
import { CardBillPaymentReceipts } from "../documents/components/card-bill-payment-receipts";
import {
  IntercompanyRefundDialog,
  ReverseIntercompanyRefundDialog,
} from "../shared-accounts/components/intercompany-refund-dialogs";
import { ReverseIntercompanyDialog } from "../shared-accounts/components/reverse-intercompany-dialog";
import {
  receivableSettlementHref,
  transactionDescription,
  type IntercompanyTransactionLabel,
  type RefundRef,
} from "../shared-accounts/intercompany";
import { REFUND_TEXTS, REVERSE_TEXTS, accountCardReverseDescription, accountReverseTitle } from "../shared-accounts/texts";
import { shortText } from "../lib/text-limits";
import { AddCardEntry } from "./add-card-entry";
import { CardBillStateBadge } from "./card-bill-parts";
import { CardBillPaymentDialog, UndoCardBillPaymentDialog } from "./card-bill-payment-dialog";
import {
  CardRefundDialog,
  CarryCardBillDialog,
  MoveCardEntryDialog,
  ReverseCardEntryDialog,
  type EntryMove,
  type EntryToReverse,
} from "./card-entry-dialogs";
import { BlocksSkeleton, TitleSkeleton } from "./detail-parts";
import { RowActions, type RowAction } from "./row-actions";

const TRAIL = [{ label: "Contas a pagar", href: FINANCE_PATHS.payables }] as const;

function Section({
  id,
  title,
  headingRef,
  children,
}: {
  id: string;
  title: string;
  headingRef?: RefObject<HTMLHeadingElement | null>;
  children: ReactNode;
}) {
  return (
    <section aria-labelledby={id} className="flex flex-col gap-3">
      <h2
        id={id}
        ref={headingRef}
        tabIndex={-1}
        className="rounded-sm text-lg font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
      >
        {title}
      </h2>
      {children}
    </section>
  );
}

function Carries({
  carries,
  onReverse,
}: {
  carries: CardBillCarry[];
  onReverse: ((carry: CardBillCarry) => void) | null;
}) {
  if (carries.length === 0) return null;
  return (
    <ul className="flex flex-col gap-2 text-sm">
      {carries.map((carry) => {
        const text = carriedText(carry);
        return (
          <li key={carry.entry_id} className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <span className={cn("tabular-nums", carry.reversed && "text-muted-foreground line-through")}>{text}</span>
            {carry.reversed ? (
              <StatusBadge variant="secondary" icon={Undo2} label={CARD_BILL_TEXTS.reversedPayment} />
            ) : onReverse ? (
              <Button
                type="button"
                variant="ghost"
                size="sm"
                aria-label={`${CARD_ENTRY_TEXTS.reverse} ${text}`}
                className="max-md:h-11"
                onClick={() => onReverse(carry)}
              >
                {CARD_ENTRY_TEXTS.reverse}
              </Button>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}

function About({
  bill,
  headingRef,
  children,
}: {
  bill: CardBill;
  headingRef: RefObject<HTMLHeadingElement | null>;
  children: ReactNode;
}) {
  const total = printedTotal(bill);
  return (
    <Section id="a-fatura" title={CARD_BILL_TEXTS.about} headingRef={headingRef}>
      <LabeledValueList>
        <LabeledValue label={CARD_BILL_TEXTS.closing} value={<DateTime value={bill.closes_on} format="date" />} />
        <LabeledValue label={CARD_BILL_TEXTS.due} value={<DateTime value={bill.due_on} format="date" />} />
        {bill.credit_in === 0 ? null : (
          <>
            <LabeledValue label={CARD_BILL_TEXTS.purchases} value={<Money value={bill.total} />} />
            <LabeledValue label={CARD_BILL_TEXTS.creditIn} value={<Money value={bill.credit_in} />} />
          </>
        )}
        <LabeledValue label={CARD_BILL_TEXTS.total} value={<Money value={total} />} />
        <LabeledValue
          label={CARD_BILL_TEXTS.paid}
          value={
            bill.paid > 0 && bill.open_amount > 0 ? (
              <span className="tabular-nums">{paidOfText(bill.paid, total)}</span>
            ) : (
              <Money value={bill.paid} />
            )
          }
        />
        <LabeledValue label={CARD_BILL_TEXTS.open} value={<Money value={bill.open_amount} />} />
      </LabeledValueList>
      {children}
    </Section>
  );
}

function withPayer(line: CardBillLine): CardBillLine {
  return line.kind === "purchase"
    ? { ...line, description: transactionDescription(line.description, line.intercompany ?? null) }
    : line;
}

function LineDescription({ line }: { line: CardBillLine }) {
  const moved = line.reversed ? null : shiftText(line.shift);
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1 wrap-anywhere">
      {line.title_id ? (
        <TextLink href={titlePath(line.title_id, line.kind === "credit" ? "in" : "out")}>{shortText(line.description)}</TextLink>
      ) : (
        shortText(line.description)
      )}
      {line.installments > 1 ? (
        <span className="text-sm text-muted-foreground tabular-nums">
          {installmentText(line.installment, line.installments)}
        </span>
      ) : null}
      {line.intercompany && line.kind === "purchase" && !line.reversed ? (
        <TextLink href={receivableSettlementHref(line.intercompany.payment_id)} className="text-sm">
          {REVERSE_TEXTS.seeReceivable}
        </TextLink>
      ) : null}
      {moved ? <span className="text-sm text-muted-foreground">{moved}</span> : null}
      {line.reversed ? <StatusBadge variant="secondary" icon={Undo2} label={CARD_BILL_TEXTS.reversedLine} /> : null}
    </span>
  );
}

function ListedMoney({ value, reversed }: { value: number; reversed: boolean }) {
  return (
    <span className={cn(reversed && "text-muted-foreground line-through")}>
      <Money value={value} />
    </span>
  );
}

function OptionalDate({ value }: { value: string | null }) {
  return value ? <DateTime value={value} format="date" /> : <EmptyValue />;
}

function Lines({
  lines,
  actionsOf,
}: {
  lines: CardBillLine[] | null;
  actionsOf: (line: CardBillLine) => RowAction[];
}) {
  if (lines === null) return <p className="text-sm text-muted-foreground">{CARD_BILL_TEXTS.linesHidden}</p>;
  if (lines.length === 0) return <p className="text-sm text-muted-foreground">{CARD_BILL_TEXTS.noLines}</p>;
  const withActions = lines.some((line) => actionsOf(line).length > 0);
  const menu = (line: CardBillLine) => (
    <RowActions label={lineActionsLabel(line.description)} actions={actionsOf(line)} />
  );
  const helper = createDataTableColumnHelper<CardBillLine>();
  const columns = helper.columns([
    helper.display({
      id: "date",
      header: CARD_BILL_TEXTS.date,
      cell: (info) => <OptionalDate value={info.row.original.occurred_on} />,
    }),
    helper.display({
      id: "description",
      header: CARD_BILL_TEXTS.description,
      meta: { className: "whitespace-normal" },
      cell: (info) => <LineDescription line={info.row.original} />,
    }),
    helper.display({
      id: "amount",
      header: CARD_BILL_TEXTS.amount,
      meta: { align: "right" },
      cell: (info) => <ListedMoney value={info.row.original.amount} reversed={info.row.original.reversed} />,
    }),
    ...(withActions
      ? [
          helper.display({
            id: "actions",
            header: "Ações",
            meta: { align: "right" as const, hiddenHeader: true },
            cell: (info) => menu(info.row.original),
          }),
        ]
      : []),
  ]);
  return (
    <>
      <DataTable<CardBillLine>
        caption={CARD_BILL_TEXTS.linesCaption}
        columns={columns}
        data={lines}
        getRowId={(line) => `${line.entry_id}-${line.installment}`}
        isPending={false}
        empty={null}
        mobileRow={(line) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1">
              <LineDescription line={line} />
              <span className="text-sm text-muted-foreground">
                <OptionalDate value={line.occurred_on} />
              </span>
            </div>
            <span className="flex flex-col items-end">
              <ListedMoney value={line.amount} reversed={line.reversed} />
              {menu(line)}
            </span>
          </div>
        )}
      />
      {lines.some((line) => line.reversed) ? (
        <p className="text-sm text-muted-foreground">{CARD_BILL_TEXTS.reversedNote}</p>
      ) : null}
    </>
  );
}

function PaymentState({ payment }: { payment: CardBillPayment }) {
  if (payment.reversed) {
    return <StatusBadge variant="secondary" icon={Undo2} label={CARD_BILL_TEXTS.reversedPayment} />;
  }
  if (!payment.missing_receipt) return null;
  return <StatusBadge variant="warning" icon={TriangleAlert} label={DOCUMENT_TEXTS.noReceipt} />;
}

function Payments({
  payments,
  onUndo,
}: {
  payments: CardBillPayment[];
  onUndo: ((payment: CardBillPayment) => void) | null;
}) {
  if (payments.length === 0) return <p className="text-sm text-muted-foreground">{CARD_BILL_TEXTS.noPayments}</p>;
  const undoButton = (payment: CardBillPayment) =>
    onUndo && !payment.reversed ? (
      <Button
        type="button"
        variant="ghost"
        size="sm"
        aria-label={undoPaymentLabel(payment.paid_on)}
        className="max-md:h-11"
        onClick={() => onUndo(payment)}
      >
        {CARD_BILL_TEXTS.undo}
      </Button>
    ) : null;
  const helper = createDataTableColumnHelper<CardBillPayment>();
  const columns = helper.columns([
    helper.display({
      id: "date",
      header: CARD_BILL_TEXTS.date,
      cell: (info) => <DateTime value={info.row.original.paid_on} format="date" />,
    }),
    helper.display({
      id: "account",
      header: CARD_BILL_TEXTS.account,
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-wrap items-center gap-2">
          {info.row.original.account_name}
          <PaymentState payment={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "amount",
      header: CARD_BILL_TEXTS.amount,
      meta: { align: "right" },
      cell: (info) => <ListedMoney value={info.row.original.amount} reversed={info.row.original.reversed} />,
    }),
    helper.display({
      id: "interest",
      header: CARD_BILL_TEXTS.interest,
      meta: { align: "right" },
      cell: (info) => <ListedMoney value={info.row.original.interest} reversed={info.row.original.reversed} />,
    }),
    ...(onUndo
      ? [
          helper.display({
            id: "actions",
            header: "Ações",
            meta: { align: "right" as const, hiddenHeader: true },
            cell: (info) => undoButton(info.row.original),
          }),
        ]
      : []),
  ]);
  return (
    <DataTable<CardBillPayment>
      caption={CARD_BILL_TEXTS.paymentsCaption}
      columns={columns}
      data={payments}
      getRowId={(payment) => payment.id}
      isPending={false}
      empty={null}
      mobileRow={(payment) => (
        <div className="flex items-start justify-between gap-3">
          <div className="flex min-w-0 flex-col items-start gap-1">
            <DateTime value={payment.paid_on} format="date" />
            <span className="text-sm text-muted-foreground wrap-anywhere">{payment.account_name}</span>
            <PaymentState payment={payment} />
          </div>
          <span className="flex flex-col items-end">
            <ListedMoney value={payment.amount} reversed={payment.reversed} />
            {payment.interest > 0 ? (
              <span className="text-sm text-muted-foreground">
                {`${CARD_BILL_TEXTS.interest} `}
                <Money value={payment.interest} />
              </span>
            ) : null}
            {undoButton(payment)}
          </span>
        </div>
      )}
    />
  );
}

function BillView({ detail, companyId }: { detail: CardBillDetail; companyId: string | undefined }) {
  const { bill, payments, carries } = detail;
  const lines = detail.lines?.map(withPayer) ?? null;
  const isOwner = useIsOwner();
  const canPay = useCan("settlement:create");
  const canUndo = useCan("settlement:delete");
  const canReadReceipts = useCan("settlement:read");
  const canReadCard = useCan("account:read");
  const canRefund = useCan("transaction:create") && CREDIT_CARDS_OFFERED;
  const canSeePayroll = useCan("payroll:read");
  const canReverseMoney = useCan("transaction:delete") && CREDIT_CARDS_OFFERED;
  const canMove = useCan("settlement:update") && CREDIT_CARDS_OFFERED;
  const changesCard = canRefund || canReverseMoney || canMove;
  const card = useCard(bill.card_id, {
    enabled: canReadCard && (changesCard || (canUndo && payments.length > 0)),
    companyId,
  });
  const cardRemoved = isNotFound(card.error);
  const [refunding, setRefunding] = useState<CardBillLine | null>(null);
  const [refundOpen, setRefundOpen] = useState(false);
  const [moving, setMoving] = useState<EntryMove | null>(null);
  const [moveOpen, setMoveOpen] = useState(false);
  const [reversing, setReversing] = useState<EntryToReverse | null>(null);
  const [reverseOpen, setReverseOpen] = useState(false);
  const [carryOpen, setCarryOpen] = useState(false);
  const [paymentToReverse, setPaymentToReverse] = useState<IntercompanyTransactionLabel | null>(null);
  const [reversePaymentOpen, setReversePaymentOpen] = useState(false);
  const [sharedRefund, setSharedRefund] = useState<{ payment: IntercompanyTransactionLabel; description: string } | null>(null);
  const [sharedRefundOpen, setSharedRefundOpen] = useState(false);
  const [refundToReverse, setRefundToReverse] = useState<RefundRef | null>(null);
  const [reverseRefundOpen, setReverseRefundOpen] = useState(false);
  const aboutHeading = useRef<HTMLHeadingElement>(null);
  const linesHeading = useRef<HTMLHeadingElement>(null);
  const [paying, setPaying] = useState(false);
  const [undoing, setUndoing] = useState<CardBillPayment | null>(null);
  const [confirming, setConfirming] = useState(false);
  const paymentsHeading = useRef<HTMLHeadingElement>(null);
  const changed = useRef(false);
  const markChanged = () => {
    changed.current = true;
  };
  const focusAfterChange = (event: Event, heading: RefObject<HTMLHeadingElement | null>) => {
    if (!changed.current) return;
    changed.current = false;
    event.preventDefault();
    heading.current?.focus();
  };
  const reverse = (entry: EntryToReverse) => {
    setReversing(entry);
    setReverseOpen(true);
  };
  const move = (line: CardBillLine, step: EntryMove["step"]) => {
    setMoving({ line, step });
    setMoveOpen(true);
  };
  const actionsOf = (line: CardBillLine): RowAction[] => {
    if (line.reversed || cardRemoved) return [];
    const bought = line.kind === "purchase" || line.kind === "charge";
    const hiddenPayroll = line.payroll && !canSeePayroll;
    const movable = canMove && !hiddenPayroll && (bought || line.kind === "credit");
    const { intercompany } = line;
    const reversible = line.kind === "carry" ? canMove : canReverseMoney && !hiddenPayroll && !intercompany && line.settlement_id === null && (bought || line.kind === "credit");
    return [
      ...(canRefund && bought && !hiddenPayroll && !intercompany
        ? [
            {
              kind: "select" as const,
              label: CARD_ENTRY_TEXTS.refund,
              onSelect: () => {
                setRefunding(line);
                setRefundOpen(true);
              },
            },
          ]
        : []),
      ...(movable && line.shift < 1
        ? [{ kind: "select" as const, label: CARD_ENTRY_TEXTS.moveNext, onSelect: () => move(line, 1) }]
        : []),
      ...(movable && line.shift > -1
        ? [{ kind: "select" as const, label: CARD_ENTRY_TEXTS.movePrevious, onSelect: () => move(line, -1) }]
        : []),
      ...(reversible
        ? [
            {
              kind: "destructive" as const,
              label: CARD_ENTRY_TEXTS.reverse,
              onSelect: () => reverse({ entryId: line.entry_id, kind: line.kind, title: line.description }),
            },
          ]
        : []),
      ...(intercompany && line.kind === "purchase" && isOwner && CREDIT_CARDS_OFFERED
        ? [
            {
              kind: "select" as const,
              label: REFUND_TEXTS.register,
              onSelect: () => {
                setSharedRefund({
                  payment: intercompany,
                  description: detail.lines?.find((each) => each.entry_id === line.entry_id)?.description ?? "",
                });
                setSharedRefundOpen(true);
              },
            },
          ]
        : []),
      ...(intercompany?.refund_id && isOwner && CREDIT_CARDS_OFFERED
        ? [
            {
              kind: "destructive" as const,
              label: REFUND_TEXTS.reverse,
              onSelect: () => {
                setRefundToReverse({
                  id: intercompany.refund_id ?? "",
                  paymentId: intercompany.payment_id,
                  date: line.occurred_on ?? "",
                  amount: line.amount,
                  company: intercompany.company_name,
                });
                setReverseRefundOpen(true);
              },
            },
          ]
        : []),
      ...(intercompany && line.kind === "purchase" && isOwner && CREDIT_CARDS_OFFERED
        ? [
            {
              kind: "destructive" as const,
              label: REVERSE_TEXTS.reverseItem,
              onSelect: () => {
                setPaymentToReverse(intercompany);
                setReversePaymentOpen(true);
              },
            },
          ]
        : []),
    ];
  };
  const focusPayments = (event: Event) => focusAfterChange(event, paymentsHeading);
  const focusLines = (event: Event) => focusAfterChange(event, linesHeading);
  const focusAbout = (event: Event) => focusAfterChange(event, aboutHeading);
  const canCarry = canMove && !cardRemoved && bill.state !== "open" && bill.open_amount > 0;
  const title = billTitle(bill.card_name, bill.due_on);
  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8">
      <DocumentTitle title={title} />
      <PageHeader
        className="pb-0"
        title={title}
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={CARD_BILL_TEXTS.single} />}
        badges={<CardBillStateBadge state={bill.state} />}
        actions={
          <>
            {canCarry ? (
              <Button
                type="button"
                variant="outline"
                className="max-sm:w-full"
                onClick={() => setCarryOpen(true)}
              >
                {CARD_ENTRY_TEXTS.carry}
              </Button>
            ) : null}
            {canPay && bill.open_amount > 0 ? (
              <Button type="button" className="max-sm:w-full" onClick={() => setPaying(true)}>
                {CARD_BILL_TEXTS.pay}
              </Button>
            ) : null}
          </>
        }
      />
      <About bill={bill} headingRef={aboutHeading}>
        <Carries
          carries={carries}
          onReverse={
            canMove && !cardRemoved
              ? (carry) => reverse({ entryId: carry.entry_id, kind: "carry", title: carriedText(carry) })
              : null
          }
        />
      </About>
      <Section id="lancamentos" title={CARD_BILL_TEXTS.lines} headingRef={linesHeading}>
        <Lines lines={lines} actionsOf={actionsOf} />
        {cardRemoved ? null : (
          <AddCardEntry
            card={{ id: bill.card_id, name: bill.card_name }}
            companyId={companyId}
            onDone={markChanged}
            onCloseAutoFocus={focusLines}
          />
        )}
      </Section>
      <Section id="pagamentos" title={CARD_BILL_TEXTS.payments} headingRef={paymentsHeading}>
        <Payments
          payments={payments}
          onUndo={
            canUndo && !cardRemoved
              ? (payment) => {
                  setUndoing(payment);
                  setConfirming(true);
                }
              : null
          }
        />
      </Section>
      {canReadReceipts && payments.length > 0 ? (
        <Section id="comprovantes" title={CARD_BILL_TEXTS.receipts}>
          {payments.map((payment) => (
            <CardBillPaymentReceipts key={payment.id} payment={payment} billTitle={title} companyId={companyId} />
          ))}
        </Section>
      ) : null}
      <TextLink href={cardBillsPath(bill.card_id)} className="self-start">
        {CARD_BILL_TEXTS.see}
      </TextLink>
      <CardBillPaymentDialog
        bill={bill}
        companyId={companyId}
        open={paying}
        onOpenChange={setPaying}
        onPaid={markChanged}
        onCloseAutoFocus={focusPayments}
      />
      <UndoCardBillPaymentDialog
        payment={undoing}
        companyId={companyId}
        open={confirming}
        onOpenChange={setConfirming}
        onUndone={markChanged}
        onCloseAutoFocus={focusPayments}
      />
      <CardRefundDialog
        card={{ id: bill.card_id, name: bill.card_name }}
        line={refunding}
        companyId={companyId}
        open={refundOpen && refunding !== null}
        onOpenChange={setRefundOpen}
        onDone={markChanged}
        onCloseAutoFocus={focusLines}
      />
      <MoveCardEntryDialog
        moving={moving}
        companyId={companyId}
        open={moveOpen}
        onOpenChange={setMoveOpen}
        onDone={markChanged}
        onCloseAutoFocus={focusLines}
      />
      <ReverseCardEntryDialog
        entry={reversing}
        companyId={companyId}
        open={reverseOpen}
        onOpenChange={setReverseOpen}
        onDone={markChanged}
        onCloseAutoFocus={focusLines}
      />
      <IntercompanyRefundDialog
        side="account"
        paymentId={sharedRefund?.payment.payment_id ?? null}
        description={sharedRefund?.description ?? ""}
        account={bill.card_name}
        company={sharedRefund?.payment.company_name ?? ""}
        companyId={companyId}
        open={sharedRefundOpen}
        onOpenChange={setSharedRefundOpen}
        onDone={markChanged}
        onCloseAutoFocus={focusLines}
      />
      <ReverseIntercompanyRefundDialog
        side="account"
        refund={refundToReverse}
        companyId={companyId}
        open={reverseRefundOpen}
        onOpenChange={setReverseRefundOpen}
        onDone={markChanged}
        onCloseAutoFocus={focusLines}
      />
      <ReverseIntercompanyDialog
        side="account"
        paymentId={paymentToReverse?.payment_id ?? null}
        companyId={companyId}
        company={paymentToReverse?.company_name ?? ""}
        title={accountReverseTitle(paymentToReverse?.company_name ?? "")}
        description={accountCardReverseDescription(bill.card_name, paymentToReverse?.company_name ?? "")}
        open={reversePaymentOpen}
        onOpenChange={setReversePaymentOpen}
        onReversed={markChanged}
        onRefresh={markChanged}
        onCloseAutoFocus={focusLines}
      />
      <CarryCardBillDialog
        bill={bill}
        companyId={companyId}
        open={carryOpen}
        onOpenChange={setCarryOpen}
        onDone={markChanged}
        onCloseAutoFocus={focusAbout}
      />
    </div>
  );
}

function BillLoader({ id }: { id: string }) {
  const companyId = useCompanyWhileOpen(true) ?? undefined;
  const bill = useCardBill(id, companyId);
  const billError = usePageError(bill);
  if (bill.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <div className="pb-3">
          <PageBreadcrumb trail={TRAIL} current={CARD_BILL_TEXTS.single} />
        </div>
        <TitleSkeleton />
        <BlocksSkeleton />
      </div>
    );
  }
  if (isForbidden(billError)) return <ForbiddenState />;
  if (isNotFound(billError)) {
    return <NotFoundState listName={CARD_BILL_TEXTS.listName} listHref={FINANCE_PATHS.payables} />;
  }
  if (!bill.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader
          title={CARD_BILL_TEXTS.single}
          breadcrumb={<PageBreadcrumb trail={TRAIL} current={CARD_BILL_TEXTS.single} />}
        />
        <ErrorAlert message={errorMessage(bill.error)} onRetry={() => void bill.refetch()} />
      </div>
    );
  }
  return <BillView detail={bill.data} companyId={companyId} />;
}

export function CardBillPage({ id }: { id: string }) {
  const canRead = useCan("title:read");
  return canRead ? <BillLoader id={id} /> : <ForbiddenState />;
}
