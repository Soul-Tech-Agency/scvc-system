"use client";

import { ClipboardList, Info, Plus } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { MemberCombobox } from "@/components/shared/member-combobox";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { EMPTY_VALUE, formatCalendarDate, formatCount } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { addDays, periodDateParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { useNow } from "@/lib/use-now";

import { useDryers } from "../api/dryers";
import { SHIFTS_PAGE_SIZE, useShifts, type ShiftPeriod, type ShiftSummary } from "../api/shifts";
import {
  PERIOD_LABELS,
  REMOVED_DRYER,
  REMOVED_PERSON,
  formatMoisture,
  formatPoints,
  isInProgress,
  readingCountText,
  shiftTitle,
  shiftWindowText,
} from "../lib/labels";
import { NEW_SHIFT_PATH, auditHref, newReadingHref, shiftHref } from "../lib/paths";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { FilteredEmpty } from "@/components/shared/list-parts";
import { Missing, Muted } from "./muted-text";
import { RemoveShiftDialog } from "./remove-shift-dialog";
import { InProgressBadge, PeriodBadge } from "./shift-badges";
import { TextLink } from "@/components/shared/text-link";

export const SHIFTS_TEXTS = {
  title: "Turnos de secagem",
  description:
    "A ficha de cada turno de secagem: as leituras de meia em meia hora, quem operou e quanto de umidade saiu do grão.",
  caption: "Lista de turnos de secagem",
  open: "Abrir turno",
  addReading: "Adicionar leitura",
  stripTitle: "Turno em andamento",
  emptyTitle: "Nenhum turno aberto ainda",
  emptyText:
    "Abra um turno no começo de cada turno de secagem e registre as leituras de meia em meia hora. A ficha fica aqui, para todos verem.",
  filteredText: "Nenhum turno corresponde aos filtros escolhidos. Confira o período e o secador, ou limpe os filtros.",
};

const DEFAULT_PERIOD = "7d";
const PERIODS = ["day", "night"] as const;
const SHEET_KEYS = ["secador", "turno", "operador", "grao"] as const;
const STRIP_PAGE_SIZE = 20;

const shiftFilters = {
  secador: parseAsString,
  turno: parseAsStringLiteral(PERIODS),
  operador: parseAsString,
  grao: parseAsString,
};
const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

const PERIOD_OPTIONS = PERIODS.map((value) => ({ value, label: PERIOD_LABELS[value] }));

type FilterValues = {
  secador: string | null;
  turno: ShiftPeriod | null;
  operador: string | null;
  grao: string | null;
};

export function shiftCountText(count: number): string {
  return count === 1 ? "1 turno" : `${formatCount(count)} turnos`;
}

function shiftMenuLabel(shift: ShiftSummary): string {
  return `Ações do turno ${shiftTitle(shift)}, ${shift.dryer_name ?? REMOVED_DRYER}`;
}

function MoistureText({ shift }: { shift: ShiftSummary }) {
  if (shift.avg_moisture_in === null && shift.avg_moisture_out === null) return <Missing hidden="sem leituras" />;
  return <>{`${formatMoisture(shift.avg_moisture_in)} → ${formatMoisture(shift.avg_moisture_out)}`}</>;
}

function PointsText({ shift }: { shift: ShiftSummary }) {
  return shift.points_removed === null ? <Missing hidden="sem leituras" /> : <>{formatPoints(shift.points_removed)}</>;
}

function OperatorText({ shift }: { shift: ShiftSummary }) {
  return (
    <span className="flex flex-col">
      {shift.operator_name ? <span>{shift.operator_name}</span> : <Muted>{REMOVED_PERSON}</Muted>}
      {shift.helper_name ? <span className="text-sm text-muted-foreground">{`Ajudante: ${shift.helper_name}`}</span> : null}
    </span>
  );
}

function DryerText({ shift }: { shift: ShiftSummary }) {
  return shift.dryer_name ? <>{shift.dryer_name}</> : <Muted>{REMOVED_DRYER}</Muted>;
}

function useShiftEntries() {
  const canCreate = useCan("drying_shift:create");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("drying_shift:delete");
  return (shift: ShiftSummary, onRemove: () => void): MenuEntry[] => [
    { kind: "link", label: "Abrir a ficha", href: shiftHref(shift.id) },
    ...(canCreate ? [{ kind: "link" as const, label: SHIFTS_TEXTS.addReading, href: newReadingHref(shift.id) }] : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("shift", shift.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover turno", onSelect: onRemove }] : []),
  ];
}

function InProgressStrip({ shifts }: { shifts: readonly ShiftSummary[] }) {
  const canCreate = useCan("drying_shift:create");
  return (
    <Alert variant="info" role="status" className="mb-4">
      <Info aria-hidden="true" />
      <AlertTitle>{SHIFTS_TEXTS.stripTitle}</AlertTitle>
      <AlertDescription className="flex flex-col gap-3">
        {shifts.map((shift) => {
          const dryer = shift.dryer_name ?? REMOVED_DRYER;
          return (
            <div key={shift.id} className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between">
              <p className="flex flex-col text-foreground md:flex-row md:gap-1">
                <span>{`${dryer} · ${PERIOD_LABELS[shift.period]}`}</span>
                <span>{`${formatCalendarDate(shift.date)}, ${shiftWindowText(shift)}`}</span>
                <span>{readingCountText(shift.reading_count)}</span>
              </p>
              {canCreate ? (
                <Button asChild className="max-md:h-11 max-md:w-full">
                  <Link href={newReadingHref(shift.id)} aria-label={`Adicionar leitura ao turno do ${dryer}`}>
                    {SHIFTS_TEXTS.addReading}
                  </Link>
                </Button>
              ) : null}
            </div>
          );
        })}
      </AlertDescription>
    </Alert>
  );
}

function useInProgressShifts() {
  const now = useNow();
  const [today] = useState(() => todayInBrasilia());
  const strip = useShifts({ from: addDays(today, -1), to: today, per_page: STRIP_PAGE_SIZE });
  const running = now === 0 ? [] : (strip.data?.data ?? []).filter((shift) => isInProgress(shift, now));
  return { now, running, settled: !strip.isPending };
}

function ShiftsList() {
  const canCreate = useCan("drying_shift:create");
  const canReadDryers = useCan("dryer:read");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(shiftFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const dryers = useDryers({}, { enabled: canReadDryers });
  const strip = useInProgressShifts();
  const entriesFor = useShiftEntries();
  const [target, setTarget] = useState<ShiftSummary | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  const shifts = useShifts({
    page: pagination.page,
    per_page: SHIFTS_PAGE_SIZE,
    ...periodDateParams(period.value, today),
    ...(filters.secador ? { dryer_id: filters.secador } : {}),
    ...(filters.turno ? { period: filters.turno } : {}),
    ...(filters.operador ? { operator_user_id: filters.operador } : {}),
    ...(filters.grao ? { product_id: filters.grao } : {}),
  });

  if (isApiError(shifts.error) && shifts.error.status === 403) return <ForbiddenState />;

  const now = strip.now;
  const dryerOptions = (dryers.data?.data ?? []).map((dryer) => ({ value: dryer.id, label: dryer.name }));
  const showDryer = dryerOptions.length >= 2;
  const isFiltered = activeKeys.length > 0 || period.value.preset !== DEFAULT_PERIOD;
  const sheetActive = activeKeys.filter((key) => (SHEET_KEYS as readonly string[]).includes(String(key))).length;
  const total = shifts.data?.meta.total;
  const hasStrip = strip.running.length > 0;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const askRemove = (shift: ShiftSummary) => {
    setRemoved(false);
    setTarget(shift);
    setConfirming(true);
  };

  const helper = createDataTableColumnHelper<ShiftSummary>();
  const columns = helper.columns([
    helper.display({
      id: "shift",
      header: "Turno",
      meta: { className: "tabular-nums" },
      cell: (info) => {
        const shift = info.row.original;
        return (
          <span className="flex flex-col items-start gap-1">
            <TextLink href={shiftHref(shift.id)}>{formatCalendarDate(shift.date)}</TextLink>
            <span className="flex flex-wrap gap-1">
              <PeriodBadge period={shift.period} />
              {isInProgress(shift, now) ? <InProgressBadge /> : null}
            </span>
          </span>
        );
      },
    }),
    helper.display({ id: "dryer", header: "Secador", cell: (info) => <DryerText shift={info.row.original} /> }),
    helper.display({
      id: "operator",
      header: "Operador",
      meta: { className: "whitespace-normal" },
      cell: (info) => <OperatorText shift={info.row.original} />,
    }),
    helper.display({ id: "product", header: "Grão", cell: (info) => info.row.original.product_name ?? EMPTY_VALUE }),
    helper.display({
      id: "readings",
      header: "Leituras",
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => formatCount(info.row.original.reading_count),
    }),
    helper.display({
      id: "moisture",
      header: "Umidade média",
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => <MoistureText shift={info.row.original} />,
    }),
    helper.display({
      id: "points",
      header: () => <span title="pontos de umidade retirados">Pontos retirados</span>,
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => <PointsText shift={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <ActionsMenu
          label={shiftMenuLabel(info.row.original)}
          entries={entriesFor(info.row.original, () => askRemove(info.row.original))}
        />
      ),
    }),
  ]);

  const openButton = (variant: "default" | "outline") => (
    <Button asChild variant={variant} className="max-sm:h-11 max-sm:w-full">
      <Link href={NEW_SHIFT_PATH}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {SHIFTS_TEXTS.open}
      </Link>
    </Button>
  );

  const empty = isFiltered ? (
    <FilteredEmpty description={SHIFTS_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={ClipboardList}
      title={SHIFTS_TEXTS.emptyTitle}
      description={SHIFTS_TEXTS.emptyText}
      action={canCreate ? openButton("default") : null}
    />
  );

  const values: FilterValues = {
    secador: filters.secador,
    turno: filters.turno,
    operador: filters.operador,
    grao: filters.grao,
  };

  return (
    <div className="flex flex-col">
      <PageHeader
        title={SHIFTS_TEXTS.title}
        count={total === undefined ? undefined : <span aria-live="polite">{shiftCountText(total)}</span>}
        description={SHIFTS_TEXTS.description}
        primaryAction={canCreate ? openButton(hasStrip ? "outline" : "default") : null}
      />
      {hasStrip ? <InProgressStrip shifts={strip.running} /> : null}
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={values}
          onChange={(next) => setFilters(next)}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="period" phone="inline">
                <PeriodFilter value={period.value} active={period.value.preset !== DEFAULT_PERIOD} allowAll onChange={(next: PeriodValue) => period.setValue(next)} />
              </FilterField>
              {showDryer ? (
                <FilterSelect
                  label="Secador"
                  allOptionLabel="Todos os secadores"
                  options={dryerOptions}
                  value={draft.secador}
                  onChange={(secador) => change({ secador })}
                />
              ) : null}
              <FilterSelect
                label="Turno"
                options={PERIOD_OPTIONS}
                value={draft.turno}
                onChange={(next) => change({ turno: PERIODS.find((value) => value === next) ?? null })}
              />
              <MemberCombobox
                variant="filter"
                label="Operador"
                allLabel="Todos"
                value={draft.operador}
                onChange={(operador) => change({ operador })}
                className="md:w-56"
              />
              <ProductCombobox
                variant="filter"
                category="grain"
                label="Grão"
                allLabel="Todos"
                allOptionLabel="Todos os grãos"
                value={draft.grao}
                onChange={(grao) => change({ grao })}
                className="md:w-56"
              />
            </>
          )}
          filterCount={showDryer ? 5 : 4}
          activeCount={sheetActive}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      {!strip.settled || (shifts.isPending && !shifts.data) ? (
        <LoadingState rows={8} mobileRows={5} />
      ) : (
        <DataTable<ShiftSummary>
          caption={SHIFTS_TEXTS.caption}
          columns={columns}
          data={shifts.data?.data}
          total={total}
          getRowId={(shift) => shift.id}
          isPending={shifts.isPending}
          isFetching={shifts.isFetching}
          error={shifts.error}
          onRetry={() => void shifts.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: SHIFTS_PAGE_SIZE,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: [SHIFTS_PAGE_SIZE],
          }}
          mobileRow={(shift) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <TextLink href={shiftHref(shift.id)} className="inline-flex min-h-11 items-center self-start tabular-nums">
                  {`${formatCalendarDate(shift.date)} · ${PERIOD_LABELS[shift.period]}`}
                </TextLink>
                <span className="text-sm">
                  <DryerText shift={shift} />
                  {" · "}
                  {shift.operator_name ?? REMOVED_PERSON}
                </span>
                <span className="text-sm text-muted-foreground">
                  {[shift.product_name, readingCountText(shift.reading_count)].filter(Boolean).join(" · ")}
                </span>
                {shift.avg_moisture_in !== null || shift.avg_moisture_out !== null ? (
                  <span className="text-sm tabular-nums">
                    {`Entrada ${formatMoisture(shift.avg_moisture_in)} → saída ${formatMoisture(shift.avg_moisture_out)}`}
                  </span>
                ) : null}
                {shift.points_removed !== null ? (
                  <span className="text-sm tabular-nums">{`${formatPoints(shift.points_removed)} pontos retirados`}</span>
                ) : null}
                {isInProgress(shift, now) ? (
                  <span>
                    <InProgressBadge />
                  </span>
                ) : null}
              </div>
              <ActionsMenu label={shiftMenuLabel(shift)} entries={entriesFor(shift, () => askRemove(shift))} />
            </div>
          )}
        />
      )}
      <RemoveShiftDialog
        shift={target}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function ShiftsPage() {
  const canRead = useCan("drying_shift:read");
  return canRead ? <ShiftsList /> : <ForbiddenState />;
}
