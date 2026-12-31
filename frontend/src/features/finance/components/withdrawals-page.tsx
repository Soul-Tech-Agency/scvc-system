"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CheckCircle2, FileSignature, Info, PackageOpen } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { AttentionButton, AttentionStrip, type AttentionLine } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL } from "@/components/shared/filter-bar";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money, Quantity } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { formatCount } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";

import { withdrawalKeys, type WithdrawalListParams } from "../api/keys";
import { useFinanceSettings, usePendingWithdrawalCount } from "../api/settings";
import { useWithdrawals, type Withdrawal } from "../api/withdrawals";
import { producerName, productAndHarvest, sacksText } from "../lib/commercial";
import { useCompanyWithdrawalTexts } from "../lib/company-withdrawals";
import { WITHDRAWAL_WAIVER_TEXTS, canCharge, grainToBuy, isFullyWaived, isWaived } from "../lib/withdrawal-waiver";
import { withdrawalCountText } from "../lib/labels";
import { SHAREHOLDER_TEXTS } from "../lib/shareholder-exemption";
import { isForbidden } from "../lib/page-errors";
import {
  COMMERCIAL_PATHS,
  FINANCE_PATHS,
  historyPath,
  movementPath,
  ticketPath,
  titleHref,
  withdrawalPath,
} from "../lib/paths";
import { NotChargeDialog } from "./commercial-dialogs";
import { useChipLabels, useCommercialFilters, useTicketLinks } from "./commercial-filters";
import { GrainToBuyBadge, ShareholderBadge, TitleBadges, WithdrawalStatusBadge } from "./finance-badges";
import { FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import {
  PartnerContractLine,
  PartnerContractLinkDialogs,
  useLinkDialogState,
  useLinkMenuItems,
} from "../partner-contracts/components/partner-contract-link-menu";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";
import { WithdrawalFeeDialog } from "./withdrawal-fee-dialog";

function WithdrawalWaiverBadge({ withdrawal }: { withdrawal: Withdrawal }) {
  if (!isWaived(withdrawal)) return null;
  return (
    <StatusBadge
      variant="outline"
      icon={FileSignature}
      label={isFullyWaived(withdrawal) ? WITHDRAWAL_WAIVER_TEXTS.fullBadge : WITHDRAWAL_WAIVER_TEXTS.partialBadge}
    />
  );
}

function WaivedLine({ withdrawal }: { withdrawal: Withdrawal }) {
  if (!isWaived(withdrawal) || isFullyWaived(withdrawal)) return null;
  return <span className="block text-sm text-muted-foreground">{`${sacksText(withdrawal.waived_quantity)} isentas`}</span>;
}

function GrainToBuyLine({ withdrawal }: { withdrawal: Withdrawal }) {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  if (grainToBuy(withdrawal) === 0) return null;
  const text = `${sacksText(withdrawal.uncovered_quantity)} ${isFarm ? "além do saldo" : "a comprar"}`;
  return <span className="block text-sm text-muted-foreground">{text}</span>;
}

function TitleCell({ withdrawal }: { withdrawal: Withdrawal }) {
  if (withdrawal.title_id === null || withdrawal.title_status === null) return <span>—</span>;
  return (
    <span className="flex flex-col items-start gap-1">
      <TitleBadges kind="receivable" status={withdrawal.title_status} overdue={withdrawal.title_overdue ?? false} offsetOnly={withdrawal.title_offset_only} offsetAmount={withdrawal.title_encontro_amount} />
      {withdrawal.title_next_due_on ? (
        <span className="text-sm text-muted-foreground">
          {"vence em "}
          <DateTime value={withdrawal.title_next_due_on} format="date" />
        </span>
      ) : null}
    </span>
  );
}

function WorklistAlert() {
  return (
    <Alert variant="info" role="note" className="mb-4">
      <Info aria-hidden="true" />
      <AlertTitle>{SHAREHOLDER_TEXTS.worklistTitle}</AlertTitle>
      <AlertDescription>{SHAREHOLDER_TEXTS.worklistText}</AlertDescription>
    </Alert>
  );
}

export const WITHDRAWALS_TEXTS = {
  title: "Retiradas",
  description:
    "O produtor que tira do armazém o grão que é dele paga a taxa de secagem e limpeza por saca. A taxa vira uma conta a receber dele.",
  farmDescription: "Quando o grão de outro dono sai do estoque da fazenda, a saída aparece aqui.",
  caption: "Lista de retiradas",
  stripTitle: "Retiradas que precisam de você",
  seePending: "Ver retiradas",
  noDefault: "A taxa de secagem e limpeza ainda não foi definida.",
  defineFee: "Definir taxa",
  askOwner: "Peça a um dono da companhia para definir a taxa em Configurações.",
  emptyTitle: "Nenhuma retirada neste período",
  emptyText:
    "Quando um produtor tira do armazém o grão que é dele, a saída aparece aqui com a taxa de secagem e limpeza a cobrar. Escolha um período maior para ver mais.",
  farmEmptyText:
    "Quando o grão de outro dono sai do estoque da fazenda, a saída aparece aqui. Escolha um período maior para ver mais.",
  changePeriod: "Mudar o período",
  filteredText:
    "Nenhuma retirada corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  noPending: "Nenhuma retirada está sem taxa no período e nos filtros escolhidos.",
  settledHint: "A cobrança já tem baixa.",
};

export function pendingWithdrawalsLine(count: number): string {
  return count === 1
    ? "1 retirada está sem taxa e ainda não gerou conta a receber."
    : `${formatCount(count)} retiradas estão sem taxa e ainda não geraram conta a receber.`;
}

function useWithdrawalActions() {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canUpdate = useCan("withdrawal:update") && !isFarm;
  const canSeeTitles = useCan("title:read");
  const canOpenTickets = useTicketLinks();
  const canSeeMovements = useCan("movement:read");
  const canSeeHistory = useCan("change_record:read");
  const linkItems = useLinkMenuItems();
  return (
    withdrawal: Withdrawal,
    handlers: { fee: () => void; notCharge: () => void; link: Parameters<typeof linkItems>[1] },
  ): RowAction[] => {
    const open = canCharge(withdrawal);
    const hint = withdrawal.title_has_settlements ? WITHDRAWALS_TEXTS.settledHint : null;
    return [
      { kind: "link", label: "Ver retirada", href: withdrawalPath(withdrawal.id) },
      ...(canUpdate && open
        ? [{ kind: "select" as const, label: "Definir taxa", onSelect: handlers.fee, disabledHint: hint }]
        : []),
      ...linkItems(withdrawal, handlers.link),
      ...(canSeeTitles && withdrawal.title_id
        ? [{ kind: "link" as const, label: "Ver conta a receber", href: titleHref(withdrawal.title_id, "receivable") }]
        : []),
      ...(canOpenTickets && withdrawal.ticket_id
        ? [{ kind: "link" as const, label: "Ver ticket", href: ticketPath(withdrawal.ticket_id) }]
        : []),
      ...(canSeeMovements
        ? [{ kind: "link" as const, label: "Ver movimento", href: movementPath(withdrawal.movement_id) }]
        : []),
      ...(canSeeHistory
        ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("withdrawal", withdrawal.id) }]
        : []),
      ...(canUpdate && open
        ? [{ kind: "destructive" as const, label: "Não cobrar", onSelect: handlers.notCharge, disabledHint: hint }]
        : []),
    ];
  };
}

