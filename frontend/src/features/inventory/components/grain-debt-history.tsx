"use client";

import { History, Undo2 } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money, Quantity } from "@/components/shared/formatted-values";
import { FilteredEmpty } from "@/components/shared/list-parts";
import { PeriodFilter } from "@/components/shared/period-filter";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { phoneChips } from "@/lib/filter-chip-sources";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { usePartnerChipName, useProductChipName } from "@/lib/record-chip-names";

import {
  useGrainDebtHistory,
  type GrainDebtHistoryAction,
  type GrainDebtHistoryEntry,
  type GrainDebtHistoryParams,
  useReverseGrainDebtCharge,
  useReverseGrainDebtOffset,
  useReverseGrainDebtWaiver,
} from "../api/grain-debts";
import { GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE } from "../lib/grain-debt-charge-reversal";
import {
  CHARGE_UNDO_TEXTS,
  GRAIN_DEBT_TEXTS,
  HISTORY_ACTION_OPTIONS,
  harvestName,
  historyBadge,
  partnerName,
  pricePerSackText,
  debtUnit,
  productHarvestText,
  OFFSET_TEXTS,
  waiveTexts,
} from "../lib/grain-debts";
import { formatQuantity } from "@/lib/units";
import { isForbidden } from "../lib/page-errors";
import { OwnerName, PartnerFilter } from "./grain-debt-parts";
import { ProductFilter } from "./stock-filters";

const ACTIONS = HISTORY_ACTION_OPTIONS.map((option) => option.value);
const DEFAULT_PERIOD = "todos";

const historyFilters = {
  produto: parseAsString,
  dono: parseAsString,
  acao: parseAsStringLiteral(ACTIONS),
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  produto: string | null;
  dono: string | null;
  acao: GrainDebtHistoryAction | null;
};

function entryId(entry: GrainDebtHistoryEntry): string {
  return `${entry.action_id ?? entry.movement_id}:${entry.occurred_at}`;
}

function byLine(entry: GrainDebtHistoryEntry): string | null {
  if (entry.user_name) return `por ${entry.user_name}`;
  return entry.source === "delivery" ? null : `por ${GRAIN_DEBT_TEXTS.formerMember}`;
}

export function waivedSentence(entry: GrainDebtHistoryEntry): string {
  const parts = [`${historyBadge(entry).label}: ${formatQuantity(entry.quantity, debtUnit(entry) ?? "un")}`];
  if (entry.reason) parts.push(entry.reason);
  const who = entry.user_name ?? GRAIN_DEBT_TEXTS.formerMember;
  parts.push(`${who}, ${formatDate(entry.occurred_at)}`);
  return parts.join(" · ");
}

function ReasonText({ reason }: { reason: string }) {
  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <span tabIndex={0} className="line-clamp-2 max-w-72 whitespace-normal">
          {`“${reason}”`}
        </span>
      </TooltipTrigger>
      <TooltipContent className="max-w-xs whitespace-normal">{reason}</TooltipContent>
    </Tooltip>
  );
}

function ActionDetail({ entry }: { entry: GrainDebtHistoryEntry }) {
  const canSeeTitle = useCan("title:read");
  const canSeeTicket = useCan("ticket:read");
  if (entry.action === "charged") {
    if (entry.price_per_sack === null) return null;
    const receivable =
      entry.title_id && canSeeTitle ? (
        <TextLink href={`/financeiro/contas-a-receber/${entry.title_id}`}>{GRAIN_DEBT_TEXTS.receivable}</TextLink>
      ) : (
        GRAIN_DEBT_TEXTS.receivable
      );
    return (
      <span>
        {pricePerSackText(entry.price_per_sack)} · {receivable}
      </span>
    );
  }
  if (entry.action === "waived") {
    return (
      <span className="flex flex-col">
        {entry.reason ? <ReasonText reason={entry.reason} /> : null}
        {entry.reference_price_per_sack !== null ? (
          <span>{`lousa ${pricePerSackText(entry.reference_price_per_sack)}`}</span>
        ) : null}
      </span>
    );
  }
  if (entry.action === "paid_with_grain") {
    if (entry.source === "delivery") {
      const text = `entrega no ticket ${entry.ticket_code ?? ""}`.trim();
      return entry.ticket_id && canSeeTicket ? (
        <TextLink href={`/balanca/tickets/${entry.ticket_id}`}>{text}</TextLink>
      ) : (
        <span>{text}</span>
      );
    }
    return (
      <span>
        {`de ${harvestName({ harvest_id: entry.from_harvest_id, harvest_name: entry.from_harvest_name })} para ${harvestName(entry)}`}
      </span>
    );
  }
  return null;
}

