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
import { useCan } from "@/lib/account/active-company-context";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { errorMessage } from "@/lib/api/api-error";
import { cn } from "@/lib/utils";

import {
  printedTotal,
  useCardBill,
  type CardBill,
  type CardBillDetail,
  type CardBillLine,
  type CardBillPayment,
} from "../api/card-bills";
import { useCard } from "../api/cards";
import { DOCUMENT_TEXTS } from "../documents/lib/labels";
import { CARD_BILL_TEXTS, billTitle, installmentText, paidOfText, undoPaymentLabel } from "../lib/card-bill-texts";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS, cardBillsPath, titlePath } from "../lib/paths";
import { CardBillPaymentReceipts } from "../documents/components/card-bill-payment-receipts";
import { CardBillStateBadge } from "./card-bill-parts";
import { CardBillPaymentDialog, UndoCardBillPaymentDialog } from "./card-bill-payment-dialog";
import { BlocksSkeleton, TitleSkeleton } from "./detail-parts";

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

function About({ bill }: { bill: CardBill }) {
  const total = printedTotal(bill);
  return (
    <Section id="a-fatura" title={CARD_BILL_TEXTS.about}>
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
    </Section>
  );
}

function LineDescription({ line }: { line: CardBillLine }) {
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1 wrap-anywhere">
      {line.title_id ? (
        <TextLink href={titlePath(line.title_id, "out")}>{line.description}</TextLink>
      ) : (
        line.description
      )}
      {line.installments > 1 ? (
        <span className="text-sm text-muted-foreground tabular-nums">
          {installmentText(line.installment, line.installments)}
        </span>
      ) : null}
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

function Lines({ lines }: { lines: CardBillLine[] | null }) {
  if (lines === null) return <p className="text-sm text-muted-foreground">{CARD_BILL_TEXTS.linesHidden}</p>;
  if (lines.length === 0) return <p className="text-sm text-muted-foreground">{CARD_BILL_TEXTS.noLines}</p>;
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
            <ListedMoney value={line.amount} reversed={line.reversed} />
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
  const { bill, lines, payments } = detail;
  const canPay = useCan("settlement:create");
  const canUndo = useCan("settlement:delete");
  const canReadReceipts = useCan("settlement:read");
  const canReadCard = useCan("account:read");
  const card = useCard(bill.card_id, { enabled: canUndo && canReadCard && payments.length > 0, companyId });
  const cardRemoved = isNotFound(card.error);
  const [paying, setPaying] = useState(false);
  const [undoing, setUndoing] = useState<CardBillPayment | null>(null);
  const [confirming, setConfirming] = useState(false);
  const paymentsHeading = useRef<HTMLHeadingElement>(null);
  const changed = useRef(false);
  const markChanged = () => {
    changed.current = true;
  };
  const focusPayments = (event: Event) => {
    if (!changed.current) return;
    changed.current = false;
    event.preventDefault();
    paymentsHeading.current?.focus();
  };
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
          canPay && bill.open_amount > 0 ? (
            <Button type="button" className="max-sm:h-11 max-sm:w-full" onClick={() => setPaying(true)}>
              {CARD_BILL_TEXTS.pay}
            </Button>
          ) : null
        }
      />
      <About bill={bill} />
      <Section id="lancamentos" title={CARD_BILL_TEXTS.lines}>
        <Lines lines={lines} />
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
    </div>
  );
}

function BillLoader({ id }: { id: string }) {
  const companyId = useCompanyWhileOpen(true) ?? undefined;
  const bill = useCardBill(id, companyId);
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
  if (isForbidden(bill.error)) return <ForbiddenState />;
  if (isNotFound(bill.error)) {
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
