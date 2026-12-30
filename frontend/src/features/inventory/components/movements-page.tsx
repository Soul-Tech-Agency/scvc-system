"use client";

import { ArrowLeftRight } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useRef, useState } from "react";

import {
  DataTable,
  createDataTableColumnHelper,
} from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Quantity } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan, useCanAny } from "@/lib/account/active-company-context";
import { periodChipValue, phoneChips } from "@/lib/filter-chip-sources";
import { clearWithHarvest, useHarvestFilter } from "@/lib/harvest-filter";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { REGISTER_MOVEMENT } from "@/lib/permissions";
import { useProductChipName } from "@/lib/record-chip-names";
import type { Movement, MovementListParams } from "@/lib/records/movements";

import { useMovements } from "../api/movements";
import {
  MOVEMENT_KINDS,
  MOVEMENT_KIND_LABELS,
  MOVEMENT_ORIGINS,
  ORIGIN_LABELS,
  movementCountText,
} from "../lib/labels";
import {
  movementHarvestText,
  movementOwnerText,
  movementProduct,
  movementQuantity,
  otherCompanySide,
} from "../lib/movement-view";
import { isForbidden } from "../lib/page-errors";
import { harvestApiParams, ownerApiParams } from "../lib/stock-params";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { MovementBadges } from "./movement-kind-badge";
import { OriginText } from "./origin-text";
import { stockChip, useHarvestName, useOwnerName } from "./stock-filter-chips";
import { HarvestFilter, OwnerFilter, ProductFilter } from "./stock-filters";
import { TextLink } from "@/components/shared/text-link";

const DESCRIPTION =
  "Tudo o que entrou, saiu ou mudou de dono no estoque. Um movimento não é editado nem apagado: um erro se corrige com um novo movimento ou um estorno.";
const DEFAULT_PERIOD = "30d";

