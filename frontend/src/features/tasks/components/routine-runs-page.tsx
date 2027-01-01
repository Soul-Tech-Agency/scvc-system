"use client";

import { Repeat } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { SectionNav } from "@/components/shared/section-nav";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { CHIP_NAME_LOADING, CHIP_NAME_UNKNOWN } from "@/lib/chip-name";
import { periodChipValue, phoneChips } from "@/lib/filter-chip-sources";
import { EMPTY_VALUE, formatCalendarDate, formatCount } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";
import { periodDateParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";

import { useRoutineRuns, type RoutineRun } from "../api/routine-runs";
import { useRoutines } from "../api/routines";
import {
  ROUTINES_PATH,
  ROUTINE_PAGES,
  ROUTINE_PAGES_LABEL,
  personName,
  routineRunHref,
  runCountText,
} from "../lib/labels";
import { REMOVED_SUFFIX, RecordSelect } from "./area-select";
import { ResponsibleFilter, currentResponsibleParamsOf, useResponsibleFilterName } from "./responsible-filter";
import { FirstResponsibles } from "./responsible-names";
import { RunStatusBadge } from "./task-badges";

export const ROUTINE_RUNS_TEXTS = {
  emptyTitle: "Nenhuma execução neste período",
  empty: "As execuções aparecem a partir do dia em que uma rotina deve ser feita. Para ver as antigas, troque o período.",
  filteredEmpty:
    "Nenhuma execução corresponde aos filtros. Só aparecem os dias escolhidos em Dia. Confira o que você escolheu ou limpe os filtros.",
  inDefaultPeriod: "nos últimos 7 dias",
  noneUnmarked: "Nenhum",
};

const DAY_LABEL = "Dia";
const DEFAULT_PERIOD: PeriodValue = { preset: "7d", from: null, to: null };
const EVERY_ROUTINE = { per_page: 100, include_removed: true };
const SITUATIONS = ["pending", "not_done", "done"] as const;

type SituationFilter = (typeof SITUATIONS)[number];

const SITUATION_OPTIONS: { value: SituationFilter; label: string }[] = [
  { value: "pending", label: "Pendente" },
  { value: "not_done", label: "Não feita" },
  { value: "done", label: "Feita" },
];

const runFilters = {
  rotina: parseAsString,
  situacao: parseAsStringLiteral(SITUATIONS),
  responsavel: parseAsString,
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  rotina: string | null;
  situacao: SituationFilter | null;
  responsavel: string | null;
};

function unmarkedText({ status, items }: RoutineRun): string | null {
  if (status !== "done") return null;
  const unmarked = items.filter((item) => !item.checked);
  return unmarked.length === 0
    ? ROUTINE_RUNS_TEXTS.noneUnmarked
    : `${formatCount(unmarked.length)} (${unmarked.map((item) => item.text).join(", ")})`;
}

function OrDash({ text }: { text: string | null }) {
  return text ?? <span className="text-muted-foreground">{EMPTY_VALUE}</span>;
}

function useRoutineChoices(chosen: string | null, runs: readonly RoutineRun[]) {
  const routines = useRoutines(EVERY_ROUTINE);
  const listed = (routines.data?.data ?? []).map(({ id, title, deleted_at }) => ({
    id,
    name: title,
    removed: deleted_at !== null,
  }));
  const run = listed.some(({ id }) => id === chosen) ? undefined : runs.find(({ routine_id }) => routine_id === chosen);
  const options = run ? [...listed, { id: run.routine_id, name: run.title, removed: false }] : listed;
  const name = options.find(({ id }) => id === chosen)?.name;
  return {
    options,
    name: name ?? (routines.isPending ? CHIP_NAME_LOADING : CHIP_NAME_UNKNOWN),
    pending: routines.isPending,
    failed: routines.isError,
    onRetry: () => void routines.refetch(),
  };
}

function RoutineRunsList() {
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(runFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD.preset, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const runs = useRoutineRuns({
    ...pagination.apiParams,
    ...periodDateParams(period.value, today),
    ...(filters.rotina ? { routine_id: filters.rotina } : {}),
    ...(filters.situacao ? { status: filters.situacao } : {}),
    ...currentResponsibleParamsOf(filters.responsavel),
  });
  const runsError = usePageError(runs);
  const { name: routineName, ...routines } = useRoutineChoices(filters.rotina, runs.data?.data ?? []);
  const responsibleName = useResponsibleFilterName(filters.responsavel);

  if (isForbidden(runsError)) return <ForbiddenState />;

  const total = runs.data?.meta.total;
  const periodChanged = period.value.preset !== DEFAULT_PERIOD.preset;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const found = total === undefined ? "" : runCountText(total);
  const countText = found && !periodChanged ? `${found} ${ROUTINE_RUNS_TEXTS.inDefaultPeriod}` : found;
  const values: FilterValues = {
    period: period.value,
    rotina: filters.rotina,
    situacao: filters.situacao,
    responsavel: filters.responsavel,
  };
  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const helper = createDataTableColumnHelper<RoutineRun>();
  const columns = helper.columns([
    helper.display({
      id: "day",
      header: "Dia",
      meta: { className: "tabular-nums" },
      cell: (info) => {
        const { id, day, title } = info.row.original;
        const text = formatCalendarDate(day);
        return (
          <TextLink href={routineRunHref(id)} aria-label={`Execução de ${text}: ${title}`}>
            {text}
          </TextLink>
        );
      },
    }),
    helper.display({
      id: "title",
      header: "Rotina",
      meta: { className: "whitespace-normal" },
      cell: (info) => info.row.original.title,
    }),
    helper.display({
      id: "responsibles",
      header: "Responsáveis",
      meta: { className: "whitespace-normal" },
      cell: (info) => <FirstResponsibles people={info.row.original.responsibles} />,
    }),
    helper.display({
      id: "situation",
      header: "Situação",
      cell: (info) => <RunStatusBadge run={info.row.original} />,
    }),
    helper.display({
      id: "unmarked",
      header: "Itens sem marcar",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="line-clamp-2 max-w-xs">
          <OrDash text={unmarkedText(info.row.original)} />
        </span>
      ),
    }),
    helper.display({
      id: "concluded_by",
      header: "Feita por",
      meta: { className: "whitespace-normal" },
      cell: ({ row: { original: run } }) => <OrDash text={run.concluded_by && personName(run.concluded_by)} />,
    }),
  ]);

  return (
    <div className="flex flex-col">
      <PageHeader title="Execuções" count={countText} />
      <SectionNav label={ROUTINE_PAGES_LABEL} links={ROUTINE_PAGES} />
      <FoundAnnouncement text={isFiltered && !runs.isFetching ? countText : ""} />
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={values}
          onChange={({ period: nextPeriod, ...rest }) => {
            setFilters(rest);
            if (nextPeriod !== period.value) period.setValue(nextPeriod);
          }}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="period">
                <PeriodFilter
                  allowAll
                  label={DAY_LABEL}
                  value={draft.period}
                  active={draft.period.preset !== DEFAULT_PERIOD.preset}
                  onChange={(next) => change({ period: next })}
                />
              </FilterField>
              <FilterField kind="select">
                <RecordSelect
                  {...routines}
                  variant="filter"
                  value={draft.rotina}
                  onChange={(rotina) => change({ rotina })}
                  placeholder="Escolha a rotina"
                  noneLabel="Todas as rotinas"
                  noneShort={draft.rotina === null ? "Todas" : routineName}
                  emptyText="Nenhuma rotina encontrada."
                  removedSuffix={REMOVED_SUFFIX}
                  filterName="Rotina"
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Situação"
                  allLabel="Todas"
                  options={SITUATION_OPTIONS}
                  value={draft.situacao}
                  onChange={(next) => change({ situacao: SITUATIONS.find((value) => value === next) ?? null })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <ResponsibleFilter
                  offersFormer={false}
                  value={draft.responsavel}
                  onChange={(responsavel) => change({ responsavel })}
                />
              </FilterField>
            </>
          )}
          chips={phoneChips([
            {
              key: "periodo",
              label: DAY_LABEL,
              value: periodChanged ? periodChipValue(period.value) : null,
              onRemove: () => period.setValue(DEFAULT_PERIOD),
            },
            {
              key: "rotina",
              label: "Rotina",
              value: filters.rotina === null ? null : routineName,
              onRemove: () => setFilters({ rotina: null }),
            },
            {
              key: "situacao",
              label: "Situação",
              value: SITUATION_OPTIONS.find((option) => option.value === filters.situacao)?.label ?? null,
              onRemove: () => setFilters({ situacao: null }),
            },
            {
              key: "responsavel",
              label: "Responsável",
              value: responsibleName,
              onRemove: () => setFilters({ responsavel: null }),
            },
          ])}
          filterCount={4}
          activeCount={activeKeys.length + (periodChanged ? 1 : 0)}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      <DataTable<RoutineRun>
        caption="Lista de execuções das rotinas"
        columns={columns}
        data={runs.data?.data}
        total={total}
        getRowId={(run) => run.id}
        isPending={runs.isPending}
        isFetching={runs.isFetching}
        error={runs.error}
        onRetry={() => void runs.refetch()}
        empty={
          isFiltered ? (
            <FilteredEmpty description={ROUTINE_RUNS_TEXTS.filteredEmpty} onClear={clearAll} />
          ) : (
            <EmptyState
              icon={Repeat}
              title={ROUTINE_RUNS_TEXTS.emptyTitle}
              description={ROUTINE_RUNS_TEXTS.empty}
              action={
                <Button asChild variant="outline">
                  <Link href={ROUTINES_PATH}>Ver as rotinas</Link>
                </Button>
              }
            />
          )
        }
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(run) => {
          const unmarked = unmarkedText(run);
          return (
            <div className="flex flex-col items-start gap-1">
              <TextLink href={routineRunHref(run.id)} className="inline-flex min-h-11 items-center">
                {`${formatCalendarDate(run.day)} · ${run.title}`}
              </TextLink>
              <RunStatusBadge run={run} />
              <span className="text-sm text-muted-foreground">
                <FirstResponsibles people={run.responsibles} />
              </span>
              {run.concluded_by ? (
                <span className="text-sm text-muted-foreground">{`Feita por ${personName(run.concluded_by)}`}</span>
              ) : null}
              {unmarked ? (
                <span className="line-clamp-2 text-sm text-muted-foreground">{`Itens sem marcar: ${unmarked}`}</span>
              ) : null}
            </div>
          );
        }}
      />
    </div>
  );
}

export function RoutineRunsPage() {
  const canRead = useCan("routine:read");
  return canRead ? <RoutineRunsList /> : <ForbiddenState />;
}