function ReversedLine({ entry }: { entry: GrainDebtHistoryEntry }) {
  if (!entry.reversed) return null;
  const who = entry.reversed.by_name ?? GRAIN_DEBT_TEXTS.formerMember;
  const reason = entry.reversed.reason ? `: ${entry.reversed.reason}` : "";
  return <span>{`Estornado por ${who} em ${formatDate(entry.reversed.at)}${reason}`}</span>;
}

function UndoOffset({ entry }: { entry: GrainDebtHistoryEntry }) {
  const canUndo = useIsOwner();
  const reverse = useReverseGrainDebtOffset();
  const [open, setOpen] = useState(false);
  const movementId = entry.movement_id;
  if (!canUndo || entry.source !== "offset" || entry.reversed || !movementId) return null;
  const quantity = formatQuantity(entry.quantity, debtUnit(entry) ?? "un");
  return (
    <>
      <Button
        type="button"
        variant="outline"
        aria-label={`${OFFSET_TEXTS.undoTitle}: ${partnerName(entry.owner_name)}, ${productHarvestText(entry)}`}
        onClick={() => setOpen(true)}
      >
        {OFFSET_TEXTS.undo}
      </Button>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title={OFFSET_TEXTS.undoTitle}
        description={`${quantity} voltam ao saldo de ${harvestName({ harvest_id: entry.from_harvest_id, harvest_name: entry.from_harvest_name })} e saem do saldo de ${partnerName(entry.owner_name)} em ${harvestName(entry)}. Se faltar saldo, a dívida reabre.`}
        confirmLabel={OFFSET_TEXTS.undo}
        codes={["movement_not_reversible", "forbidden"]}
        onConfirm={async () => {
          await reverse.mutateAsync(movementId);
          notify.success(OFFSET_TEXTS.undoDone);
        }}
      />
    </>
  );
}

function UndoWaiver({ entry }: { entry: GrainDebtHistoryEntry }) {
  const canUndo = useIsOwner();
  const reverse = useReverseGrainDebtWaiver();
  const [open, setOpen] = useState(false);
  const actionId = entry.action_id;
  if (!canUndo || entry.action !== "waived" || entry.reversed || !actionId) return null;
  const texts = waiveTexts(entry);
  const quantity = formatQuantity(entry.quantity, debtUnit(entry) ?? "un");
  return (
    <>
      <Button
        type="button"
        variant="outline"
        aria-label={`${texts.undoTitle}: ${partnerName(entry.owner_name)}, ${productHarvestText(entry)}`}
        onClick={() => setOpen(true)}
      >
        {texts.undo}
      </Button>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title={texts.undoTitle}
        description={`${quantity} voltam ao estoque da companhia e saem do saldo de ${partnerName(entry.owner_name)} em ${harvestName(entry)}. Se faltar saldo, a dívida reabre.`}
        confirmLabel={texts.undo}
        reason={{ label: texts.reason, required: texts.undoReasonRequired }}
        codes={["movement_not_reversible", "conflict", "period_closed", "forbidden"]}
        onConfirm={async (reason) => {
          await reverse.mutateAsync({ actionId, reason });
          notify.success(texts.undoDone);
        }}
      />
    </>
  );
}

