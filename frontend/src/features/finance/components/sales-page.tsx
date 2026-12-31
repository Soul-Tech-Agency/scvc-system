"use client";

import { useQueryClient } from "@tanstack/react-query";
import { BadgeDollarSign, CircleCheck } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { AttentionButton, AttentionStrip } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL } from "@/components/shared/filter-bar";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatCount } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";

import { saleKeys, type SaleListParams } from "../api/keys";
import { usePendingSaleCount, useSales, type Sale } from "../api/sales";
import {
  buyerName,
  fixationReceivables,
  productAndHarvest,
  saleCountText,
  saleOrigin,
  salePriceSummary,
  pricedValue,
  ticketText,
  unpricedText,
} from "../lib/commercial";
import { BY_VALUE_TEXTS } from "../lib/contracts-by-value";
import { isForbidden } from "../lib/page-errors";
import {
  GRAIN_DEBT_HISTORY_PATH,
  historyPath,
  movementPath,
  newMovementPath,
  salePath,
  saleSplitPath,
  ticketPath,
  titleHref,
} from "../lib/paths";
import { isSplitSale } from "../lib/sale-split";
import { useAdvanceOffers } from "./advance-offers";
import { CancelSaleDialog } from "./commercial-dialogs";
import { useChipLabels, useCommercialFilters, useTicketLinks } from "./commercial-filters";
import { CommercialStatusBadge } from "./finance-badges";
import { FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { OperationReverse, reverseTargetOf, type ReverseTarget } from "./operation-reverse";
import { RowActions, type RowAction } from "./row-actions";
import { SALE_CONTRACTS_TEXTS, SaleContractsCell, takesNoContract, useCanSplit } from "./sale-contracts-section";
import { SalePriceDialog } from "./sale-price-dialog";
import { SalesTabs } from "./sales-tabs";
import { TextLink } from "@/components/shared/text-link";

export const SALES_TEXTS = {
  title: "Vendas",
  description:
    "Cada saída de grão do estoque da companhia vira uma venda aqui. A venda gera a conta a receber quando tem comprador e preço.",
  caption: "Lista de vendas",
  stripTitle: "Vendas que precisam de você",
  seePending: "Ver vendas",
  emptyTitle: "Nenhuma venda neste período",
  emptyText:
    "As vendas nascem sozinhas das saídas de grão do estoque da companhia: um ticket de saída da balança, uma saída manual ou uma venda a um produtor. Escolha um período maior para ver mais.",
  emptyTextFarm:
    "As vendas nascem sozinhas das saídas de grão do estoque da companhia: uma saída manual ou uma venda a um produtor. Escolha um período maior para ver mais.",
  changePeriod: "Mudar o período",
  registerExit: "Registrar saída",
  filteredText:
    "Nenhuma venda corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  noPending: "Nenhuma venda está pendente no período e nos filtros escolhidos.",
  noneOutside: "Nenhuma carga de cliente tem peso fora de contrato no período e nos filtros escolhidos.",
  chooseContract: "Escolher o contrato",
  noneWaitingTitle: "Nenhuma carga esperando",
  noneWaitingText: "Todas as cargas de clientes com contrato já têm contrato ou preço.",
  various: "Vários preços",
  byFixation: "Por fixação",
  transfer: "Transferência",
  manual: "Saída manual",
};

export function pendingSalesLine(count: number): string {
  return count === 1
    ? "1 venda está pendente e ainda não gerou conta a receber."
    : `${formatCount(count)} vendas estão pendentes e ainda não geraram conta a receber.`;
}

function useSaleActions() {
  const canUpdate = useCan("sale:update");
  const canSeeTitles = useCan("title:read");
  const canOpenTickets = useTicketLinks();
  const canSeeMovements = useCan("movement:read");
  const canReverse = useCan("movement:create");
  const canSeeDebts = useCan("stock_balance:read");
  const canSeeHistory = useCan("change_record:read");
  const canSplit = useCanSplit();
  return (sale: Sale, handlers: { define: () => void; cancel: () => void; reverse: () => void }): RowAction[] => {
    const pending = sale.status === "pending";
    const split = isSplitSale(sale);
    const titleTarget = sale.title_id && !split
      ? titleHref(sale.title_id, "receivable")
      : fixationReceivables(sale).length > 0 || (split && (sale.title_id || sale.allocations.some((part) => part.title_id)))
        ? salePath(sale.id)
        : null;
    return [
      { kind: "link", label: "Ver venda", href: salePath(sale.id) },
      ...(canUpdate && pending
        ? [{ kind: "select" as const, label: "Definir comprador e preço", onSelect: handlers.define }]
        : []),
      ...(canSplit(sale)
        ? [{ kind: "link" as const, label: SALE_CONTRACTS_TEXTS.divide, href: saleSplitPath(sale.id) }]
        : []),
      ...(canSeeTitles && titleTarget ? [{ kind: "link" as const, label: "Ver conta a receber", href: titleTarget }] : []),
      ...(canOpenTickets && sale.ticket_id
        ? [{ kind: "link" as const, label: "Ver ticket", href: ticketPath(sale.ticket_id) }]
        : []),
      ...(canSeeMovements ? [{ kind: "link" as const, label: "Ver movimento", href: movementPath(sale.movement_id) }] : []),
      ...(canSeeDebts && sale.grain_debt_charge
        ? [{ kind: "link" as const, label: "Ver o histórico das dívidas", href: GRAIN_DEBT_HISTORY_PATH }]
        : []),
      ...(canReverse && sale.movement_kind === "transfer" && sale.status === "priced" && !sale.grain_debt_charge
        ? [{ kind: "select" as const, label: "Estornar venda", onSelect: handlers.reverse }]
        : []),
      ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("sale", sale.id) }] : []),
      ...(canUpdate && pending
        ? [{ kind: "destructive" as const, label: "Cancelar venda", onSelect: handlers.cancel }]
        : []),
    ];
  };
}

