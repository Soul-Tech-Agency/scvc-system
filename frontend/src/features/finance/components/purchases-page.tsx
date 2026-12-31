"use client";

import { useQueryClient } from "@tanstack/react-query";
import { ShoppingCart } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";

import { AttentionButton, AttentionStrip } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { PurchaseTabs } from "@/components/shared/purchase-tabs";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatCount, formatMoney } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";
import { cn } from "@/lib/utils";

import { purchaseKeys, type PurchaseListParams } from "../api/keys";
import { usePendingPurchaseCount, usePurchases, type Purchase } from "../api/purchases";
import {
  producerName,
  productAndHarvest,
  purchaseCountText,
  purchaseParts,
  purchasePrice,
  purchasePriceSource,
} from "../lib/commercial";
import { isForbidden } from "../lib/page-errors";
import { COMMERCIAL_PATHS, historyPath, movementPath, purchasePath, titleHref } from "../lib/paths";
import { useAdvanceOffers } from "./advance-offers";
import { useChipLabels, useCommercialFilters } from "./commercial-filters";
import { CommercialStatusBadge } from "./finance-badges";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PurchasePrice } from "./operation-parts";
import { OperationReverse, reverseTargetOf, type ReverseTarget } from "./operation-reverse";
import { PurchasePriceDialog } from "./purchase-price-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const PURCHASES_TEXTS = {
  title: "Compras de grão",
  description:
    "O grão que a companhia compra do produtor passa do saldo dele para o estoque da companhia, com o preço e a conta a pagar.",
  create: "Registrar compra",
  caption: "Lista de compras de grão",
  stripTitle: "Compras que precisam de você",
  seePending: "Ver compras",
  emptyTitle: "Nenhuma compra neste período",
  emptyText:
    "A compra de grão passa o grão do saldo do produtor para o estoque da companhia, com o preço e a conta a pagar. Escolha um período maior para ver mais.",
  changePeriod: "Mudar o período",
  filteredText:
    "Nenhuma compra corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
};

export function pendingPurchasesLine(count: number): string {
  return count === 1
    ? "1 compra está sem preço e ainda não gerou conta a pagar."
    : `${formatCount(count)} compras estão sem preço e ainda não geraram conta a pagar.`;
}

function usePurchaseActions() {
  const canUpdate = useCan("purchase:update");
  const canSeeTitles = useCan("title:read");
  const canSeeMovements = useCan("movement:read");
  const canReverse = useCan("movement:create");
  const canSeeHistory = useCan("change_record:read");
  return (purchase: Purchase, handlers: { price: () => void; reverse: () => void }): RowAction[] => [
    { kind: "link", label: "Ver compra", href: purchasePath(purchase.id) },
    ...(canUpdate && purchase.status === "pending"
      ? [{ kind: "select" as const, label: "Definir preço", onSelect: handlers.price }]
      : []),
    ...(canSeeTitles && purchase.title_id
      ? [{ kind: "link" as const, label: "Ver conta a pagar", href: titleHref(purchase.title_id, "payable") }]
      : []),
    ...(canSeeMovements && purchase.stock_movement_id
      ? [{ kind: "link" as const, label: "Ver movimento", href: movementPath(purchase.stock_movement_id) }]
      : []),
    ...(canReverse &&
    purchase.stock_movement_id &&
    (purchase.status === "priced" || purchase.status === "pending")
      ? [{ kind: "select" as const, label: "Estornar compra", onSelect: handlers.reverse }]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("purchase", purchase.id) }]
      : []),
  ];
}

export function netLineText(purchase: Pick<Purchase, "withheld_value" | "net_value">): string | null {
  if (purchase.withheld_value === null || purchase.withheld_value <= 0 || purchase.net_value === null) return null;
  return `A pagar ${formatMoney(purchase.net_value)}`;
}

