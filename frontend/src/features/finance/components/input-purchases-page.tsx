"use client";

import { PackagePlus, TriangleAlert } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useRef, useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { FilterField } from "@/components/shared/filter-field";
import { openPeriodControl } from "../lib/open-period";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodDateParams, periodLabel, type PeriodValue, todayInBrasilia, usePeriodParams } from "@/lib/period";
import { INPUT_PURCHASE_UNDO_ASKS_REASON } from "@/lib/records/movements";

import { useInputPurchases, usePendingDeliveryCount, type InputPurchase } from "../api/input-purchases";
import type { InputPurchaseListParams } from "../api/keys";
import { areInputReceiptsActive, useFinanceSettings } from "../api/settings";
import { deliveryLabel } from "../lib/input-delivery";
import {
  INPUT_DELIVERY_LABELS,
  INPUT_PURCHASE_STATUSES,
  REMOVED_PRODUCT_LABEL,
  REMOVED_SUPPLIER_LABEL,
  inputPurchaseCountText,
  type InputPurchaseStatus,
} from "../lib/labels";
import { usePartnerChipName, useProductChipName } from "../lib/filter-names";
import { phoneChips } from "../lib/phone-chips";
import { isForbidden } from "../lib/page-errors";
import {
  OPERATION_PATHS,
  historyPath,
  inputPurchasePath,
  operationMovementsPath,
  purchaseRequestPath,
  titleHref,
} from "../lib/paths";
import { InputPurchaseStatusBadge } from "./finance-badges";
import { InputPurchaseGuard } from "./input-purchase-guard";
import { InputPurchaseReverse } from "./input-purchase-reverse";
import { PURCHASE_REQUEST_TEXTS } from "./purchase-request-value";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const DEFAULT_INPUT_PURCHASE_PERIOD = "30d";

export const INPUT_PURCHASES_TEXTS = {
  title: "Compras de insumos",
  description:
    "Diesel, adubo, sementes e peças que a companhia compra. Cada compra entra no estoque com o custo e gera a conta a pagar ao fornecedor.",
  create: "Registrar compra de insumos",
  caption: "Lista de compras de insumos",
  emptyTitle: "Nenhuma compra de insumos neste período",
  emptyText:
    "Registre aqui o diesel, o adubo, as sementes e as peças que a companhia compra. Cada compra entra no estoque com o custo e gera a conta a pagar.",
  filteredText:
    "Nenhuma compra corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  noInvoice: "sem nota",
  waitingDescription:
    "Diesel, adubo, sementes e peças que a companhia compra. Cada compra gera a conta a pagar ao fornecedor e entra no estoque na compra ou na chegada.",
  waitingEmptyText:
    "Registre aqui o diesel, o adubo, as sementes e as peças que a companhia compra. Cada compra gera a conta a pagar e entra no estoque na compra ou quando chegar.",
  pending: (count: number) => `Falta receber em ${inputPurchaseCountText(count)}`,
};

const PENDING_DELIVERY = "falta";
const DELIVERY_OPTIONS = [{ value: PENDING_DELIVERY, label: INPUT_DELIVERY_LABELS.awaiting }] as const;
const PENDING_DELIVERY_PATH = `${OPERATION_PATHS.inputPurchases}?entrega=${PENDING_DELIVERY}&periodo=todos`;

const STATUS_OPTIONS = [
  { value: "registered", label: "Registradas" },
  { value: "canceled", label: "Canceladas" },
  { value: "reverted", label: "Desfeitas" },
] as const;

const purchaseFilters = {
  fornecedor: parseAsString,
  produto: parseAsString,
  situacao: parseAsStringLiteral(INPUT_PURCHASE_STATUSES),
  entrega: parseAsStringLiteral([PENDING_DELIVERY]),
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  fornecedor: string | null;
  produto: string | null;
  situacao: InputPurchaseStatus | null;
  entrega: typeof PENDING_DELIVERY | null;
};

export function invoiceText(invoiceNumber: string | null): string {
  return invoiceNumber ? `NF ${invoiceNumber}` : INPUT_PURCHASES_TEXTS.noInvoice;
}

