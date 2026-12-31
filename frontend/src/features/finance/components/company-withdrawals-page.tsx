"use client";

import { PackageOpen } from "lucide-react";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { usePageError } from "@/lib/page-hold";
import { cn } from "@/lib/utils";

import { useCompanyWithdrawals, type CompanyWithdrawal } from "../api/company-withdrawals";
import { productAndHarvest } from "../lib/commercial";
import {
  COMPANY_WITHDRAWAL_TEXTS,
  answeredText,
  companyWithdrawalText,
  companyWithdrawalsTotalText,
  countsCost,
  purposeText,
  useCompanyWithdrawalTexts,
} from "../lib/company-withdrawals";
import { withdrawalCountText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { historyPath, movementPath, ticketPath } from "../lib/paths";
import { useChipLabels, useCommercialFilters, useTicketLinks } from "./commercial-filters";
import { CompanyWithdrawalAnswerDialog } from "./company-withdrawal-answer";
import { CompanyWithdrawalStatusBadge } from "./finance-badges";
import { PartnerValue } from "./operation-parts";
import { RowActions, type RowAction } from "./row-actions";
import { SalesTabs } from "./sales-tabs";

function Purpose({ withdrawal }: { withdrawal: CompanyWithdrawal }) {
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {withdrawal.purpose === null ? null : <span>{purposeText(withdrawal.purpose)}</span>}
      <CompanyWithdrawalStatusBadge status={withdrawal.status} />
    </span>
  );
}

function Answer({ withdrawal }: { withdrawal: CompanyWithdrawal }) {
  return (
    <span className="flex flex-col wrap-anywhere">
      <span>{withdrawal.reason}</span>
      {withdrawal.recipient_id === null ? null : (
        <span className="text-sm">
          {`${COMPANY_WITHDRAWAL_TEXTS.recipient}: `}
          <PartnerValue id={withdrawal.recipient_id} name={withdrawal.recipient_name} removed="Parceiro removido" />
        </span>
      )}
      <span className="text-sm text-muted-foreground">{answeredText(withdrawal)}</span>
    </span>
  );
}

function Cost({ withdrawal }: { withdrawal: CompanyWithdrawal }) {
  if (!countsCost(withdrawal.status)) return <EmptyValue />;
  if (withdrawal.cost !== null) return <Money value={withdrawal.cost} />;
  return <span className="text-sm text-muted-foreground">{COMPANY_WITHDRAWAL_TEXTS.noCost}</span>;
}

function AnswerButton({ withdrawal, onClick }: { withdrawal: CompanyWithdrawal; onClick: () => void }) {
  return (
    <Button
      type="button"
      variant="outline"
      size="sm"
      aria-label={`${COMPANY_WITHDRAWAL_TEXTS.answer}: ${companyWithdrawalText(withdrawal)}`}
      onClick={onClick}
      className="max-md:h-11 max-md:w-full"
    >
      {COMPANY_WITHDRAWAL_TEXTS.answer}
    </Button>
  );
}

