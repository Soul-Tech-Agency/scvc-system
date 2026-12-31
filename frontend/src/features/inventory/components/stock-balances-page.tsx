"use client";

import { Boxes, CircleCheck } from "lucide-react";
import { useRef } from "react";
import { parseAsBoolean, parseAsString, parseAsStringLiteral } from "nuqs";

import {
  DataTable,
  createDataTableColumnHelper,
} from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL, FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { phoneChips } from "@/lib/filter-chip-sources";
import { clearWithHarvest, useHarvestFilter } from "@/lib/harvest-filter";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { EVERY_MOVEMENT_CREATE, REGISTER_MOVEMENT } from "@/lib/permissions";
import { isGrain, productCategory, productCategoryText, subcategoryLabel } from "@/lib/product-categories";
import { useProductChipName } from "@/lib/record-chip-names";
import {
  coveringTransferHref,
  type StockBalance,
  type StockBalanceListParams,
} from "@/lib/records/stock-balances";
import { productUnitSymbol } from "@/lib/units";
import { cn } from "@/lib/utils";

import { useStockBalances } from "../api/stock-balances";
import {
  NEGATIVE_BALANCE_TEXTS,
  NEGATIVE_FILTER_VALUE,
  NOT_FOR_GRAIN_TEXT,
  balanceCountText,
  harvestText,
  ownerText,
} from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { balanceQuery, harvestApiParams, ownerApiParams } from "../lib/stock-params";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { NegativeBalanceBadge, NegativeBalancesNotice } from "./negative-balances";
import { RowActions, type RowAction } from "./row-actions";
import { stockChip, useHarvestName, useOwnerName } from "./stock-filter-chips";
import {
  CategoryFilter,
  ClosedHarvestsSwitch,
  HarvestFilter,
  NegativeBalancesSwitch,
  OwnerFilter,
  ProductFilter,
  SubcategoryFilter,
  ZeroBalancesSwitch,
} from "./stock-filters";
import { TextLink } from "@/components/shared/text-link";

const AVERAGE_COST_NOTE =
  "Custo médio: o valor do estoque dividido pela quantidade. Vale para o que não é grão; os preços dos grãos ficam no financeiro.";
const ZERO_NOTE = "Saldos zerados aparecem em cinza.";

const balanceFilters = {
  produto: parseAsString,
  dono: parseAsString,
  safra: parseAsString,
  zerados: parseAsBoolean.withDefault(false),
  negativo: parseAsStringLiteral([NEGATIVE_FILTER_VALUE] as const),
  fechadas: parseAsBoolean.withDefault(false),
  categoria: parseAsString,
  tipo: parseAsString,
};

type FilterValues = {
  produto: string | null;
  dono: string | null;
  safra: string | null;
  zerados: boolean;
  negativo: typeof NEGATIVE_FILTER_VALUE | null;
  fechadas: boolean;
  categoria: string | null;
  tipo: string | null;
};

function balanceId(balance: StockBalance): string {
  return `${balance.product_id}:${balance.owner_id ?? ""}:${balance.harvest_id ?? ""}`;
}

function productName(balance: StockBalance): string {
  return balance.product_name ?? balance.product_id;
}

function BalanceQuantity({ balance, abbr }: { balance: StockBalance; abbr: boolean }) {
  const unit = productUnitSymbol(balance.unit);
  const zero = balance.quantity === 0;
  const hidden = balance.negative ? (
    <span className="sr-only">{NEGATIVE_BALANCE_TEXTS.hiddenQuantity} </span>
  ) : null;
  if (!unit) {
    return (
      <span className={cn("tabular-nums", balance.negative && "text-destructive")}>
        {hidden}
        {balance.quantity}
      </span>
    );
  }
  return (
    <>
      {hidden}
      <Quantity
        value={balance.quantity}
        unit={unit}
        also={isGrain(balance.category) && unit === "kg" ? "sc" : undefined}
        abbr={abbr}
        className={cn("items-end", zero && "text-muted-foreground", balance.negative && "text-destructive")}
      />
    </>
  );
}

function BalanceValue({ balance }: { balance: StockBalance }) {
  if (isGrain(balance.category)) return <EmptyValue hiddenText={NOT_FOR_GRAIN_TEXT} />;
  return <Money value={balance.value} />;
}