export function itemsText(purchase: Pick<InputPurchase, "items">): string {
  const [first, ...rest] = purchase.items;
  if (!first) return "";
  const name = first.product_name ?? REMOVED_PRODUCT_LABEL;
  if (rest.length === 0) return name;
  return `${name} e mais ${rest.length} ${rest.length === 1 ? "item" : "itens"}`;
}

function Delivery({ purchase }: { purchase: InputPurchase }) {
  const label = purchase.status === "registered" && !purchase.undone ? deliveryLabel(purchase.delivery) : null;
  if (label === null) return null;
  return (
    <span className="flex items-center gap-1 text-sm text-muted-foreground">
      {purchase.delivery === "received_with_difference" ? (
        <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
      ) : null}
      {label}
    </span>
  );
}

function useInputPurchaseActions() {
  const priced = useCan("input_purchase:read");
  const canSeeTitles = useCan("title:read");
  const canSeeMovements = useCan("movement:read");
  const canReverse = useCan("movement:create");
  const canUndoWithoutMovements = canSeeMovements || !INPUT_PURCHASE_UNDO_ASKS_REASON;
  const canReadRequests = useCan("purchase_request:read");
  const canSeeHistory = useCan("change_record:read");
  const see = (purchase: InputPurchase): RowAction => ({
    kind: "link",
    label: "Ver compra",
    href: inputPurchasePath(purchase.id),
  });
  if (!priced) return (purchase: InputPurchase): RowAction[] => [see(purchase)];
  return (purchase: InputPurchase, reverse: () => void): RowAction[] => [
    see(purchase),
    ...(canSeeTitles && purchase.title_id
      ? [{ kind: "link" as const, label: "Ver conta a pagar", href: titleHref(purchase.title_id, "payable") }]
      : []),
    ...(canSeeMovements
      ? [
          {
            kind: "link" as const,
            label: "Ver movimentos",
            href: operationMovementsPath("input_purchase", purchase.id),
          },
        ]
      : []),
    ...(canReverse && canUndoWithoutMovements && purchase.status === "registered" && !purchase.undone
      ? [{ kind: "select" as const, label: "Estornar compra", onSelect: reverse }]
      : []),
    ...(purchase.purchase_request_id && canReadRequests
      ? [
          {
            kind: "link" as const,
            label: PURCHASE_REQUEST_TEXTS.see,
            href: purchaseRequestPath(purchase.purchase_request_id),
          },
        ]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("input_purchase", purchase.id) }]
      : []),
  ];
}