const movementFilters = {
  tipo: parseAsStringLiteral(MOVEMENT_KINDS),
  produto: parseAsString,
  dono: parseAsString,
  safra: parseAsString,
  usada_na_safra: parseAsString,
  origem: parseAsStringLiteral(MOVEMENT_ORIGINS),
  origem_id: parseAsString,
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

const KIND_OPTIONS = MOVEMENT_KINDS.map((kind) => ({ value: kind, label: MOVEMENT_KIND_LABELS[kind] }));

type FilterValues = {
  period: PeriodValue;
  tipo: (typeof MOVEMENT_KINDS)[number] | null;
  produto: string | null;
  dono: string | null;
  safra: string | null;
  usada_na_safra: string | null;
};

function MovementQuantity({ movement, companyId }: { movement: Movement; companyId: string }) {
  const quantity = movementQuantity(movement, companyId);
  if (!quantity) return <EmptyValue />;
  if (!quantity.unit) return <span className="tabular-nums">{quantity.value}</span>;
  return <Quantity value={quantity.value} unit={quantity.unit} signed={quantity.signed} />;
}

function MovementHarvest({ movement, companyId }: { movement: Movement; companyId: string }) {
  const harvest = movementHarvestText(movement, companyId);
  if (harvest === null) return <EmptyValue />;
  const other = otherCompanySide(movement, companyId);
  return (
    <>
      {other === "from" ? <><EmptyValue /> → </> : null}
      {harvest}
      {other === "to" ? <> → <EmptyValue /></> : null}
    </>
  );
}

function MovementLink({ movement, companyId }: { movement: Movement; companyId: string }) {
  return (
    <TextLink href={`/estoque/movimentos/${movement.id}`} className="self-start">
      {movementProduct(movement, companyId) || "Movimento"}
    </TextLink>
  );
}

function MovementReason({ reason }: { reason: Movement["reason"] }) {
  if (!reason) return null;
  return (
    <span title={reason} className="line-clamp-2 text-sm whitespace-normal text-muted-foreground wrap-anywhere">
      {`Motivo: ${reason}`}
    </span>
  );
}

function openPeriod(container: HTMLElement | null): void {
  const buttons = Array.from(container?.querySelectorAll("button") ?? []);
  const target =
    buttons.find((button) => button.textContent?.startsWith("Período")) ??
    buttons.find((button) => button.textContent?.startsWith("Filtros"));
  target?.focus();
  target?.click();
}

function MovementsList() {
  const companyId = useActiveCompany()?.company.id ?? "";
  const canCreate = useCanAny(REGISTER_MOVEMENT);
  const filtersRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys: rawKeys } = useListFilters(movementFilters);
  const fromRecord = Boolean(filters.origem && filters.origem_id);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({
    defaultPreset: fromRecord ? "todos" : DEFAULT_PERIOD,
    allowAll: fromRecord,
  });
  const [today] = useState(() => todayInBrasilia());
  const harvestFilter = useHarvestFilter(filters.safra, { skip: fromRecord });
  const harvestId = harvestFilter.harvestId;
  const activeKeys = harvestFilter.activeKeys(rawKeys);
  const params: MovementListParams = {
    ...pagination.apiParams,
    ...period.apiParams(today),
    ...(filters.tipo ? { kind: filters.tipo } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...ownerApiParams(filters.dono),
    ...harvestApiParams(harvestId),
    ...(filters.usada_na_safra ? { used_in_harvest_id: filters.usada_na_safra } : {}),
    ...(fromRecord && filters.origem && filters.origem_id
      ? { origin: filters.origem, origin_id: filters.origem_id }
      : {}),
  };
  const movements = useMovements(params);
  const ownerName = useOwnerName(filters.dono);
  const productName = useProductChipName(filters.produto);
  const harvestName = useHarvestName(harvestId);
  const usedHarvestName = useHarvestName(filters.usada_na_safra);

  if (isForbidden(movements.error)) return <ForbiddenState />;

  const narrowed =
    fromRecord || activeKeys.some((key) => key !== "origem" && key !== "origem_id");
  const periodChanged = !fromRecord && period.value.preset !== DEFAULT_PERIOD;
  const isFiltered = narrowed || periodChanged;
  const activeCount =
    activeKeys.filter((key) => key !== "origem" && key !== "origem_id").length +
    (periodChanged ? 1 : 0);

  const clearAll = () => {
    clearWithHarvest(harvestFilter, clearFilters, setFilters);
    void setPeriodKeys(null);
  };

  const removeOrigin = () => setFilters({ origem: null, origem_id: null });

  const helper = createDataTableColumnHelper<Movement>();
  const columns = helper.columns([
    helper.display({
      id: "product",
      header: "Produto",
      meta: { className: "whitespace-normal" },
      cell: (info) => <MovementLink movement={info.row.original} companyId={companyId} />,
    }),
    helper.display({
      id: "kind",
      header: "Tipo",
      cell: (info) => (
        <span className="flex max-w-64 flex-col items-start gap-1">
          <MovementBadges
            kind={info.row.original.kind}
            reversed={info.row.original.reversed_by_id !== null}
          />
          <span className="text-sm lg:hidden">
            <OriginText movement={info.row.original} />
          </span>
          <MovementReason reason={info.row.original.reason} />
        </span>
      ),
    }),
    helper.display({
      id: "owner",
      header: "Dono",
      meta: { className: "whitespace-normal" },
      cell: (info) => movementOwnerText(info.row.original, companyId),
    }),
    helper.display({
      id: "harvest",
      header: "Safra",
      meta: { className: "whitespace-normal" },
      cell: (info) => <MovementHarvest movement={info.row.original} companyId={companyId} />,
    }),
    helper.display({
      id: "origin",
      header: "Origem",
      meta: { className: "max-lg:hidden" },
      cell: (info) => <OriginText movement={info.row.original} />,
    }),
    helper.display({
      id: "quantity",
      header: "Quantidade",
      meta: { align: "right" },
      cell: (info) => <MovementQuantity movement={info.row.original} companyId={companyId} />,
    }),
    helper.display({
      id: "when",
      header: "Quando",
      meta: { align: "right" },
      cell: (info) => <DateTime value={info.row.original.occurred_at} />,
    }),
  ]);

  const total = movements.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty
      description="Nenhum movimento corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros."
      onClear={clearAll}
    />
  ) : (
    <EmptyState
      icon={ArrowLeftRight}
      title="Nenhum movimento neste período"
      description="Cada entrada, saída, transferência, ajuste ou perda do estoque aparece aqui. Escolha um período maior para ver mais."
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button type="button" variant="outline" onClick={() => openPeriod(filtersRef.current)}>
            Mudar o período
          </Button>
          {canCreate ? (
            <CreateLink href="/estoque/movimentos/novo">Registrar movimento</CreateLink>
          ) : null}
        </div>
      }
    />
  );

  const values: FilterValues = {
    period: period.value,
    tipo: filters.tipo,
    produto: filters.produto,
    dono: filters.dono,
    safra: filters.safra,
    usada_na_safra: filters.usada_na_safra,
  };

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Movimentos"
        count={<ListCount text={total === undefined ? null : movementCountText(total)} />}
        description={DESCRIPTION}
        primaryAction={
          canCreate ? (
            <CreateLink href="/estoque/movimentos/novo">Registrar movimento</CreateLink>
          ) : null
        }
      />
      <div ref={filtersRef} className="mb-4 flex flex-col gap-3">
        <FilterBar<FilterValues>
          values={values}
          onChange={({ period: nextPeriod, ...rest }) => {
            setFilters(rest);
            period.setValue(nextPeriod);
          }}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="period">
                <PeriodFilter
                  value={draft.period} active={draft.period.preset !== (fromRecord ? "todos" : DEFAULT_PERIOD)}
                  allowAll={fromRecord}
                  onChange={(next) => change({ period: next })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Tipo"
                  allOptionLabel="Todos"
                  options={KIND_OPTIONS}
                  value={draft.tipo}
                  onChange={(next) =>
                    change({ tipo: KIND_OPTIONS.find((option) => option.value === next)?.value ?? null })
                  }
                />
              </FilterField>
              <FilterField kind="combobox">
                <ProductFilter value={draft.produto} onChange={(produto) => change({ produto })} />
              </FilterField>
            </>
          )}
          renderMore={(draft, change) => (
            <>
              <FilterField kind="combobox">
                <OwnerFilter value={draft.dono} onChange={(dono) => change({ dono })} />
              </FilterField>
              <FilterField kind="select">
                <HarvestFilter
                  value={harvestFilter.shown(draft.safra)}
                  onChange={(safra) => change({ safra: harvestFilter.toParam(safra) })}
                />
              </FilterField>
              <FilterField kind="select">
                <HarvestFilter
                  label="Usado na safra"
                  withoutHarvest={false}
                  value={draft.usada_na_safra}
                  onChange={(usada_na_safra) => change({ usada_na_safra })}
                />
              </FilterField>
            </>
          )}
          moreActiveCount={[filters.dono, harvestId, filters.usada_na_safra].filter(Boolean).length}
          chips={[
            ...(fromRecord && filters.origem
              ? [{ key: "origem", label: `Origem: ${ORIGIN_LABELS[filters.origem]}`, onRemove: removeOrigin }]
              : []),
            ...phoneChips([
              {
                key: "periodo",
                label: "Período",
                value: periodChanged ? periodChipValue(period.value) : null,
                onRemove: () => period.setValue({ preset: DEFAULT_PERIOD, from: null, to: null }),
              },
              {
                key: "tipo",
                label: "Tipo",
                value: filters.tipo ? MOVEMENT_KIND_LABELS[filters.tipo] : null,
                onRemove: () => setFilters({ tipo: null }),
              },
              { key: "produto", label: "Produto", value: productName, onRemove: () => setFilters({ produto: null }) },
            ]),
            ...stockChip("dono", "Dono", filters.dono && ownerName, setFilters, { dono: null }),
            ...(harvestId && harvestName
              ? [{ key: "safra", label: "Safra", value: harvestName, onRemove: () => setFilters({ safra: harvestFilter.clearedParam }) }]
              : []),
            ...stockChip("usada_na_safra", "Usado na safra", filters.usada_na_safra && usedHarvestName, setFilters, {
              usada_na_safra: null,
            }),
          ]}
          filterCount={6}
          activeCount={activeCount}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      <DataTable<Movement>
        caption="Movimentos de estoque"
        columns={columns}
        data={movements.data?.data}
        total={total}
        getRowId={(movement) => movement.id}
        isPending={movements.isPending}
        isFetching={movements.isFetching}
        error={movements.error}
        onRetry={() => void movements.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(movement) => {
          const hasHarvest = movementHarvestText(movement, companyId) !== null;
          return (
            <div className="flex flex-col gap-1">
              <div className="flex items-start justify-between gap-3">
                <span className="flex min-w-0 flex-wrap items-center gap-2">
                  <MovementLink movement={movement} companyId={companyId} />
                  <MovementBadges kind={movement.kind} reversed={movement.reversed_by_id !== null} />
                </span>
                <span className="text-sm">
                  <MovementQuantity movement={movement} companyId={companyId} />
                </span>
              </div>
              <span className="text-sm text-muted-foreground">
                {movementOwnerText(movement, companyId)}
                {hasHarvest ? <> · <MovementHarvest movement={movement} companyId={companyId} /></> : null}
              </span>
              <span className="text-sm text-muted-foreground">
                <DateTime value={movement.occurred_at} />
              </span>
              <span className="text-sm">
                <OriginText movement={movement} />
              </span>
              <MovementReason reason={movement.reason} />
            </div>
          );
        }}
      />
    </div>
  );
}

export function MovementsPage() {
  const canRead = useCan("movement:read");
  return canRead ? <MovementsList /> : <ForbiddenState />;
}