function ValueCell({ purchase, align = "end" }: { purchase: Purchase; align?: "start" | "end" }) {
  const net = netLineText(purchase);
  return (
    <span className={align === "end" ? "flex flex-col items-end" : "flex flex-col items-start"}>
      <Money value={purchase.value} />
      {net ? <span className="text-sm text-muted-foreground tabular-nums">{net}</span> : null}
    </span>
  );
}

function PriceCell({ purchase, align = "end" }: { purchase: Purchase; align?: "start" | "end" }) {
  if (purchasePrice(purchase) === null) return <EmptyValue />;
  const source = purchasePriceSource(purchase);
  return (
    <span className={align === "end" ? "flex flex-col items-end" : "flex flex-col items-start"}>
      <PurchasePrice purchase={purchase} />
      {source ? <span className="text-sm text-muted-foreground wrap-anywhere">{source}</span> : null}
    </span>
  );
}

function PurchasesList() {
  const canCreate = useCan("purchase:create");
  const queryClient = useQueryClient();
  const list = useCommercialFilters("purchase");
  const { partner, ...rest } = list.params;
  const params: PurchaseListParams = { ...rest, ...(partner ? { producer_id: partner } : {}) };
  const purchases = usePurchases(params);
  const purchasesError = usePageError(purchases);
  const pending = usePendingPurchaseCount();
  const actionsFor = usePurchaseActions();
  const [pricing, setPricing] = useState<Purchase | null>(null);
  const advances = useAdvanceOffers();
  const [reversing, setReversing] = useState<ReverseTarget | null>(null);
  const rows = purchases.data?.data;
  const chipRow = rows?.find((row) => row.contract_id === list.chipIds.contract);
  const labels = useChipLabels(list.chipIds, {
    contract: chipRow ? (chipRow.contract_number ?? chipRow.contract_partner_name) : undefined,
  });

  if (isForbidden(purchasesError)) return <ForbiddenState />;

  const pendingCount = pending.data ?? 0;
  const stripLines =
    pending.data !== undefined && pendingCount > 0 && list.status !== "pending"
      ? [
          {
            id: "pending",
            text: pendingPurchasesLine(pendingCount),
            actions: <AttentionButton onClick={list.showPending}>{PURCHASES_TEXTS.seePending}</AttentionButton>,
          },
        ]
      : [];
  const stripReady = !pending.isPending || pending.isError;

  const createLink = canCreate ? <CreateLink href={COMMERCIAL_PATHS.newPurchase}>{PURCHASES_TEXTS.create}</CreateLink> : null;
  const menuLabel = (purchase: Purchase) => `Ações da compra de ${producerName(purchase)}`;
  const actions = (purchase: Purchase) =>
    actionsFor(purchase, {
      price: () => setPricing(purchase),
      reverse: () => setReversing(reverseTargetOf("purchase", purchase, purchase.stock_movement_id)),
    });
  const firstId = rows?.[0]?.id;

  const helper = createDataTableColumnHelper<Purchase>();
  const columns = helper.columns([
    helper.display({
      id: "purchase",
      header: "Compra",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <TextLink href={purchasePath(info.row.original.id)} className="wrap-anywhere">
            {producerName(info.row.original)}
          </TextLink>
          <span className="text-sm text-muted-foreground">
            <DateTime value={info.row.original.purchased_on} format="date" />
          </span>
          <span className="text-sm wrap-anywhere lg:hidden">{productAndHarvest(info.row.original)}</span>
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
            <ValueCell purchase={info.row.original} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "price",
      header: "Preço",
      meta: { align: "right", className: "whitespace-normal" },
      cell: (info) => <PriceCell purchase={info.row.original} />,
    }),
    helper.display({
      id: "value",
      header: "Valor",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <ValueCell purchase={info.row.original} />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => <CommercialStatusBadge status={info.row.original.status} record="purchase" />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const total = purchases.data?.meta.total;
  const empty = list.isFiltered ? (
    <FilteredEmpty description={PURCHASES_TEXTS.filteredText} onClear={list.clearAll} />
  ) : (
    <EmptyState
      icon={ShoppingCart}
      title={PURCHASES_TEXTS.emptyTitle}
      description={PURCHASES_TEXTS.emptyText}
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button type="button" variant="outline" onClick={list.openPeriod}>
            {PURCHASES_TEXTS.changePeriod}
          </Button>
          {createLink}
        </div>
      }
    />
  );

  return (
    <div className="flex min-w-0 flex-col">
      <PageHeader
        title={PURCHASES_TEXTS.title}
        count={<ListCount text={total === undefined ? null : purchaseCountText(total)} />}
        description={PURCHASES_TEXTS.description}
        primaryAction={createLink}
      />
      <PurchaseTabs />
      <AttentionStrip title={PURCHASES_TEXTS.stripTitle} lines={stripLines} className="mb-4" />
      <div className="mb-4 flex min-w-0 flex-col gap-3">
        {list.filterArea(labels)}
      </div>
      <DataTable<Purchase>
        caption={PURCHASES_TEXTS.caption}
        columns={columns}
        data={stripReady ? rows : undefined}
        total={total}
        getRowId={(purchase) => purchase.id}
        isPending={purchases.isPending || !stripReady}
        isFetching={purchases.isFetching}
        error={purchases.error}
        onRetry={() => void purchases.refetch()}
        empty={empty}
        pagination={{
          page: list.pagination.page,
          perPage: list.pagination.perPage,
          onPageChange: list.pagination.setPage,
          onPerPageChange: list.pagination.setPerPage,
        }}
        mobileRow={(purchase) => (
          <div className="flex min-w-0 flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <TextLink href={purchasePath(purchase.id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {producerName(purchase)}
              </TextLink>
              <RowActions label={menuLabel(purchase)} actions={actions(purchase)} />
            </div>
            <span className="text-sm text-muted-foreground">
              <DateTime value={purchase.purchased_on} format="date" />
            </span>
            <span className="text-sm wrap-anywhere">{productAndHarvest(purchase)}</span>
            <span className="text-sm">
              <Quantity value={purchase.quantity} unit="sc" also="kg" layout="inline" abbr={purchase.id === firstId} />
            </span>
            {purchasePrice(purchase) === null && purchase.value === null ? null : (
              <span className={cn("flex gap-x-1 text-sm tabular-nums", purchaseParts(purchase) ? "flex-col" : "flex-wrap")}>
                <PurchasePrice purchase={purchase} />
                {purchaseParts(purchase) ? null : <span aria-hidden="true">·</span>}
                <Money value={purchase.value} />
              </span>
            )}
            {netLineText(purchase) ? (
              <span className="text-sm text-muted-foreground tabular-nums">{netLineText(purchase)}</span>
            ) : null}
            <span>
              <CommercialStatusBadge status={purchase.status} record="purchase" />
            </span>
          </div>
        )}
      />
      <PurchasePriceDialog
        open={pricing !== null}
        onOpenChange={(open) => {
          if (!open) setPricing(null);
        }}
        purchase={pricing}
        onPriced={advances.saved}
      />
      {advances.dialog}
      <OperationReverse
        target={reversing}
        onClose={() => setReversing(null)}
        onReversed={() => void queryClient.invalidateQueries({ queryKey: purchaseKeys.all })}
      />
    </div>
  );
}

export const PURCHASE_REQUESTS_PATH = "/comercial/compras/pedidos";

function PurchaseRequestsRedirect() {
  const router = useRouter();
  useEffect(() => {
    router.replace(PURCHASE_REQUESTS_PATH);
  }, [router]);
  return <LoadingState />;
}

export function PurchasesPage() {
  const canRead = useCan("purchase:read");
  const canReadRequests = useCan("purchase_request:read");
  if (canRead) return <PurchasesList />;
  return canReadRequests ? <PurchaseRequestsRedirect /> : <ForbiddenState />;
}