function InputPurchasesList() {
  const priced = useCan("input_purchase:read");
  const canReadPartners = useCan("partner:read");
  const canReadProducts = useCan("product:read");
  const canCreate = useCan("input_purchase:create");
  const periodRef = useRef<HTMLDivElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const filtersSupplier = priced || canReadPartners;
  const filtersProduct = priced || canReadProducts;
  const settings = useFinanceSettings();
  const receiptsActive = areInputReceiptsActive(settings.data);
  const companyId = useActiveCompany()?.company.id;
  const [waitsIn, setWaitsIn] = useState<string | undefined>();
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(purchaseFilters);
  const supplierChipName = usePartnerChipName(filters.fornecedor);
  const productChipName = useProductChipName(filters.produto);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_INPUT_PURCHASE_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const params: InputPurchaseListParams = {
    ...pagination.apiParams,
    ...periodDateParams(period.value, today),
    ...(filters.fornecedor ? { supplier_id: filters.fornecedor } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(filters.situacao ? { status: filters.situacao } : {}),
    ...(filters.entrega ? { pending_delivery: true } : {}),
  };
  const purchases = useInputPurchases(params);
  const waitsHere =
    !purchases.isPlaceholderData && (purchases.data?.data ?? []).some((each) => each.awaits_delivery === true);
  if (waitsHere && waitsIn !== companyId) setWaitsIn(companyId);
  const showsDelivery =
    receiptsActive || filters.entrega !== null || waitsHere || (waitsIn !== undefined && waitsIn === companyId);
  const offersPending = showsDelivery && filters.entrega === null;
  const pending = usePendingDeliveryCount({ enabled: offersPending });
  const pendingCount = offersPending && !pending.isError ? (pending.data ?? 0) : 0;
  const actionsFor = useInputPurchaseActions();
  const [reversing, setReversing] = useState<InputPurchase | null>(null);

  if (isForbidden(purchases.error)) return <ForbiddenState />;

  const periodChanged = period.value.preset !== DEFAULT_INPUT_PURCHASE_PERIOD;
  const activeCount = activeKeys.length + Number(periodChanged);
  const isFiltered = activeCount > 0;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const supplierName = (purchase: InputPurchase) => purchase.supplier_name ?? REMOVED_SUPPLIER_LABEL;
  const menuLabel = (purchase: InputPurchase) => `Ações da compra de insumos de ${supplierName(purchase)}`;
  const actions = (purchase: InputPurchase) => actionsFor(purchase, () => setReversing(purchase));
  const createLink = canCreate ? (
    <CreateLink href={OPERATION_PATHS.newInputPurchase}>{INPUT_PURCHASES_TEXTS.create}</CreateLink>
  ) : null;

  const helper = createDataTableColumnHelper<InputPurchase>();
  const columns = helper.columns([
    helper.display({
      id: "purchase",
      header: "Compra",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <TextLink href={inputPurchasePath(info.row.original.id)} className="wrap-anywhere">
            {supplierName(info.row.original)}
          </TextLink>
          <span className="text-sm text-muted-foreground">
            <DateTime value={info.row.original.purchased_on} format="date" />
            {` · ${invoiceText(info.row.original.invoice_number)}`}
          </span>
          <span className="text-sm lg:hidden">{itemsText(info.row.original)}</span>
        </span>
      ),
    }),
    helper.display({
      id: "items",
      header: "Itens",
      meta: { className: "whitespace-normal wrap-anywhere max-lg:hidden" },
      cell: (info) => itemsText(info.row.original),
    }),
    ...(priced
      ? [
          helper.display({
            id: "total",
            header: "Total",
            meta: { align: "right" },
            cell: (info) => <Money value={info.row.original.total} />,
          }),
        ]
      : []),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <InputPurchaseStatusBadge status={info.row.original.status} />
          {showsDelivery ? <Delivery purchase={info.row.original} /> : null}
        </span>
      ),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const total = purchases.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty description={INPUT_PURCHASES_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={PackagePlus}
      title={INPUT_PURCHASES_TEXTS.emptyTitle}
      description={receiptsActive ? INPUT_PURCHASES_TEXTS.waitingEmptyText : INPUT_PURCHASES_TEXTS.emptyText}
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button type="button" variant="outline" onClick={() => openPeriodControl(periodRef.current, areaRef.current)}>
            Mudar o período
          </Button>
          {createLink}
        </div>
      }
    />
  );

  const values: FilterValues = {
    period: period.value,
    fornecedor: filters.fornecedor,
    produto: filters.produto,
    situacao: filters.situacao,
    entrega: filters.entrega,
  };

  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  const filterChips = phoneChips([
    {
      key: "fornecedor",
      label: "Fornecedor",
      value: supplierChipName,
      onRemove: () => setFilters({ fornecedor: null }),
    },
    {
      key: "produto",
      label: "Produto",
      value: productChipName,
      onRemove: () => setFilters({ produto: null }),
    },
    {
      key: "situacao",
      label: "Situação",
      value: STATUS_OPTIONS.find((option) => option.value === filters.situacao)?.label ?? null,
      onRemove: () => setFilters({ situacao: null }),
    },
    {
      key: "entrega",
      label: "Entrega",
      value: filters.entrega ? INPUT_DELIVERY_LABELS.awaiting : null,
      onRemove: () => setFilters({ entrega: null }),
    },
    {
      key: "periodo",
      label: "Período",
      value: periodChanged ? periodLabel(period.value, "Período") : null,
      onRemove: () => period.setValue({ preset: DEFAULT_INPUT_PURCHASE_PERIOD, from: null, to: null }),
    },
  ]);

  const filterArea: ReactNode = (
    <div ref={areaRef}>
      <FilterBar<FilterValues>
        values={values}
        onChange={apply}
        renderFilters={(draft, change) => (
          <>
            <FilterField kind="period">
              <div ref={periodRef}>
                <PeriodFilter value={draft.period} active={draft.period.preset !== DEFAULT_INPUT_PURCHASE_PERIOD} allowAll onChange={(next) => change({ period: next })} />
              </div>
            </FilterField>
            {filtersSupplier ? (
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label="Fornecedor"
                  allOptionLabel="Todos os fornecedores"
                  value={draft.fornecedor}
                  onChange={(fornecedor) => change({ fornecedor })}
                />
              </FilterField>
            ) : null}
            {filtersProduct ? (
              <FilterField kind="combobox">
                <ProductCombobox
                  variant="filter"
                  label="Produto"
                  allOptionLabel="Todos os produtos"
                  value={draft.produto}
                  onChange={(produto) => change({ produto })}
                />
              </FilterField>
            ) : null}
            <FilterField kind="select">
              <FilterSelect
                label="Situação"
                allLabel="Todas"
                options={STATUS_OPTIONS}
                value={draft.situacao}
                onChange={(next) =>
                  change({ situacao: INPUT_PURCHASE_STATUSES.find((each) => each === next) ?? null })
                }
              />
            </FilterField>
            {showsDelivery ? (
              <FilterField kind="select">
                <FilterSelect
                  label="Entrega"
                  allLabel="Todas"
                  options={DELIVERY_OPTIONS}
                  value={draft.entrega}
                  onChange={(next) => change({ entrega: next === PENDING_DELIVERY ? PENDING_DELIVERY : null })}
                />
              </FilterField>
            ) : null}
          </>
        )}
        chips={filterChips}
        filterCount={2 + Number(filtersSupplier) + Number(filtersProduct) + Number(showsDelivery)}
        activeCount={activeCount}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
    </div>
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={INPUT_PURCHASES_TEXTS.title}
        count={
          <>
            <ListCount text={total === undefined ? null : inputPurchaseCountText(total)} />
            {pendingCount > 0 ? (
              <span className="block">
                <TextLink
                  href={PENDING_DELIVERY_PATH}
                  className="max-md:inline-flex max-md:min-h-11 max-md:items-center"
                  onClick={focusPageHeading}
                >
                  {INPUT_PURCHASES_TEXTS.pending(pendingCount)}
                </TextLink>
              </span>
            ) : null}
          </>
        }
        description={receiptsActive ? INPUT_PURCHASES_TEXTS.waitingDescription : INPUT_PURCHASES_TEXTS.description}
        primaryAction={createLink}
      />
      <div className="mb-4">{filterArea}</div>
      <DataTable<InputPurchase>
        caption={INPUT_PURCHASES_TEXTS.caption}
        columns={columns}
        data={purchases.data?.data}
        total={total}
        getRowId={(purchase) => purchase.id}
        isPending={purchases.isPending}
        isFetching={purchases.isFetching}
        error={purchases.error}
        onRetry={() => void purchases.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(purchase) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <TextLink href={inputPurchasePath(purchase.id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {supplierName(purchase)}
              </TextLink>
              <div className="flex shrink-0 items-start gap-1">
                <span className="pt-2">
                  <InputPurchaseStatusBadge status={purchase.status} />
                </span>
                <RowActions label={menuLabel(purchase)} actions={actions(purchase)} />
              </div>
            </div>
            <span className="text-sm text-muted-foreground">
              <DateTime value={purchase.purchased_on} format="date" />
              {` · ${invoiceText(purchase.invoice_number)}`}
            </span>
            <span className="text-sm wrap-anywhere">{itemsText(purchase)}</span>
            {showsDelivery ? <Delivery purchase={purchase} /> : null}
            {priced ? (
              <span className="text-sm">
                <Money value={purchase.total} />
              </span>
            ) : null}
          </div>
        )}
      />
      <InputPurchaseReverse
        purchase={reversing}
        onClose={() => setReversing(null)}
        onReversed={() => void purchases.refetch()}
      />
    </div>
  );
}

export function InputPurchasesPage() {
  return (
    <InputPurchaseGuard>
      <InputPurchasesList />
    </InputPurchaseGuard>
  );
}
