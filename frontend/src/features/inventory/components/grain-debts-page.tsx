"use client";

import { useQueryClient } from "@tanstack/react-query";
import { CircleCheck, TriangleAlert } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useId, useRef, useState, type RefObject } from "react";

import { type MenuEntry, ActionsMenu } from "@/components/shared/actions-menu";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Quantity } from "@/components/shared/formatted-values";
import { FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { phoneChips } from "@/lib/filter-chip-sources";
import { paginationParsers, useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";
import { useHarvestChipName, usePartnerChipName } from "@/lib/record-chip-names";

import {
  grainDebtKeys,
  useGrainDebts,
  type GrainDebt,
  type GrainDebtPage,
  type GrainDebtListParams,
} from "../api/grain-debts";
import {
  GRAIN_DEBTS_TITLE,
  GRAIN_DEBT_TEXTS,
  OFFSET_TEXTS,
  chargedStatusText,
  debtKey,
  debtName,
  debtUnit,
  openCountText,
  openTabLabel,
  openTabName,
  partnerName,
  productHarvestText,
  type PartialCharge,
} from "../lib/grain-debts";
import { isForbidden } from "../lib/page-errors";
import { balanceQuery } from "../lib/stock-params";
import { GrainDebtChargeDialog } from "./grain-debt-charge-dialog";
import { GrainDebtHistory } from "./grain-debt-history";
import { GrainDebtOffsetDialog } from "./grain-debt-offset-dialog";
import { OwnerName, PartnerFilter } from "./grain-debt-parts";
import { GrainDebtSummary } from "./grain-debt-summary";
import { HarvestFilter, ProductFilter } from "./stock-filters";

const TABS = ["abertas", "historico"] as const;
type Tab = (typeof TABS)[number];

const tabParams = {
  aba: parseAsStringLiteral(TABS).withDefault("abertas"),
  pagina: paginationParsers.pagina,
};

const openFilters = {
  produto: parseAsString,
  dono: parseAsString,
  safra: parseAsString,
};

type OpenFilterValues = { produto: string | null; dono: string | null; safra: string | null };

const COUNT_PARAMS: GrainDebtListParams = { page: 1, per_page: 1 };

function useOpenCount() {
  const count = useGrainDebts(COUNT_PARAMS);
  return count.data?.meta.total;
}

function OwesQuantity({ debt, layout }: { debt: GrainDebt; layout?: "stacked" | "inline" }) {
  const unit = debtUnit(debt);
  return (
    <span>
      <span className="sr-only">{GRAIN_DEBT_TEXTS.owesHidden}</span>
      {unit ? (
        <Quantity
          value={debt.open_quantity}
          unit={unit}
          also={unit === "sc" ? "kg" : undefined}
          layout={layout}
          className="items-end"
        />
      ) : (
        <span className="tabular-nums">{debt.open_quantity}</span>
      )}
    </span>
  );
}

function OpenBadge() {
  return <StatusBadge variant="warning" icon={TriangleAlert} label={GRAIN_DEBT_TEXTS.openBadge} />;
}

function ResidueNote() {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span tabIndex={0} className="text-sm text-muted-foreground">
          {GRAIN_DEBT_TEXTS.chargedInGrain}
          <span className="sr-only"> {GRAIN_DEBT_TEXTS.residueNote}</span>
        </span>
      </TooltipTrigger>
      <TooltipContent className="max-w-xs">{GRAIN_DEBT_TEXTS.residueNote}</TooltipContent>
    </Tooltip>
  );
}

function ShareholderAction({ full }: { full: boolean }) {
  const id = useId();
  return (
    <span className="flex flex-col items-end gap-1">
      <Button
        type="button"
        variant="outline"
        disabled
        aria-describedby={id}
        className={full ? "w-full" : undefined}
      >
        {GRAIN_DEBT_TEXTS.shareholderAccount}
      </Button>
      <span id={id} className="text-xs text-muted-foreground">
        {GRAIN_DEBT_TEXTS.shareholderUnavailable}
      </span>
    </span>
  );
}

function InlineAction({
  debt,
  canCharge,
  full,
  onCharge,
}: {
  debt: GrainDebt;
  canCharge: boolean;
  full: boolean;
  onCharge: (debt: GrainDebt) => void;
}) {
  if (debt.owner_is_shareholder) return <ShareholderAction full={full} />;
  if (debt.is_residue) return <ResidueNote />;
  if (!canCharge || !debt.actions.charge) return null;
  return (
    <Button
      type="button"
      variant="outline"
      aria-label={`${GRAIN_DEBT_TEXTS.charge}: ${debtName(debt)}`}
      className={full ? "flex-1" : undefined}
      onClick={() => onCharge(debt)}
    >
      {GRAIN_DEBT_TEXTS.charge}
    </Button>
  );
}

function OffsetAction({
  debt,
  full,
  onOffset,
}: {
  debt: GrainDebt;
  full: boolean;
  onOffset: (debt: GrainDebt) => void;
}) {
  if (!debt.actions.offset || debt.offset_sources.length === 0) return null;
  return (
    <Button
      type="button"
      variant="outline"
      aria-label={`${OFFSET_TEXTS.action}: ${debtName(debt)}`}
      className={full ? "flex-1" : undefined}
      onClick={() => onOffset(debt)}
    >
      {OFFSET_TEXTS.action}
    </Button>
  );
}

function OtherBalance({ debt }: { debt: GrainDebt }) {
  if (debt.offset_sources.length === 0) return null;
  return (
    <span className="text-sm text-muted-foreground">
      {debt.actions.offset ? OFFSET_TEXTS.hasBalance : OFFSET_TEXTS.ownerDecides}
    </span>
  );
}

function useMenuEntries() {
  const canSeeBalances = useCan("stock_balance:read");
  const canSeeMovements = useCan("movement:read");
  return (debt: GrainDebt): MenuEntry[] => {
    const query = balanceQuery(debt);
    return [
      ...(canSeeBalances
        ? [{ kind: "link" as const, label: GRAIN_DEBT_TEXTS.seeBalance, href: `/estoque/saldos?${query}` }]
        : []),
      ...(canSeeMovements
        ? [{ kind: "link" as const, label: GRAIN_DEBT_TEXTS.seeMovements, href: `/estoque/movimentos?${query}` }]
        : []),
    ];
  };
}

function menuLabel(debt: GrainDebt): string {
  return `Ações da dívida de ${debtName(debt)}`;
}

function OpenDebts({
  onShowHistory,
  onCharged,
  tabsRef,
}: {
  onShowHistory: () => void;
  onCharged: (debt: GrainDebt, partial: PartialCharge | null) => void;
  tabsRef: RefObject<HTMLDivElement | null>;
}) {
  const isOwner = useIsOwner();
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(openFilters);
  const params: GrainDebtListParams = {
    page: pagination.page,
    per_page: pagination.perPage,
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(filters.dono ? { owner_id: filters.dono } : {}),
    ...(filters.safra ? { harvest_id: filters.safra } : {}),
  };
  const debts = useGrainDebts(params);
  const debtsError = usePageError(debts);
  const ownerName = usePartnerChipName(filters.dono);
  const harvestName = useHarvestChipName(filters.safra);
  const menuFor = useMenuEntries();
  const list = useRef<HTMLDivElement>(null);
  const queryClient = useQueryClient();
  const [charging, setCharging] = useState<{ debt: GrainDebt; index: number } | null>(null);
  const [open, setOpen] = useState(false);
  const [charged, setCharged] = useState(false);
  const [offsetting, setOffsetting] = useState<GrainDebt | null>(null);

  if (isForbidden(debtsError)) return <ForbiddenState />;

  const rows = debts.data?.data;
  const currentRows = () => queryClient.getQueryData<GrainDebtPage>(grainDebtKeys.list(params))?.data ?? [];
  const isFiltered = activeKeys.length > 0;

  const startCharge = (debt: GrainDebt) => {
    setCharged(false);
    setCharging({ debt, index: currentRows().findIndex((row) => debtKey(row) === debtKey(debt)) });
    setOpen(true);
  };

  const focusAfterCharge = (event: Event) => {
    if (!charged || !charging) return;
    const stillThere = currentRows().some((row) => debtKey(row) === debtKey(charging.debt));
    if (stillThere) return;
    event.preventDefault();
    const cells = list.current?.querySelectorAll<HTMLElement>("[data-debt-actions]") ?? [];
    const next = cells[Math.max(0, charging.index)] ?? cells[cells.length - 1];
    const target = next?.querySelector<HTMLElement>("button:not([disabled]), a[href], [tabindex='0']");
    if (target) {
      target.focus();
      return;
    }
    tabsRef.current?.querySelector<HTMLElement>('[role="tab"][data-state="active"]')?.focus();
  };

  const actionsCell = (debt: GrainDebt, full: boolean) => (
    <div data-debt-actions="" className={full ? "flex items-center gap-2" : "flex items-center justify-end gap-2"}>
      <InlineAction debt={debt} canCharge={isOwner} full={full} onCharge={startCharge} />
      <OffsetAction debt={debt} full={full} onOffset={setOffsetting} />
      <ActionsMenu label={menuLabel(debt)} entries={menuFor(debt)} className={full ? "size-11" : undefined} />
    </div>
  );

  const helper = createDataTableColumnHelper<GrainDebt>();
  const columns = helper.columns([
    helper.display({
      id: "owner",
      header: "Dono",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col gap-1">
          <OwnerName
            ownerId={info.row.original.owner_id}
            name={info.row.original.owner_name}
            shareholder={info.row.original.owner_is_shareholder}
          />
          <span className="text-sm text-muted-foreground lg:hidden">{productHarvestText(info.row.original)}</span>
        </span>
      ),
    }),
    helper.display({
      id: "product",
      header: "Produto · Safra",
      meta: { className: "whitespace-normal max-lg:hidden" },
      cell: (info) => (
        <span className="flex flex-col gap-1">
          <span>{productHarvestText(info.row.original)}</span>
          <OtherBalance debt={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "owes",
      header: "Deve",
      meta: { align: "right" },
      cell: (info) => <OwesQuantity debt={info.row.original} />,
    }),
    helper.display({ id: "status", header: "Situação", cell: () => <OpenBadge /> }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => actionsCell(info.row.original, false),
    }),
  ]);

  const empty = isFiltered ? (
    <FilteredEmpty description={GRAIN_DEBT_TEXTS.filteredText} onClear={clearFilters} />
  ) : (
    <EmptyState
      icon={CircleCheck}
      title={GRAIN_DEBT_TEXTS.emptyOpenTitle}
      description={GRAIN_DEBT_TEXTS.emptyOpenText}
      headingLevel={2}
      action={
        <Button type="button" variant="outline" onClick={onShowHistory}>
          {GRAIN_DEBT_TEXTS.seeHistory}
        </Button>
      }
    />
  );

  return (
    <div ref={list} className="flex flex-col gap-4">
      <FilterBar<OpenFilterValues>
        values={filters}
        onChange={(next) => setFilters(next)}
        renderFilters={(draft, change) => (
          <>
            <FilterField kind="combobox" phone="inline">
              <ProductFilter value={draft.produto} onChange={(produto) => change({ produto })} />
            </FilterField>
            <FilterField kind="combobox">
              <PartnerFilter value={draft.dono} onChange={(dono) => change({ dono })} />
            </FilterField>
            <FilterField kind="select">
              <HarvestFilter
                value={draft.safra}
                withoutHarvest={false}
                onChange={(safra) => change({ safra })}
              />
            </FilterField>
          </>
        )}
        chips={phoneChips([
          { key: "dono", label: "Dono", value: ownerName, onRemove: () => setFilters({ dono: null }) },
          { key: "safra", label: "Safra", value: harvestName, onRemove: () => setFilters({ safra: null }) },
        ])}
        filterCount={3}
        activeCount={activeKeys.length}
        isFiltered={isFiltered}
        onClear={clearFilters}
      />
      <DataTable<GrainDebt>
        caption={GRAIN_DEBT_TEXTS.openCaption}
        columns={columns}
        data={rows}
        total={debts.data?.meta.total}
        getRowId={debtKey}
        isPending={debts.isPending}
        isFetching={debts.isFetching}
        error={debts.error}
        onRetry={() => void debts.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(debt) => (
          <div className="flex flex-col gap-2">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <OwnerName ownerId={debt.owner_id} name={debt.owner_name} shareholder={debt.owner_is_shareholder} />
              <OpenBadge />
            </div>
            <span className="text-sm text-muted-foreground">{productHarvestText(debt)}</span>
            <OtherBalance debt={debt} />
            <span className="flex items-baseline gap-1">
              <span aria-hidden="true">Deve</span>
              <OwesQuantity debt={debt} layout="inline" />
            </span>
            {actionsCell(debt, true)}
          </div>
        )}
      />
      {offsetting ? <GrainDebtOffsetDialog debt={offsetting} onClose={() => setOffsetting(null)} /> : null}
      <GrainDebtChargeDialog
        open={open}
        onOpenChange={setOpen}
        debt={charging?.debt ?? null}
        onCharged={(action, debt) => {
          setCharged(true);
          const left = debt.open_quantity - action.quantity;
          onCharged(debt, left > 0 ? { left, unit: debtUnit(debt) ?? "un" } : null);
        }}
        onCloseAutoFocus={focusAfterCharge}
      />
    </div>
  );
}

function GrainDebtsView() {
  const [{ aba }, setTab] = useQueryStates(tabParams);
  const total = useOpenCount();
  const tabsRef = useRef<HTMLDivElement>(null);
  const [charged, setCharged] = useState<{ owner: string; partial: PartialCharge | null } | null>(null);

  const changeTab = (next: Tab) => {
    setCharged(null);
    void setTab({ aba: next === "abertas" ? null : next, pagina: null });
  };

  return (
    <div className="flex flex-col gap-4">
      <PageHeader
        title={GRAIN_DEBTS_TITLE}
        className="pb-0"
        count={<ListCount text={total === undefined ? null : openCountText(total)} />}
        description={GRAIN_DEBT_TEXTS.description}
      />
      <p role="status" className="sr-only">
        {charged ? chargedStatusText(charged.owner, total, charged.partial) : ""}
      </p>
      <GrainDebtSummary />
      <Tabs value={aba} onValueChange={(next) => changeTab(next === "historico" ? "historico" : "abertas")}>
        <TabsList ref={tabsRef} className="max-md:grid max-md:h-auto max-md:w-full max-md:grid-cols-2">
          <TabsTrigger value="abertas" className="max-md:h-11" aria-label={openTabName(total)}>
            {openTabLabel(total)}
          </TabsTrigger>
          <TabsTrigger value="historico" className="max-md:h-11">
            {GRAIN_DEBT_TEXTS.historyTab}
          </TabsTrigger>
        </TabsList>
        <TabsContent value={aba} className="flex flex-col gap-4">
          {aba === "historico" ? (
            <GrainDebtHistory />
          ) : (
            <OpenDebts
              tabsRef={tabsRef}
              onShowHistory={() => changeTab("historico")}
              onCharged={(debt, partial) => setCharged({ owner: partnerName(debt.owner_name), partial })}
            />
          )}
        </TabsContent>
      </Tabs>
    </div>
  );
}

export function GrainDebtsPage() {
  const canRead = useCan("stock_balance:read");
  return canRead ? <GrainDebtsView /> : <ForbiddenState />;
}
