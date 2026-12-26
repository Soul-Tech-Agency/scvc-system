"use client";

import { ReceiptText } from "lucide-react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { ListCount } from "@/components/shared/list-parts";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { formatCalendarDate } from "@/lib/formatters";
import { usePaginationParams } from "@/lib/list-params";

import { printedTotal, useCardBills, type CardBill } from "../api/card-bills";
import { useCard } from "../api/cards";
import { CARD_BILL_TEXTS, billCountText, billsTitle, paidOfText } from "../lib/card-bill-texts";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { FINANCE_PATHS, cardBillPath, cardPath } from "../lib/paths";
import { AddCardEntry } from "./add-card-entry";
import { CardBillStateBadge } from "./card-bill-parts";

function BillState({ bill, current }: { bill: CardBill; current: boolean }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <CardBillStateBadge state={bill.state} />
      {current ? <span className="text-sm text-muted-foreground">{CARD_BILL_TEXTS.current}</span> : null}
      {bill.paid > 0 && bill.open_amount > 0 ? (
        <span className="text-sm text-muted-foreground tabular-nums">{paidOfText(bill.paid, printedTotal(bill))}</span>
      ) : null}
    </span>
  );
}

function CardBillsList({ cardId }: { cardId: string }) {
  const companyId = useCompanyWhileOpen(true) ?? undefined;
  const canReadCard = useCan("account:read");
  const pagination = usePaginationParams();
  const bills = useCardBills(cardId, pagination.apiParams, companyId);
  const card = useCard(cardId, { enabled: canReadCard, companyId });

  if (isForbidden(bills.error)) return <ForbiddenState />;
  if (isNotFound(bills.error)) {
    return <NotFoundState listName={CARD_BILL_TEXTS.listName} listHref={FINANCE_PATHS.payables} />;
  }

  const name = card.data?.name ?? bills.data?.data[0]?.card_name ?? null;
  const currentId = card.data?.credit?.current_bill?.id;
  const total = bills.data?.meta.total;
  const home = canReadCard
    ? { label: "Contas e caixa", href: FINANCE_PATHS.accounts }
    : { label: "Contas a pagar", href: FINANCE_PATHS.payables };
  const cardStep = canReadCard && name ? [{ label: name, href: cardPath(cardId) }] : [];

  const helper = createDataTableColumnHelper<CardBill>();
  const columns = helper.columns([
    helper.display({
      id: "due",
      header: CARD_BILL_TEXTS.due,
      cell: (info) => (
        <TextLink href={cardBillPath(info.row.original.id)} className="tabular-nums">
          {formatCalendarDate(info.row.original.due_on)}
        </TextLink>
      ),
    }),
    helper.display({
      id: "closing",
      header: CARD_BILL_TEXTS.closing,
      cell: (info) => <DateTime value={info.row.original.closes_on} format="date" />,
    }),
    helper.display({
      id: "state",
      header: CARD_BILL_TEXTS.state,
      cell: (info) => <BillState bill={info.row.original} current={info.row.original.id === currentId} />,
    }),
    helper.display({
      id: "total",
      header: CARD_BILL_TEXTS.total,
      meta: { align: "right" },
      cell: (info) => <Money value={printedTotal(info.row.original)} />,
    }),
    helper.display({
      id: "open",
      header: CARD_BILL_TEXTS.open,
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.open_amount} />,
    }),
  ]);

  return (
    <div className="flex flex-col">
      <PageHeader
        title={billsTitle(name)}
        breadcrumb={<PageBreadcrumb trail={[home, ...cardStep]} current={CARD_BILL_TEXTS.list} />}
        count={<ListCount text={total === undefined ? null : billCountText(total)} />}
        actions={
          name && !isNotFound(card.error) ? <AddCardEntry card={{ id: cardId, name }} companyId={companyId} /> : null
        }
      />
      <DataTable<CardBill>
        caption={CARD_BILL_TEXTS.caption}
        columns={columns}
        data={bills.data?.data}
        total={total}
        getRowId={(bill) => bill.id}
        isPending={bills.isPending}
        isFetching={bills.isFetching}
        error={bills.error}
        onRetry={() => void bills.refetch()}
        empty={
          <EmptyState
            icon={ReceiptText}
            title={CARD_BILL_TEXTS.emptyTitle}
            description={CARD_BILL_TEXTS.emptyDescription}
          />
        }
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(bill) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col items-start gap-1">
              <TextLink href={cardBillPath(bill.id)}>{`Vence em ${formatCalendarDate(bill.due_on)}`}</TextLink>
              <BillState bill={bill} current={bill.id === currentId} />
            </div>
            <span className="flex flex-col items-end text-sm">
              <Money value={printedTotal(bill)} />
              {bill.open_amount > 0 && bill.open_amount !== printedTotal(bill) ? (
                <span className="text-muted-foreground">
                  {`${CARD_BILL_TEXTS.open} `}
                  <Money value={bill.open_amount} />
                </span>
              ) : null}
            </span>
          </div>
        )}
      />
    </div>
  );
}

export function CardBillsPage({ cardId }: { cardId: string }) {
  const canRead = useCan("title:read");
  return canRead ? <CardBillsList cardId={cardId} /> : <ForbiddenState />;
}