function BuyerLink({ sale }: { sale: Sale }) {
  if (sale.buyer_id === null) {
    return (
      <TextLink href={salePath(sale.id)} className="text-muted-foreground wrap-anywhere">
        {buyerName(sale)}
      </TextLink>
    );
  }
  return (
    <TextLink href={salePath(sale.id)} className="wrap-anywhere">
      {buyerName(sale)}
    </TextLink>
  );
}

function PriceCell({ sale }: { sale: Sale }) {
  const summary = salePriceSummary(sale);
  if (summary.kind === "none") return <EmptyValue />;
  if (summary.kind === "various") return <span>{SALES_TEXTS.various}</span>;
  if (summary.kind === "fixation") {
    return (
      <span className="flex flex-col items-end">
        <span>
          {isSplitSale(sale) && !sale.allocations.some((part) => part.contract_pricing === "to_be_fixed")
            ? SALES_TEXTS.various
            : SALES_TEXTS.byFixation}
        </span>
        <span className="text-sm text-muted-foreground tabular-nums">{unpricedText(summary.unpriced)}</span>
      </span>
    );
  }
  const price = <Money value={summary.price} per="sc" />;
  if (sale.contract_pricing !== "board_price") return price;
  return (
    <span className="flex flex-col items-end">
      {price}
      <span className="text-sm text-muted-foreground">{BY_VALUE_TEXTS.boardPrice}</span>
    </span>
  );
}

function ValueCell({ sale }: { sale: Sale }) {
  return (
    <span className="flex flex-col items-end">
      <Money value={pricedValue(sale)} />
      {sale.unpriced_quantity > 0 && pricedValue(sale) !== null ? (
        <span className="text-sm text-muted-foreground tabular-nums">{unpricedText(sale.unpriced_quantity)}</span>
      ) : null}
    </span>
  );
}

function OriginCell({ sale }: { sale: Sale }) {
  const canOpen = useTicketLinks();
  const origin = saleOrigin(sale);
  if (origin === "ticket" && sale.ticket_id) {
    const text = ticketText(sale.ticket_scale_code);
    return canOpen ? <TextLink href={ticketPath(sale.ticket_id)}>{text}</TextLink> : <span>{text}</span>;
  }
  return <span>{origin === "transfer" ? SALES_TEXTS.transfer : SALES_TEXTS.manual}</span>;
}

function saleNamed(sale: Sale): string {
  return `da venda de ${formatCalendarDate(sale.sold_on)} para ${buyerName(sale)}`;
}

function ContractCell({ sale, choosing }: { sale: Sale; choosing: boolean }) {
  const canSplit = useCanSplit();
  return (
    <span className="flex flex-col items-start gap-1">
      <SaleContractsCell sale={sale} />
      {choosing && canSplit(sale) ? (
        <TextLink
          href={saleSplitPath(sale.id)}
          aria-label={`${SALES_TEXTS.chooseContract} ${saleNamed(sale)}`}
          className="text-sm max-md:inline-flex max-md:min-h-11 max-md:items-center"
        >
          {SALES_TEXTS.chooseContract}
        </TextLink>
      ) : null}
    </span>
  );
}

