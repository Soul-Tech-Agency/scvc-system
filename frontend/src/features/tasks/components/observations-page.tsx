"use client";

import { useQuery } from "@tanstack/react-query";
import { MessageSquareText } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { MemberCombobox } from "@/components/shared/member-combobox";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { EMPTY_VALUE, formatCalendarDate, formatCount } from "@/lib/formatters";
import { periodChipValue, phoneChips } from "@/lib/filter-chip-sources";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodDateParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";

import type { ObservationListParams } from "../api/keys";
import { useObservations, type Observation, type ObservationSituation, type RecordKind } from "../api/observations";
import { NEW_OBSERVATION_PATH, OBSERVATION_SITUATION_LABELS, observationHref, personName, taskHref } from "../lib/labels";
import { AREAS_PAGE_SIZE, SECTORS_PAGE_SIZE, areaListQueryOptions, sectorListQueryOptions } from "../api/areas";
import { AreaSelect, SectorSelect } from "./area-select";
import { CreateLink, FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";
import { useMemberChipName } from "./member-chip-name";
import { ObservationSituationBadge } from "./task-badges";
import { canOpenTask } from "../lib/task-access";
import { TextLink } from "@/components/shared/text-link";

export const FILTERED_EMPTY_TEXT =
  "Nenhuma observação corresponde aos filtros. Confira o que você escolheu ou limpe os filtros.";
const DEFAULT_PERIOD = "7d";
const SITUATION_FILTERS = ["problem", "ok", "done", "minor", "moderate", "severe"] as const;
const RECORD_KINDS = ["inspection", "task"] as const;
const SHEET_KEYS = ["area", "setor", "situacao", "autor", "tipo"] as const;
const LOADING_NAME = "…";
const NOT_FOUND_NAME = "não encontrado";

type SituationFilter = (typeof SITUATION_FILTERS)[number];

const observationFilters = {
  area: parseAsString,
  setor: parseAsString,
  situacao: parseAsStringLiteral(SITUATION_FILTERS),
  autor: parseAsString,
  tipo: parseAsStringLiteral(RECORD_KINDS),
  tarefa: parseAsString,
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

const SITUATION_OPTIONS = [
  { value: "problem", label: "Com problema" },
  ...(["ok", "done", "minor", "moderate", "severe"] as const).map((value) => ({ value, label: OBSERVATION_SITUATION_LABELS[value] })),
];

const RECORD_OPTIONS: { value: RecordKind; label: string }[] = [
  { value: "inspection", label: "Vistoria" },
  { value: "task", label: "Tarefa" },
];

type FilterValues = {
  period: PeriodValue;
  area: string | null;
  setor: string | null;
  situacao: SituationFilter | null;
  autor: string | null;
  tipo: RecordKind | null;
};

function pick<T extends string>(values: readonly T[], value: string | null): T | null {
  return values.find((item) => item === value) ?? null;
}

export function observationCountText(count: number): string {
  return count === 1 ? "1 observação" : `${formatCount(count)} observações`;
}

export function situationParam(value: SituationFilter): ObservationSituation[] {
  return value === "problem" ? ["minor", "moderate", "severe"] : [value];
}

export function observationLinkLabel(observation: Observation): string {
  return [
    `Observação de ${formatCalendarDate(observation.date)}`,
    OBSERVATION_SITUATION_LABELS[observation.situation],
    observation.sector?.name,
  ]
    .filter(Boolean)
    .join(", ");
}

function SectorText({ observation }: { observation: Observation }) {
  if (!observation.sector) return <span className="text-muted-foreground">{EMPTY_VALUE}</span>;
  return (
    <span className="flex flex-col">
      <span>{observation.point ? `${observation.sector.name} · ${observation.point}` : observation.sector.name}</span>
      <span className="text-sm text-muted-foreground">{observation.sector.area.name}</span>
    </span>
  );
}

function TaskCell({ observation, canRead }: { observation: Observation; canRead: boolean }) {
  const task = observation.opened_task;
  if (!task) return <span className="text-muted-foreground">{EMPTY_VALUE}</span>;
  const text = `nº ${task.number}`;
  return canRead ? <TextLink href={taskHref(task.id)}>{text}</TextLink> : <span>{text}</span>;
}

function useObservationChips(
  filters: { area: string | null; setor: string | null; autor: string | null },
  setFilters: (patch: { area?: null; setor?: null }) => void,
): FilterChip[] {
  const areas = useQuery({
    ...areaListQueryOptions({ per_page: AREAS_PAGE_SIZE, include_removed: true }),
    enabled: filters.area !== null,
  });
  const sectors = useQuery({
    ...sectorListQueryOptions({ per_page: SECTORS_PAGE_SIZE, include_removed: true }),
    enabled: filters.setor !== null,
  });
  const chips: FilterChip[] = [];
  if (filters.area) {
    const name = areas.data?.data.find((area) => area.id === filters.area)?.name;
    chips.push({
      key: "area",
      label: "Área",
      value: name ?? (areas.isPending ? LOADING_NAME : NOT_FOUND_NAME),
      onRemove: () => setFilters({ area: null, setor: null }),
    });
  }
  if (filters.setor) {
    const name = sectors.data?.data.find((sector) => sector.id === filters.setor)?.name;
    chips.push({
      key: "setor",
      label: "Setor",
      value: name ?? (sectors.isPending ? LOADING_NAME : NOT_FOUND_NAME),
      onRemove: () => setFilters({ setor: null }),
    });
  }
  return chips;
}

function ObservationsList() {
  const canCreate = useCan("observation:create");
  const canReadTasks = useCan("task:read");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(observationFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: filters.tarefa ? "todos" : DEFAULT_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());

  const params: ObservationListParams = {
    ...pagination.apiParams,
    ...periodDateParams(period.value, today),
    ...(filters.area ? { area_id: filters.area } : {}),
    ...(filters.setor ? { sector_id: filters.setor } : {}),
    ...(filters.situacao ? { situation: situationParam(filters.situacao) } : {}),
    ...(filters.autor ? { author_id: filters.autor } : {}),
    ...(filters.tipo ? { record_of: filters.tipo } : {}),
    ...(filters.tarefa ? { task_id: filters.tarefa } : {}),
  };
  const observations = useObservations(params);
  const moreChips = useObservationChips(filters, (patch) => setFilters(patch));
  const authorName = useMemberChipName(filters.autor);

  if (isApiError(observations.error) && observations.error.status === 403) return <ForbiddenState />;

  const canSeeTask = (observation: Observation) =>
    observation.opened_task !== null && canOpenTask(canReadTasks, observation.opened_task);
  const periodChanged = period.value.preset !== (filters.tarefa ? "todos" : DEFAULT_PERIOD);
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const sheetActive = activeKeys.filter((key) => (SHEET_KEYS as readonly string[]).includes(String(key))).length;
  const total = observations.data?.meta.total;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const helper = createDataTableColumnHelper<Observation>();
  const columns = helper.columns([
    helper.display({
      id: "date",
      header: "Data",
      meta: { className: "tabular-nums" },
      cell: (info) => (
        <TextLink href={observationHref(info.row.original.id)} aria-label={observationLinkLabel(info.row.original)}>
          {formatCalendarDate(info.row.original.date)}
        </TextLink>
      ),
    }),
    helper.display({
      id: "sector",
      header: "Setor / ponto",
      meta: { className: "whitespace-normal" },
      cell: (info) => <SectorText observation={info.row.original} />,
    }),
    helper.display({
      id: "situation",
      header: "Situação",
      cell: (info) => <ObservationSituationBadge situation={info.row.original.situation} />,
    }),
    helper.display({
      id: "text",
      header: "O que foi visto",
      meta: { className: "whitespace-normal" },
      cell: (info) => <span className="line-clamp-2 max-w-md">{info.row.original.text}</span>,
    }),
    helper.display({
      id: "author",
      header: "Registrada por",
      meta: { className: "whitespace-normal" },
      cell: (info) => personName(info.row.original.author),
    }),
    helper.display({
      id: "task",
      header: "Tarefa",
      meta: { align: "right" },
      cell: (info) => <TaskCell observation={info.row.original} canRead={canSeeTask(info.row.original)} />,
    }),
  ]);

  const empty = isFiltered ? (
    <FilteredEmpty description={FILTERED_EMPTY_TEXT} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={MessageSquareText}
      title="Nenhuma observação registrada"
      description="As observações da vistoria, das tarefas e das rotinas aparecem aqui, com as fotos e os vídeos."
      action={canCreate ? <CreateLink href={NEW_OBSERVATION_PATH}>Fazer a vistoria</CreateLink> : null}
    />
  );

  const values: FilterValues = {
    period: period.value,
    area: filters.area,
    setor: filters.setor,
    situacao: filters.situacao,
    autor: filters.autor,
    tipo: filters.tipo,
  };

  return (
    <div className="flex flex-col">
      <PageHeader title="Observações" count={total === undefined ? undefined : observationCountText(total)} />
      <FoundAnnouncement
        text={isFiltered && total !== undefined && !observations.isFetching ? observationCountText(total) : ""}
      />
      <div className="mb-4 flex flex-col gap-3">
        <FilterBar<FilterValues>
          values={values}
          onChange={({ period: nextPeriod, ...rest }) => {
            setFilters(rest);
            if (nextPeriod !== period.value) period.setValue(nextPeriod);
          }}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="period">
                <PeriodFilter value={draft.period} active={draft.period.preset !== (filters.tarefa ? "todos" : DEFAULT_PERIOD)} allowAll onChange={(next: PeriodValue) => change({ period: next })} />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Situação"
                  allLabel="Todas"
                  options={SITUATION_OPTIONS}
                  value={draft.situacao}
                  onChange={(next) => change({ situacao: pick(SITUATION_FILTERS, next) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Registrada em"
                  allLabel="Todas"
                  options={RECORD_OPTIONS}
                  value={draft.tipo}
                  onChange={(next) => change({ tipo: pick(RECORD_KINDS, next) })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <MemberCombobox
                  variant="filter"
                  label="Quem registrou"
                  allLabel="Todos"
                  value={draft.autor}
                  selected={filters.autor && authorName ? { user_id: filters.autor, name: authorName } : null}
                  onChange={(autor) => change({ autor })}
                />
              </FilterField>
            </>
          )}
          renderMore={(draft, change) => (
            <>
              <FilterField kind="select">
                <AreaSelect variant="filter" value={draft.area} onChange={(area) => change({ area, setor: null })} />
              </FilterField>
              <FilterField kind="select">
                <SectorSelect
                  variant="filter"
                  areaId={draft.area}
                  value={draft.setor}
                  onChange={(setor) => change({ setor })}
                />
              </FilterField>
            </>
          )}
          moreActiveCount={(filters.area ? 1 : 0) + (filters.setor ? 1 : 0)}
          chips={[
            ...(filters.tarefa
              ? [{ key: "tarefa", label: "Só desta tarefa", onRemove: () => setFilters({ tarefa: null }) }]
              : []),
            ...phoneChips([
              {
                key: "periodo",
                label: "Período",
                value: periodChanged ? periodChipValue(period.value) : null,
                onRemove: () => period.setValue({ preset: filters.tarefa ? "todos" : DEFAULT_PERIOD, from: null, to: null }),
              },
              {
                key: "situacao",
                label: "Situação",
                value: SITUATION_OPTIONS.find((option) => option.value === filters.situacao)?.label ?? null,
                onRemove: () => setFilters({ situacao: null }),
              },
              {
                key: "tipo",
                label: "Registrada em",
                value: RECORD_OPTIONS.find((option) => option.value === filters.tipo)?.label ?? null,
                onRemove: () => setFilters({ tipo: null }),
              },
              { key: "autor", label: "Quem registrou", value: authorName, onRemove: () => setFilters({ autor: null }) },
            ]),
            ...moreChips,
          ]}
          filterCount={5}
          activeCount={sheetActive + (periodChanged ? 1 : 0)}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      <DataTable<Observation>
        caption="Lista de observações"
        columns={columns}
        data={observations.data?.data}
        total={total}
        getRowId={(observation) => observation.id}
        isPending={observations.isPending}
        isFetching={observations.isFetching}
        error={observations.error}
        onRetry={() => void observations.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(observation) => (
          <div className="flex flex-col gap-1">
            <div className="flex flex-wrap items-center gap-2">
              <ObservationSituationBadge situation={observation.situation} />
              <TextLink
                href={observationHref(observation.id)}
                aria-label={observationLinkLabel(observation)}
                className="inline-flex min-h-11 items-center tabular-nums"
              >
                {formatCalendarDate(observation.date)}
              </TextLink>
            </div>
            <SectorText observation={observation} />
            <span className="line-clamp-2 text-sm">{observation.text}</span>
            {observation.opened_task ? (
              <span className="text-sm">
                <TaskCell observation={observation} canRead={canSeeTask(observation)} />
              </span>
            ) : null}
          </div>
        )}
      />
    </div>
  );
}

export function ObservationsPage() {
  const canRead = useCan("observation:read");
  return canRead ? <ObservationsList /> : <ForbiddenState />;
}