function UndoCharge({ entry }: { entry: GrainDebtHistoryEntry }) {
  const isOwner = useIsOwner();
  const reverse = useReverseGrainDebtCharge();
  const [open, setOpen] = useState(false);
  const movementId = entry.movement_id;
  const canUndo = GRAIN_DEBT_CHARGE_REVERSAL_ACTIVE && isOwner && entry.action === "charged" && !entry.reversed;
  if (!canUndo || !movementId) return null;
  const quantity = formatQuantity(entry.quantity, debtUnit(entry) ?? "un");
  return (
    <>
      <Button
        type="button"
        variant="outline"
        aria-label={`${CHARGE_UNDO_TEXTS.title}: ${partnerName(entry.owner_name)}, ${productHarvestText(entry)}`}
        onClick={() => setOpen(true)}
      >
        {CHARGE_UNDO_TEXTS.undo}
      </Button>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title={CHARGE_UNDO_TEXTS.title}
        description={`${quantity} voltam ao estoque da companhia e saem do saldo de ${partnerName(entry.owner_name)} em ${harvestName(entry)}. Se faltar saldo, a dívida reabre. A conta a receber fica como «Estornada» e nada é apagado.`}
        confirmLabel={CHARGE_UNDO_TEXTS.undo}
        reason={{ label: CHARGE_UNDO_TEXTS.reason, required: CHARGE_UNDO_TEXTS.reasonRequired }}
        codes={[
          "title_has_settlements",
          "grain_debt_charge_pending",
          "movement_not_reversible",
          "conflict",
          "period_closed",
          "forbidden",
        ]}
        codeHints={{ title_has_settlements: CHARGE_UNDO_TEXTS.settledHint }}
        onConfirm={async (reason) => {
          await reverse.mutateAsync({ movementId, reason });
          notify.success(entry.is_residue ? CHARGE_UNDO_TEXTS.residueDone : CHARGE_UNDO_TEXTS.done);
        }}
      />
    </>
  );
}

function ActionCell({ entry }: { entry: GrainDebtHistoryEntry }) {
  const badge = historyBadge(entry);
  return (
    <span className="flex flex-col items-start gap-1">
      <StatusBadge variant={badge.variant} icon={badge.icon} label={badge.label} />
      <span className="flex flex-col text-sm text-muted-foreground">
        <ActionDetail entry={entry} />
        <ReversedLine entry={entry} />
      </span>
      {entry.action === "waived" ? <span className="sr-only">{waivedSentence(entry)}</span> : null}
    </span>
  );
}

function ValueCell({ entry }: { entry: GrainDebtHistoryEntry }) {
  if (entry.action === "charged") return <Money value={entry.value} />;
  if (entry.action === "waived") {
    if (entry.reference_value === null) return <EmptyValue />;
    return (
      <span className="tabular-nums">
        <span aria-hidden="true">ref. </span>
        <span className="sr-only">{GRAIN_DEBT_TEXTS.referenceHidden}: </span>
        <Money value={entry.reference_value} />
      </span>
    );
  }
  return <EmptyValue />;
}

function EntryQuantity({
  entry,
  layout,
}: {
  entry: GrainDebtHistoryEntry;
  layout?: "stacked" | "inline";
}) {
  const unit = debtUnit(entry);
  if (!unit) return <span className="tabular-nums">{entry.quantity}</span>;
  return <Quantity value={entry.quantity} unit={unit} also={unit === "sc" ? "kg" : undefined} layout={layout} />;
}

function WhenCell({ entry }: { entry: GrainDebtHistoryEntry }) {
  const by = byLine(entry);
  return (
    <span className="flex flex-col">
      <DateTime value={entry.occurred_at} format="date" />
      {by ? <span className="text-sm text-muted-foreground">{by}</span> : null}
    </span>
  );
}

function ReversedBadge({ entry }: { entry: GrainDebtHistoryEntry }) {
  if (!entry.reversed) return null;
  return <StatusBadge variant="secondary" icon={Undo2} label={GRAIN_DEBT_TEXTS.reversedBadge} />;
}