type SaleDialog = { kind: "define" | "cancel"; sale: Sale };

function SalesList() {
  const isFarm = useActiveCompany()?.company.kind === "farm";
  const canMove = useCan("movement:create");
  const queryClient = useQueryClient();
  const list = useCommercialFilters("sale");
  const { partner, ...rest } = list.params;
  const params: SaleListParams = { ...rest, ...(partner ? { buyer_id: partner } : {}) };
  const sales = useSales(params);
  const salesError = usePageError(sales);
  const pending = usePendingSaleCount();
  const actionsFor = useSaleActions();
  const [dialog, setDialog] = useState<SaleDialog | null>(null);
  const [open, setOpen] = useState(false);
  const advances = useAdvanceOffers();
  const [reversing, setReversing] = useState<ReverseTarget | null>(null);
  const rows = sales.data?.data;
  const chipRow = rows?.find((row) => row.contract_id === list.chipIds.contract);
  const labels = useChipLabels(list.chipIds, {
    contract: chipRow ? (chipRow.contract_number ?? chipRow.contract_partner_name) : undefined,
    ticket: rows?.find((row) => row.ticket_id === list.chipIds.ticket)?.ticket_scale_code,
  });

  if (isForbidden(salesError)) return <ForbiddenState />;

  const pendingCount = pending.data ?? 0;
  const stripLines =
    pending.data !== undefined && pendingCount > 0 && list.status !== "pending" && !params.awaiting_contract
      ? [
          {
            id: "pending",
            text: pendingSalesLine(pendingCount),
            actions: <AttentionButton onClick={list.showPending}>{SALES_TEXTS.seePending}</AttentionButton>,
          },
        ]
      : [];
  const stripReady = !pending.isPending || pending.isError;
  const firstId = rows?.[0]?.id;

  const openDialog = (next: SaleDialog) => {
    setDialog(next);
    setOpen(true);
  };
  const menuLabel = (sale: Sale) => `Ações ${saleNamed(sale)}`;
  const actions = (sale: Sale) =>
    actionsFor(sale, {
      define: () => openDialog({ kind: "define", sale }),
      cancel: () => openDialog({ kind: "cancel", sale }),
      reverse: () => setReversing(reverseTargetOf("sale", sale, sale.movement_id)),
    });

  const helper = createDataTableColumnHelper<Sale>();
  const columns = helper.columns([
    helper.display({
      id: "sale",
      header: "Venda",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <BuyerLink sale={info.row.original} />
          <span className="text-sm text-muted-foreground">
            <DateTime value={info.row.original.sold_on} format="date" />
          </span>
          <span className="text-sm wrap-anywhere lg:hidden">{productAndHarvest(info.row.original)}</span>
          <span className="text-sm lg:hidden">
            <OriginCell sale={info.row.original} />
          </span>
          {takesNoContract(info.row.original) ? null : (
            <span className="pt-1 xl:hidden">
              <ContractCell sale={info.row.original} choosing={list.awaitsContract} />
            </span>
          )}
        </span>
      ),
    }),
    helper.display({
      id: "product",
      header: "Produto · Safra",
      meta: { className: "whitespace-normal wrap-anywhere max-lg:hidden" },
      cell: (info) => productAndHarvest(info.row.original),
    }),
    helper.display({
      id: "quantity",
      header: "Quantidade",
      meta: { align: "right" },
      cell: (info) => (
        <span className="flex flex-col items-end">
          <Quantity value={info.row.original.quantity} unit="sc" also="kg" abbr={info.row.original.id === firstId} />
          <span className="lg:hidden">
            <ValueCell sale={info.row.original} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "price",
      header: "Preço",
      meta: { align: "right", className: "whitespace-normal" },
      cell: (info) => <PriceCell sale={info.row.original} />,
    }),
    helper.display({
      id: "value",
      header: "Valor",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <ValueCell sale={info.row.original} />,
    }),
    helper.display({
      id: "contract",
      header: "Contrato",
      meta: { className: "whitespace-normal max-xl:hidden" },
      cell: (info) => <ContractCell sale={info.row.original} choosing={list.awaitsContract} />,
    }),
    helper.display({
      id: "origin",
      header: "Origem",
      meta: { className: "max-lg:hidden" },
      cell: (info) => <OriginCell sale={info.row.original} />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => <CommercialStatusBadge status={info.row.original.status} record="sale" />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const total = sales.data?.meta.total;
  const empty = list.onlyAwaitsContract ? (
    <EmptyState
      icon={CircleCheck}
      title={SALES_TEXTS.noneWaitingTitle}
      description={SALES_TEXTS.noneWaitingText}
      action={
        <Button type="button" variant="outline" onClick={list.clearAll}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  ) : list.isFiltered ? (
    <FilteredEmpty
      description={
        list.status === "pending"
          ? SALES_TEXTS.noPending
          : list.params.unallocated
            ? SALES_TEXTS.noneOutside
            : SALES_TEXTS.filteredText
      }
      onClear={list.clearAll}
    />
  ) : (
    <EmptyState
      icon={BadgeDollarSign}
      title={SALES_TEXTS.emptyTitle}
      description={isFarm ? SALES_TEXTS.emptyTextFarm : SALES_TEXTS.emptyText}
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button type="button" variant="outline" onClick={list.openPeriod}>
            {SALES_TEXTS.changePeriod}
          </Button>
          {canMove ? (
            <Button asChild>
              <Link href={newMovementPath("exit")}>{SALES_TEXTS.registerExit}</Link>
            </Button>
          ) : null}
        </div>
      }
    />
  );

  const refreshAll = () => void queryClient.invalidateQueries({ queryKey: saleKeys.all });

  return (
    <div className="flex min-w-0 flex-col">
      <PageHeader
        title={SALES_TEXTS.title}
        count={<ListCount text={total === undefined ? null : saleCountText(total)} />}
        description={SALES_TEXTS.description}
      />
      <SalesTabs />
      <AttentionStrip title={SALES_TEXTS.stripTitle} lines={stripLines} className="mb-4" />
      <div className="mb-4 flex min-w-0 flex-col gap-3">
        {list.filterArea(labels)}
      </div>
      <DataTable<Sale>
        caption={SALES_TEXTS.caption}
        columns={columns}
        data={stripReady ? rows : undefined}
        total={total}
        getRowId={(sale) => sale.id}
        isPending={sales.isPending || !stripReady}
        isFetching={sales.isFetching}
        error={sales.error}
        onRetry={() => void sales.refetch()}
        empty={empty}
        pagination={{
          page: list.pagination.page,
          perPage: list.pagination.perPage,
          onPageChange: list.pagination.setPage,
          onPerPageChange: list.pagination.setPerPage,
        }}
        mobileRow={(sale) => (
          <div className="flex min-w-0 flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <span className="min-h-11 min-w-0 pt-2.5">
                <BuyerLink sale={sale} />
              </span>
              <div className="flex shrink-0 items-start gap-1">
                <span className="pt-2">
                  <CommercialStatusBadge status={sale.status} record="sale" />
                </span>
                <RowActions label={menuLabel(sale)} actions={actions(sale)} />
              </div>
            </div>
            <span className="text-sm text-muted-foreground">
              <DateTime value={sale.sold_on} format="date" />
            </span>
            <span className="text-sm wrap-anywhere">{productAndHarvest(sale)}</span>
            <span className="text-sm">
              <Quantity value={sale.quantity} unit="sc" also="kg" layout="inline" abbr={sale.id === firstId} />
            </span>
            {salePriceSummary(sale).kind === "none" && pricedValue(sale) === null ? null : (
              <span className="flex flex-wrap items-start gap-x-3 text-sm tabular-nums">
                <PriceCell sale={sale} />
                <ValueCell sale={sale} />
              </span>
            )}
            <span className="text-sm">
              <OriginCell sale={sale} />
            </span>
            {takesNoContract(sale) ? null : <ContractCell sale={sale} choosing={list.awaitsContract} />}
          </div>
        )}
      />
      <SalePriceDialog
        open={open && dialog?.kind === "define"}
        onOpenChange={setOpen}
        sale={dialog?.kind === "define" ? dialog.sale : null}
        onDone={(updated) => {
          refreshAll();
          if (updated) advances.saved(updated);
        }}
      />
      {advances.dialog}
      <CancelSaleDialog
        sale={dialog?.kind === "cancel" ? dialog.sale : null}
        open={open && dialog?.kind === "cancel"}
        onOpenChange={setOpen}
        onDone={refreshAll}
      />
      <OperationReverse target={reversing} onClose={() => setReversing(null)} onReversed={refreshAll} />
    </div>
  );
}

export function SalesPage() {
  const canRead = useCan("sale:read");
  return canRead ? <SalesList /> : <ForbiddenState />;
}