function AverageCost({ balance }: { balance: StockBalance }) {
  if (isGrain(balance.category)) return <EmptyValue hiddenText={NOT_FOR_GRAIN_TEXT} />;
  const unit = productUnitSymbol(balance.unit);
  if (balance.quantity <= 0 || balance.average_cost === null || !unit) return <EmptyValue />;
  return <Money value={balance.average_cost} per={unit} />;
}

function BalanceProduct({ balance }: { balance: StockBalance }) {
  const canSeeMovements = useCan("movement:read");
  const details = productCategoryText(balance.category, balance.subcategory);
  const name = productName(balance);
  return (
    <span className="flex flex-col">
      {canSeeMovements ? (
        <TextLink href={`/estoque/movimentos?${balanceQuery(balance)}`} className="self-start">
          {name}
        </TextLink>
      ) : (
        <span className="font-medium">{name}</span>
      )}
      {details ? <span className="text-sm text-muted-foreground">{details}</span> : null}
    </span>
  );
}

function BalanceOwner({ balance }: { balance: StockBalance }) {
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      <span>{ownerText(balance)}</span>
      {balance.negative ? <NegativeBalanceBadge /> : null}
    </span>
  );
}

function useBalanceActions() {
  const canSeeMovements = useCan("movement:read");
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  const canTransfer = useCan(EVERY_MOVEMENT_CREATE);
  return (balance: StockBalance): RowAction[] => [
    ...(canSeeMovements
      ? [{ label: "Ver movimentos", href: `/estoque/movimentos?${balanceQuery(balance)}` }]
      : []),
    ...(canTransfer && balance.negative
      ? [{ label: "Registrar transferência", href: coveringTransferHref(balance) }]
      : []),
    ...(canRegister
      ? [{ label: "Registrar movimento", href: `/estoque/movimentos/novo?${balanceQuery(balance)}` }]
      : []),
  ];
}

function actionsName(balance: StockBalance): string {
  const harvest = harvestText(balance);
  return [productName(balance), ownerText(balance), harvest].filter(Boolean).join(", ");
}

function averageCostHeader() {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span className="cursor-help underline decoration-dotted underline-offset-4">Custo médio</span>
      </TooltipTrigger>
      <TooltipContent className="max-w-xs">{AVERAGE_COST_NOTE}</TooltipContent>
    </Tooltip>
  );
}

function focusNegativeSwitch(container: HTMLElement | null): void {
  const switches = Array.from(container?.querySelectorAll<HTMLButtonElement>('[role="switch"]') ?? []);
  const target =
    switches.find((element) => element.labels?.[0]?.textContent === NEGATIVE_BALANCE_TEXTS.onlyNegative) ??
    container?.querySelector<HTMLElement>('button[aria-haspopup="dialog"]');
  target?.focus();
}