function CompanyWithdrawalsList() {
  const canUpdate = useCan("sale:update");
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canSeeCost = useCan("finance_report:read") && !isFarm;
  const texts = useCompanyWithdrawalTexts();
  const canOpenTickets = useTicketLinks();
  const canSeeMovements = useCan("movement:read");
  const canSeeHistory = useCan("change_record:read");
  const list = useCommercialFilters("company_withdrawal");
  const withdrawals = useCompanyWithdrawals(list.params);
  const withdrawalsError = usePageError(withdrawals);
  const [answering, setAnswering] = useState<CompanyWithdrawal | null>(null);
  const [open, setOpen] = useState(false);
  const rows = withdrawals.data?.data;
  const labels = useChipLabels(list.chipIds, {
    ticket: rows?.find((row) => row.ticket_id === list.chipIds.ticket)?.ticket_scale_code,
  });

  if (isForbidden(withdrawalsError)) return <ForbiddenState />;

  const meta = withdrawals.data?.meta;
  const firstId = rows?.[0]?.id;
  const answer = (withdrawal: CompanyWithdrawal) => {
    setAnswering(withdrawal);
    setOpen(true);
  };
  const showsCost = ({ status }: CompanyWithdrawal) => canSeeCost && countsCost(status);
  const waits = (withdrawal: CompanyWithdrawal) => canUpdate && withdrawal.status === "waiting";
  const menuLabel = (withdrawal: CompanyWithdrawal) => `Ações da retirada de ${companyWithdrawalText(withdrawal)}`;
  const actions = (withdrawal: CompanyWithdrawal): RowAction[] => [
    ...(canUpdate && withdrawal.status === "answered"
      ? [{ kind: "select" as const, label: COMPANY_WITHDRAWAL_TEXTS.correct, onSelect: () => answer(withdrawal) }]
      : []),
    ...(canOpenTickets && withdrawal.ticket_id
      ? [{ kind: "link" as const, label: "Ver ticket", href: ticketPath(withdrawal.ticket_id) }]
      : []),
    ...(canSeeMovements
      ? [{ kind: "link" as const, label: "Ver movimento", href: movementPath(withdrawal.movement_id) }]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("company_withdrawal", withdrawal.id) }]
      : []),
  ];

  const helper = createDataTableColumnHelper<CompanyWithdrawal>();
  const columns = helper.columns([
    helper.display({
      id: "day",
      header: "Dia",
      meta: { className: "max-lg:whitespace-normal max-lg:wrap-anywhere" },
      cell: ({ row: { original } }) => (
        <span className="flex flex-col">
          <DateTime value={original.withdrawn_on} format="date" />
          <span className="text-sm lg:hidden">{productAndHarvest(original)}</span>
        </span>
      ),
    }),
    helper.display({
      id: "product",
      header: "Produto · Safra",
      meta: { className: "whitespace-normal wrap-anywhere max-lg:hidden" },
      cell: ({ row: { original } }) => productAndHarvest(original),
    }),
    helper.display({
      id: "quantity",
      header: "Quantidade",
      meta: { align: "right" },
      cell: ({ row: { original } }) => (
        <span className="flex flex-col items-end">
          <Quantity value={original.quantity} unit="sc" also="kg" abbr={original.id === firstId} />
          {showsCost(original) ? (
            <span className="lg:hidden">
              <Cost withdrawal={original} />
            </span>
          ) : null}
        </span>
      ),
    }),
    helper.display({
      id: "purpose",
      header: COMPANY_WITHDRAWAL_TEXTS.purpose,
      meta: { className: "whitespace-normal" },
      cell: ({ row: { original } }) => <Purpose withdrawal={original} />,
    }),
    helper.display({
      id: "reason",
      header: COMPANY_WITHDRAWAL_TEXTS.reason,
      meta: { className: "whitespace-normal" },
      cell: ({ row: { original } }) =>
        waits(original) ? (
          <AnswerButton withdrawal={original} onClick={() => answer(original)} />
        ) : original.reason === null ? (
          <EmptyValue />
        ) : (
          <Answer withdrawal={original} />
        ),
    }),
    ...(canSeeCost
      ? [
          helper.display({
            id: "cost",
            header: "Custo",
            meta: { align: "right", className: "whitespace-normal max-lg:hidden" },
            cell: ({ row: { original } }) => <Cost withdrawal={original} />,
          }),
        ]
      : []),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: ({ row: { original } }) => <RowActions label={menuLabel(original)} actions={actions(original)} />,
    }),
  ]);

  const empty = list.isFiltered ? (
    <FilteredEmpty
      description={list.status === "waiting" ? texts.noWaiting : texts.filteredText}
      onClear={list.clearAll}
    />
  ) : (
    <EmptyState
      icon={PackageOpen}
      title={texts.emptyTitle}
      description={texts.emptyText}
      action={
        <Button type="button" variant="outline" onClick={list.openPeriod}>
          {COMPANY_WITHDRAWAL_TEXTS.changePeriod}
        </Button>
      }
    />
  );

  return (
    <div className="flex min-w-0 flex-col">
      <DocumentTitle title={texts.title} />
      <PageHeader
        title={texts.title}
        count={<ListCount text={meta ? withdrawalCountText(meta.total) : null} />}
        description={canSeeCost ? `${texts.description} ${texts.costHelp}` : texts.description}
      />
      <SalesTabs />
      <div className="mb-4 flex min-w-0 flex-col gap-3">{list.filterArea(labels)}</div>
      {meta && meta.total > 0 ? (
        <div className={cn("mb-4 text-sm tabular-nums", withdrawals.isPlaceholderData && "opacity-60")}>
          <p>
            {companyWithdrawalsTotalText(meta.totals, canSeeCost && (list.status === null || countsCost(list.status)))}
          </p>
          {list.status === null ? <p className="text-muted-foreground">{texts.totalScope}</p> : null}
        </div>
      ) : null}
      <DataTable<CompanyWithdrawal>
        caption={texts.caption}
        columns={columns}
        data={rows}
        total={meta?.total}
        getRowId={(withdrawal) => withdrawal.id}
        isPending={withdrawals.isPending}
        isFetching={withdrawals.isFetching}
        error={withdrawals.error}
        onRetry={() => void withdrawals.refetch()}
        empty={empty}
        pagination={{
          page: list.pagination.page,
          perPage: list.pagination.perPage,
          onPageChange: list.pagination.setPage,
          onPerPageChange: list.pagination.setPerPage,
        }}
        mobileRow={(withdrawal) => (
          <div className="flex min-w-0 flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <span className="flex min-w-0 flex-col pt-2.5">
                <DateTime value={withdrawal.withdrawn_on} format="date" />
                <span className="text-sm wrap-anywhere">{productAndHarvest(withdrawal)}</span>
              </span>
              <RowActions label={menuLabel(withdrawal)} actions={actions(withdrawal)} />
            </div>
            <span className="text-sm">
              <Quantity
                value={withdrawal.quantity}
                unit="sc"
                also="kg"
                layout="inline"
                abbr={withdrawal.id === firstId}
              />
            </span>
            {showsCost(withdrawal) ? (
              <span className="text-sm">
                {"Custo: "}
                <Cost withdrawal={withdrawal} />
              </span>
            ) : null}
            <span className="text-sm">
              <Purpose withdrawal={withdrawal} />
            </span>
            {withdrawal.reason === null ? null : (
              <span className="text-sm">
                <Answer withdrawal={withdrawal} />
              </span>
            )}
            {waits(withdrawal) ? (
              <AnswerButton withdrawal={withdrawal} onClick={() => answer(withdrawal)} />
            ) : null}
          </div>
        )}
      />
      <CompanyWithdrawalAnswerDialog withdrawal={answering} open={open} onOpenChange={setOpen} />
    </div>
  );
}

export function CompanyWithdrawalsPage() {
  const canRead = useCan("sale:read");
  return canRead ? <CompanyWithdrawalsList /> : <ForbiddenState />;
}