type WithdrawalDialog = { kind: "fee" | "not-charge"; withdrawal: Withdrawal };

function WithdrawalsList() {
  const isOwner = useIsOwner();
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const { link: companyLink } = useCompanyWithdrawalTexts();
  const canSeeSales = useCan("sale:read");
  const queryClient = useQueryClient();
  const list = useCommercialFilters(isFarm ? "farm_withdrawal" : "withdrawal");
  const { partner, ...rest } = list.params;
  const params: WithdrawalListParams = { ...rest, ...(partner ? { producer_id: partner } : {}) };
  const withdrawals = useWithdrawals(params);
  const withdrawalsError = usePageError(withdrawals);
  const pending = usePendingWithdrawalCount({ enabled: !isFarm });
  const settings = useFinanceSettings({ enabled: !isFarm });
  const actionsFor = useWithdrawalActions();
  const [dialog, setDialog] = useState<WithdrawalDialog | null>(null);
  const [open, setOpen] = useState(false);
  const linkDialog = useLinkDialogState();
  const rows = withdrawals.data?.data;
  const labels = useChipLabels(list.chipIds, {
    ticket: rows?.find((row) => row.ticket_id === list.chipIds.ticket)?.ticket_scale_code,
  });

  if (isForbidden(withdrawalsError)) return <ForbiddenState />;

  const pendingCount = pending.data ?? 0;
  const stripLines: AttentionLine[] = [
    ...(pending.data !== undefined && pendingCount > 0 && list.status !== "pending"
      ? [
          {
            id: "pending",
            text: pendingWithdrawalsLine(pendingCount),
            actions: <AttentionButton onClick={list.showPending}>{WITHDRAWALS_TEXTS.seePending}</AttentionButton>,
          },
        ]
      : []),
    ...(settings.data && settings.data.drying_cleaning_fee_per_sack === null
      ? [
          {
            id: "no-default",
            text: isOwner ? WITHDRAWALS_TEXTS.noDefault : `${WITHDRAWALS_TEXTS.noDefault} ${WITHDRAWALS_TEXTS.askOwner}`,
            actions: isOwner ? (
              <AttentionButton asChild>
                <Link href={FINANCE_PATHS.settings}>{WITHDRAWALS_TEXTS.defineFee}</Link>
              </AttentionButton>
            ) : null,
          },
        ]
      : []),
  ];
  const stripReady =
    isFarm || ((!pending.isPending || pending.isError) && (!settings.isPending || settings.isError));
  const firstId = rows?.[0]?.id;
  const worklist = list.shareholder === "com-taxa";

  const openDialog = (next: WithdrawalDialog) => {
    setDialog(next);
    setOpen(true);
  };
  const menuLabel = (withdrawal: Withdrawal) => `Ações da retirada de ${producerName(withdrawal)}`;
  const actions = (withdrawal: Withdrawal) =>
    actionsFor(withdrawal, {
      fee: () => openDialog({ kind: "fee", withdrawal }),
      notCharge: () => openDialog({ kind: "not-charge", withdrawal }),
      link: linkDialog.open,
    });

  const helper = createDataTableColumnHelper<Withdrawal>();
  const columns = helper.columns([
    helper.display({
      id: "withdrawal",
      header: "Retirada",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <TextLink href={withdrawalPath(info.row.original.id)} className="wrap-anywhere">
            {producerName(info.row.original)}
          </TextLink>
          <span className="text-sm text-muted-foreground">
            <DateTime value={info.row.original.withdrawn_on} format="date" />
          </span>
          <PartnerContractLine withdrawal={info.row.original} />
          {worklist ? (
            <span className="text-sm wrap-anywhere lg:hidden">{productAndHarvest(info.row.original)}</span>
          ) : null}
        </span>
      ),
    }),
    helper.display({
      id: "product",
      header: "Produto · Safra",
      meta: { className: worklist ? "whitespace-normal wrap-anywhere max-lg:hidden" : "whitespace-normal wrap-anywhere" },
      cell: (info) => productAndHarvest(info.row.original),
    }),
    helper.display({
      id: "quantity",
      header: "Quantidade",
      meta: { align: "right" },
      cell: (info) => (
        <span className="flex flex-col items-end">
          <Quantity value={info.row.original.quantity} unit="sc" also="kg" abbr={info.row.original.id === firstId} />
          <WaivedLine withdrawal={info.row.original} />
          <GrainToBuyLine withdrawal={info.row.original} />
          {isFarm ? null : (
            <span className="lg:hidden">
              <Money value={info.row.original.charge?.value ?? null} />
            </span>
          )}
        </span>
      ),
    }),
    ...(isFarm
      ? []
      : [
          helper.display({
            id: "fee",
            header: "Taxa",
            meta: { align: "right" },
            cell: (info) => <Money value={info.row.original.charge?.fee_per_sack ?? null} per="sc" />,
          }),
          helper.display({
            id: "value",
            header: "Valor",
            meta: { align: "right", className: "max-lg:hidden" },
            cell: (info) => <Money value={info.row.original.charge?.value ?? null} />,
          }),
        ]),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => (
        <span className="flex flex-wrap gap-1">
          <WithdrawalStatusBadge status={info.row.original.status} />
          <ShareholderBadge withdrawal={info.row.original} />
          <WithdrawalWaiverBadge withdrawal={info.row.original} />
          <GrainToBuyBadge withdrawal={info.row.original} />
        </span>
      ),
    }),
    ...(worklist
      ? [
          helper.display({
            id: "title",
            header: SHAREHOLDER_TEXTS.titleColumn,
            cell: (info) => <TitleCell withdrawal={info.row.original} />,
          }),
        ]
      : []),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const total = withdrawals.data?.meta.total;
  const empty = worklist ? (
    <EmptyState
      icon={CheckCircle2}
      title={SHAREHOLDER_TEXTS.worklistEmptyTitle}
      description={SHAREHOLDER_TEXTS.worklistEmptyText}
      action={
        <Button type="button" variant="outline" onClick={list.clearAll}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  ) : list.isFiltered ? (
    <FilteredEmpty
      description={list.status === "pending" && !isFarm ? WITHDRAWALS_TEXTS.noPending : WITHDRAWALS_TEXTS.filteredText}
      onClear={list.clearAll}
    />
  ) : (
    <EmptyState
      icon={PackageOpen}
      title={WITHDRAWALS_TEXTS.emptyTitle}
      description={isFarm ? WITHDRAWALS_TEXTS.farmEmptyText : WITHDRAWALS_TEXTS.emptyText}
      action={
        <Button type="button" variant="outline" onClick={list.openPeriod}>
          {WITHDRAWALS_TEXTS.changePeriod}
        </Button>
      }
    />
  );

  const refreshAll = () => void queryClient.invalidateQueries({ queryKey: withdrawalKeys.all });

  return (
    <div className="flex min-w-0 flex-col">
      <PageHeader
        title={WITHDRAWALS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : withdrawalCountText(total)} />}
        description={isFarm ? WITHDRAWALS_TEXTS.farmDescription : WITHDRAWALS_TEXTS.description}
        links={canSeeSales ? [{ label: companyLink, href: COMMERCIAL_PATHS.companyWithdrawals }] : []}
      />
      {worklist ? (
        <WorklistAlert />
      ) : (
        <AttentionStrip title={WITHDRAWALS_TEXTS.stripTitle} lines={stripLines} className="mb-4" />
      )}
      <div className="mb-4 flex min-w-0 flex-col gap-3">
        {list.filterArea(labels)}
      </div>
      <DataTable<Withdrawal>
        caption={WITHDRAWALS_TEXTS.caption}
        columns={columns}
        data={stripReady ? rows : undefined}
        total={total}
        getRowId={(withdrawal) => withdrawal.id}
        isPending={withdrawals.isPending || !stripReady}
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
              <TextLink href={withdrawalPath(withdrawal.id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {producerName(withdrawal)}
              </TextLink>
              <div className="flex shrink-0 items-start gap-1">
                <span className="flex flex-wrap justify-end gap-1 pt-2">
                  <WithdrawalStatusBadge status={withdrawal.status} />
                  <ShareholderBadge withdrawal={withdrawal} />
                  <WithdrawalWaiverBadge withdrawal={withdrawal} />
                  <GrainToBuyBadge withdrawal={withdrawal} />
                </span>
                <RowActions label={menuLabel(withdrawal)} actions={actions(withdrawal)} />
              </div>
            </div>
            <span className="text-sm text-muted-foreground">
              <DateTime value={withdrawal.withdrawn_on} format="date" />
            </span>
            <PartnerContractLine withdrawal={withdrawal} />
            <span className="text-sm wrap-anywhere">{productAndHarvest(withdrawal)}</span>
            <span className="text-sm">
              <Quantity value={withdrawal.quantity} unit="sc" also="kg" layout="inline" abbr={withdrawal.id === firstId} />
              <WaivedLine withdrawal={withdrawal} />
              <GrainToBuyLine withdrawal={withdrawal} />
            </span>
            {isFarm ? null : (
              <span className="flex flex-wrap gap-x-1 text-sm tabular-nums">
                <Money value={withdrawal.charge?.fee_per_sack ?? null} per="sc" />
                <span aria-hidden="true">·</span>
                <Money value={withdrawal.charge?.value ?? null} />
              </span>
            )}
            {worklist ? (
              <span className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm">
                <span>{`${SHAREHOLDER_TEXTS.titleColumn}:`}</span>
                <TitleCell withdrawal={withdrawal} />
              </span>
            ) : null}
          </div>
        )}
      />
      <PartnerContractLinkDialogs dialog={linkDialog.state} onClose={linkDialog.close} onDone={refreshAll} />
      <WithdrawalFeeDialog
        open={open && dialog?.kind === "fee"}
        onOpenChange={setOpen}
        withdrawal={dialog?.kind === "fee" ? dialog.withdrawal : null}
        onDone={refreshAll}
      />
      <NotChargeDialog
        withdrawal={dialog?.kind === "not-charge" ? dialog.withdrawal : null}
        open={open && dialog?.kind === "not-charge"}
        onOpenChange={setOpen}
        onDone={refreshAll}
      />
    </div>
  );
}

export function WithdrawalsPage() {
  const canRead = useCan("withdrawal:read");
  return canRead ? <WithdrawalsList /> : <ForbiddenState />;
}