export function GrainDebtHistory() {
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(historyFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const params: GrainDebtHistoryParams = {
    ...pagination.apiParams,
    ...period.apiParams(today),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(filters.dono ? { owner_id: filters.dono } : {}),
    ...(filters.acao ? { action: filters.acao } : {}),
  };
  const history = useGrainDebtHistory(params);
  const productName = useProductChipName(filters.produto);
  const ownerName = usePartnerChipName(filters.dono);

  if (isForbidden(history.error)) return <ForbiddenState />;

  const isFiltered = activeKeys.length > 0 || period.value.preset !== DEFAULT_PERIOD;
  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const helper = createDataTableColumnHelper<GrainDebtHistoryEntry>();
  const columns = helper.columns([
    helper.display({ id: "when", header: "Quando", cell: (info) => <WhenCell entry={info.row.original} /> }),
    helper.display({
      id: "owner",
      header: "Dono",
      meta: { className: "whitespace-normal" },
      cell: (info) => <OwnerName ownerId={info.row.original.owner_id} name={info.row.original.owner_name} />,
    }),
    helper.display({
      id: "product",
      header: "Produto · Safra",
      meta: { className: "whitespace-normal" },
      cell: (info) => productHarvestText(info.row.original),
    }),
    helper.display({
      id: "action",
      header: "Ação",
      meta: { className: "whitespace-normal" },
      cell: (info) => <ActionCell entry={info.row.original} />,
    }),
    helper.display({
      id: "quantity",
      header: "Quantidade",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <EntryQuantity entry={info.row.original} />,
    }),
    helper.display({
      id: "value",
      header: "Valor",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <ValueCell entry={info.row.original} />,
    }),
    helper.display({
      id: "quantity-and-value",
      header: "Quantidade e valor",
      meta: { align: "right", className: "lg:hidden" },
      cell: (info) => (
        <span className="flex flex-col items-end">
          <EntryQuantity entry={info.row.original} />
          <ValueCell entry={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <span className="flex justify-end">
          <ReversedBadge entry={info.row.original} />
          <UndoOffset entry={info.row.original} />
          <UndoWaiver entry={info.row.original} />
          <UndoCharge entry={info.row.original} />
        </span>
      ),
    }),
  ]);

  const empty = isFiltered ? (
    <FilteredEmpty description={GRAIN_DEBT_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={History}
      title={GRAIN_DEBT_TEXTS.emptyHistoryTitle}
      description={GRAIN_DEBT_TEXTS.emptyHistoryText}
      headingLevel={2}
    />
  );

  return (
    <div className="flex flex-col gap-4">
      <FilterBar<FilterValues>
        values={filters}
        onChange={(next) => setFilters(next)}
        renderFilters={(draft, change) => (
          <>
            <FilterField kind="period" phone="inline">
              <PeriodFilter value={period.value} allowAll onChange={(next: PeriodValue) => period.setValue(next)} />
            </FilterField>
            <FilterField kind="combobox">
              <ProductFilter value={draft.produto} onChange={(produto) => change({ produto })} />
            </FilterField>
            <FilterField kind="combobox">
              <PartnerFilter value={draft.dono} onChange={(dono) => change({ dono })} />
            </FilterField>
            <FilterField kind="select">
              <FilterSelect
                label={GRAIN_DEBT_TEXTS.actionFilter}
                allLabel={GRAIN_DEBT_TEXTS.actionAll}
                allOptionLabel={GRAIN_DEBT_TEXTS.actionAllOption}
                options={HISTORY_ACTION_OPTIONS}
                value={draft.acao}
                onChange={(next) => change({ acao: ACTIONS.find((value) => value === next) ?? null })}
              />
            </FilterField>
          </>
        )}
        chips={phoneChips([
          { key: "produto", label: "Produto", value: productName, onRemove: () => setFilters({ produto: null }) },
          { key: "dono", label: "Dono", value: ownerName, onRemove: () => setFilters({ dono: null }) },
          {
            key: "acao",
            label: GRAIN_DEBT_TEXTS.actionFilter,
            value: HISTORY_ACTION_OPTIONS.find((option) => option.value === filters.acao)?.label ?? null,
            onRemove: () => setFilters({ acao: null }),
          },
        ])}
        filterCount={4}
        activeCount={activeKeys.length}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
      <DataTable<GrainDebtHistoryEntry>
        caption={GRAIN_DEBT_TEXTS.historyCaption}
        columns={columns}
        data={history.data?.data}
        total={history.data?.meta.total}
        getRowId={entryId}
        isPending={history.isPending}
        isFetching={history.isFetching}
        error={history.error}
        onRetry={() => void history.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(entry) => (
          <div className="flex flex-col gap-1">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <DateTime value={entry.occurred_at} format="date" />
              <ActionCell entry={entry} />
            </div>
            <span className="font-medium">{partnerName(entry.owner_name)}</span>
            <span className="text-sm text-muted-foreground">{productHarvestText(entry)}</span>
            <span className="flex flex-wrap items-baseline gap-x-3">
              <EntryQuantity entry={entry} layout="inline" />
              <ValueCell entry={entry} />
            </span>
            {byLine(entry) ? <span className="text-sm text-muted-foreground">{byLine(entry)}</span> : null}
            <ReversedBadge entry={entry} />
            <UndoWaiver entry={entry} />
            <UndoCharge entry={entry} />
          </div>
        )}
      />
      <p className="max-w-prose text-sm text-muted-foreground">{GRAIN_DEBT_TEXTS.historyNote}</p>
    </div>
  );
}