function BalancesList() {
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys: rawKeys } =
    useListFilters(balanceFilters);
  const harvest = useHarvestFilter(filters.safra);
  const onlyNegative = filters.negativo !== null;
  const canHideClosed = onlyNegative && harvest.harvestId === null;
  const hidesClosed = canHideClosed && !filters.fechadas;
  const activeKeys = harvest
    .activeKeys(rawKeys)
    .filter((key) => !(onlyNegative && key === "zerados") && (canHideClosed || key !== "fechadas"));
  const isFiltered = activeKeys.length > 0;
  const harvestName = useHarvestName(harvest.harvestId);
  const clearAll = () => clearWithHarvest(harvest, clearFilters, setFilters);
  const params: StockBalanceListParams = {
    ...pagination.apiParams,
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...ownerApiParams(filters.dono),
    ...harvestApiParams(harvest.harvestId),
    ...(filters.categoria ? { category: filters.categoria } : {}),
    ...(filters.tipo ? { subcategory: filters.tipo } : {}),
    ...(onlyNegative ? { negative: true } : filters.zerados ? { include_zero: true } : {}),
    ...(hidesClosed ? { exclude_closed_harvests: true } : {}),
  };
  const balances = useStockBalances(params);
  const actionsFor = useBalanceActions();
  const ownerName = useOwnerName(filters.dono);
  const productName = useProductChipName(filters.produto);
  const filterArea = useRef<HTMLDivElement>(null);

  if (isForbidden(balances.error)) return <ForbiddenState />;

  const rows = balances.data?.data;
  const firstGrain = rows?.find((balance) => isGrain(balance.category));
  const helper = createDataTableColumnHelper<StockBalance>();
  const columns = helper.columns([
    helper.display({
      id: "product",
      header: "Produto",
      meta: { className: "whitespace-normal" },
      cell: (info) => <BalanceProduct balance={info.row.original} />,
    }),
    helper.display({
      id: "owner",
      header: "Dono",
      meta: { className: "whitespace-normal" },
      cell: (info) => <BalanceOwner balance={info.row.original} />,
    }),
    helper.display({
      id: "harvest",
      header: "Safra",
      meta: { className: "whitespace-normal" },
      cell: (info) => harvestText(info.row.original) ?? <EmptyValue />,
    }),
    helper.display({
      id: "quantity",
      header: "Quantidade",
      meta: { align: "right" },
      cell: (info) => (
        <BalanceQuantity balance={info.row.original} abbr={info.row.original === firstGrain} />
      ),
    }),
    helper.display({
      id: "value",
      header: "Valor",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <BalanceValue balance={info.row.original} />,
    }),
    helper.display({
      id: "average",
      header: averageCostHeader,
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <AverageCost balance={info.row.original} />,
    }),
    helper.display({
      id: "value-and-average",
      header: "Valor e custo médio",
      meta: { align: "right", className: "lg:hidden" },
      cell: (info) => (
        <span className="flex flex-col items-end">
          <BalanceValue balance={info.row.original} />
          <AverageCost balance={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions name={actionsName(info.row.original)} actions={actionsFor(info.row.original)} />
      ),
    }),
  ]);

  const total = balances.data?.meta.total;
  const narrowed = activeKeys.some((key) => key !== "zerados");
  const negativeOnly = onlyNegative && activeKeys.every((key) => key === "negativo" || key === "fechadas");
  const empty = negativeOnly ? (
    <EmptyState
      icon={CircleCheck}
      title={NEGATIVE_BALANCE_TEXTS.emptyTitle}
      description={
        hidesClosed
          ? `${NEGATIVE_BALANCE_TEXTS.emptyText} ${NEGATIVE_BALANCE_TEXTS.closedHidden}`
          : NEGATIVE_BALANCE_TEXTS.emptyText
      }
      action={
        <Button type="button" variant="outline" onClick={clearAll}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  ) : narrowed ? (
    <FilteredEmpty
      description={
        hidesClosed
          ? `Nenhum saldo corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros. ${NEGATIVE_BALANCE_TEXTS.closedHidden}`
          : filters.zerados || onlyNegative
            ? "Nenhum saldo corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros."
            : "Nenhum saldo corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros. Saldos zerados não aparecem; ligue \"Mostrar saldos zerados\" para vê-los."
      }
      onClear={clearAll}
    />
  ) : (
    <EmptyState
      icon={Boxes}
      title="Nenhum saldo ainda"
      description="O estoque aparece aqui depois do primeiro movimento: uma entrada, um ticket ou uma compra."
      action={
        canRegister ? (
          <CreateLink href="/estoque/movimentos/novo">Registrar movimento</CreateLink>
        ) : null
      }
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Saldos"
        count={<ListCount text={total === undefined ? null : balanceCountText(total)} />}
        description={onlyNegative ? NEGATIVE_BALANCE_TEXTS.helper : filters.zerados ? ZERO_NOTE : undefined}
      />
      <NegativeBalancesNotice
        showAction={!onlyNegative}
        onShow={() => {
          focusNegativeSwitch(filterArea.current);
          setFilters({
            produto: null,
            dono: null,
            safra: harvest.toParam(null),
            zerados: null,
            negativo: NEGATIVE_FILTER_VALUE,
            fechadas: null,
            categoria: null,
            tipo: null,
          });
        }}
      />
      <div ref={filterArea} className="mb-4">
        <FilterBar<FilterValues>
          values={filters}
          onChange={(values) =>
            setFilters({
              ...values,
              tipo: values.categoria === filters.categoria ? values.tipo : null,
            })
          }
          renderFilters={(values, change) => (
            <>
              <FilterField kind="combobox">
                <ProductFilter value={values.produto} onChange={(produto) => change({ produto })} />
              </FilterField>
              <FilterField kind="select">
                <HarvestFilter
                  value={harvest.shown(values.safra)}
                  onChange={(safra) => change({ safra: harvest.toParam(safra) })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <CategoryFilter
                  value={values.categoria}
                  onChange={(categoria) => change({ categoria, tipo: null })}
                />
              </FilterField>
              <FilterField kind="switch">
                <NegativeBalancesSwitch
                  checked={values.negativo !== null}
                  onChange={(on) =>
                    change(
                      on
                        ? { negativo: NEGATIVE_FILTER_VALUE, zerados: false, safra: harvest.toParam(null) }
                        : { negativo: null, fechadas: false },
                    )
                  }
                />
              </FilterField>
              {values.negativo !== null && harvest.shown(values.safra) === null ? (
                <FilterField kind="switch">
                  <ClosedHarvestsSwitch
                    checked={values.fechadas}
                    onChange={(fechadas) => change({ fechadas })}
                  />
                </FilterField>
              ) : null}
            </>
          )}
          renderMore={(values, change) => (
            <>
              <FilterField kind="combobox">
                <OwnerFilter value={values.dono} onChange={(dono) => change({ dono })} />
              </FilterField>
              <FilterField kind="combobox">
                <SubcategoryFilter
                  category={values.categoria}
                  value={values.tipo}
                  onChange={(tipo) => change({ tipo })}
                />
              </FilterField>
              <FilterField kind="switch">
                <ZeroBalancesSwitch
                  checked={values.zerados}
                  onChange={(zerados) => change({ zerados })}
                  disabledHint={values.negativo !== null ? NEGATIVE_BALANCE_TEXTS.zeroDisabled : undefined}
                />
              </FilterField>
            </>
          )}
          moreActiveCount={[filters.dono, filters.tipo, filters.zerados && !onlyNegative].filter(Boolean).length}
          chips={[
            ...phoneChips([
              { key: "produto", label: "Produto", value: productName, onRemove: () => setFilters({ produto: null }) },
              {
                key: "categoria",
                label: "Categoria",
                value: filters.categoria ? (productCategory(filters.categoria)?.label ?? filters.categoria) : null,
                onRemove: () => setFilters({ categoria: null, tipo: null }),
              },
            ]),
            ...stockChip("dono", "Dono", filters.dono && ownerName, setFilters, { dono: null }),
            ...(harvest.harvestId && harvestName
              ? [
                  {
                    key: "safra",
                    label: "Safra",
                    value: harvestName,
                    onRemove: () => setFilters({ safra: harvest.clearedParam }),
                  },
                ]
              : []),
            ...stockChip(
              "tipo",
              "Tipo",
              filters.tipo && filters.categoria ? subcategoryLabel(filters.categoria, filters.tipo) : filters.tipo,
              setFilters,
              { tipo: null },
            ),
            ...stockChip(
              "negativo",
              NEGATIVE_BALANCE_TEXTS.badge,
              onlyNegative ? NEGATIVE_BALANCE_TEXTS.chipValue : null,
              setFilters,
              { negativo: null, fechadas: null },
            ),
            ...stockChip(
              "fechadas",
              NEGATIVE_BALANCE_TEXTS.closedChip,
              canHideClosed && filters.fechadas ? "mostrar" : null,
              setFilters,
              { fechadas: null },
            ),
            ...stockChip(
              "zerados",
              "Saldos zerados",
              filters.zerados && !onlyNegative ? "mostrar" : null,
              setFilters,
              { zerados: null },
            ),
          ]}
          filterCount={8}
          activeCount={activeKeys.length}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      <DataTable<StockBalance>
        caption="Saldos de estoque"
        columns={columns}
        data={rows}
        total={total}
        getRowId={balanceId}
        isPending={balances.isPending}
        isFetching={balances.isFetching}
        error={balances.error}
        onRetry={() => void balances.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(balance) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1">
              <BalanceProduct balance={balance} />
              <span className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted-foreground">
                <span>{[ownerText(balance), harvestText(balance)].filter(Boolean).join(" · ")}</span>
                {balance.negative ? <NegativeBalanceBadge /> : null}
              </span>
              {isGrain(balance.category) ? null : (
                <span className="text-sm text-muted-foreground">
                  Valor <BalanceValue balance={balance} /> · Custo médio{" "}
                  <AverageCost balance={balance} />
                </span>
              )}
            </div>
            <div className="flex items-start gap-1">
              <span className="pt-2 text-right text-sm">
                <BalanceQuantity balance={balance} abbr={balance === firstGrain} />
              </span>
              <RowActions name={actionsName(balance)} actions={actionsFor(balance)} />
            </div>
          </div>
        )}
      />
      <p className="mt-2 max-w-prose text-sm text-muted-foreground">{AVERAGE_COST_NOTE}</p>
    </div>
  );
}

export function StockBalancesPage() {
  const canRead = useCan("stock_balance:read");
  return canRead ? <BalancesList /> : <ForbiddenState />;
}
