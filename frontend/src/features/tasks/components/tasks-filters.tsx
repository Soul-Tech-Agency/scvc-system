"use client";

import { useQuery } from "@tanstack/react-query";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useId } from "react";

import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { MemberCombobox } from "@/components/shared/member-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { SearchInput } from "@/components/shared/search-input";
import { Checkbox } from "@/components/ui/checkbox";
import { Label } from "@/components/ui/label";
import { searchParser } from "@/lib/list-params";
import { fetchMemberNames, memberNameKeys } from "@/lib/records/member-names";
import { meQueryOptions } from "@/lib/account/queries";
import { periodLabel, type PeriodParams, type PeriodValue } from "@/lib/period";
import { MEMBER_ME_LABEL, UNKNOWN_MEMBER_NAME } from "@/components/shared/member-combobox";
import { PICKER_PAGE_SIZE } from "@/components/shared/record-combobox";

import type { TaskListParams } from "../api/keys";
import type { Priority, TaskSituation, TaskStatus } from "../api/tasks";
import { NO_AREA_FILTER, NO_AREA_LABEL, PRIORITY_LABELS, TASK_SITUATION_LABELS } from "../lib/labels";
import { areaListQueryOptions, sectorListQueryOptions, AREAS_PAGE_SIZE, SECTORS_PAGE_SIZE } from "../api/areas";
import { AreaSelect, SectorSelect } from "./area-select";
import { ResponsibleFilter, FORMER_FILTER_VALUE, responsibleParamsOf, useResponsibleFilterName } from "./responsible-filter";

export const STATUS_FILTERS = ["open", "to_do", "in_progress", "done", "canceled", "all"] as const;
export type StatusFilter = (typeof STATUS_FILTERS)[number];
export const SITUATIONS = ["on_schedule", "due_today", "overdue", "on_time", "late"] as const;
export const PRIORITIES = ["high", "medium", "low"] as const;
export const FORMER = FORMER_FILTER_VALUE;
export const FORMER_LABEL = "Quem saiu da companhia";
export const FORMER_CHECKBOX = "Só de quem saiu da companhia";

const STATUS_FILTER_LABELS: Record<Exclude<StatusFilter, "open">, string> = {
  to_do: "A fazer",
  in_progress: "Em andamento",
  done: "Concluídas",
  canceled: "Canceladas",
  all: "Todas",
};

const STATUS_OPTIONS = (Object.keys(STATUS_FILTER_LABELS) as (keyof typeof STATUS_FILTER_LABELS)[]).map((value) => ({
  value,
  label: STATUS_FILTER_LABELS[value],
}));
const SITUATION_OPTIONS = SITUATIONS.map((value) => ({ value, label: TASK_SITUATION_LABELS[value] }));
const PRIORITY_OPTIONS = PRIORITIES.map((value) => ({ value, label: PRIORITY_LABELS[value] }));

export const taskFilters = {
  busca: searchParser,
  status: parseAsStringLiteral(STATUS_FILTERS).withDefault("open"),
  situacao: parseAsStringLiteral(SITUATIONS),
  area: parseAsString,
  setor: parseAsString,
  responsavel: parseAsString,
  pediu: parseAsString,
  prioridade: parseAsStringLiteral(PRIORITIES),
};

export type TaskFilterValues = {
  status: StatusFilter;
  situacao: TaskSituation | null;
  area: string | null;
  setor: string | null;
  responsavel: string | null;
  pediu: string | null;
  prioridade: Priority | null;
};

export function statusParams(status: StatusFilter): TaskStatus[] {
  if (status === "all") return [];
  if (status === "open") return ["to_do", "in_progress"];
  return [status];
}

export function taskListParams(
  filters: TaskFilterValues & { busca: string },
  period: { from?: string; to?: string },
): TaskListParams {
  const status = statusParams(filters.status);
  return {
    ...(status.length > 0 ? { status } : {}),
    ...(filters.situacao ? { situation: filters.situacao } : {}),
    ...(filters.area === NO_AREA_FILTER ? { without_area: true } : filters.area ? { area_id: filters.area } : {}),
    ...(filters.setor ? { sector_id: filters.setor } : {}),
    ...responsibleParamsOf(filters.responsavel),
    ...(filters.pediu ? { requester_id: filters.pediu } : {}),
    ...(filters.prioridade ? { priority: filters.prioridade } : {}),
    ...period,
    ...(filters.busca ? { search: filters.busca } : {}),
  };
}

function pick<T extends string>(values: readonly T[], value: string | null): T | null {
  return values.find((candidate) => candidate === value) ?? null;
}

function FormerCheckbox({ checked, onChange }: { checked: boolean; onChange: (checked: boolean) => void }) {
  const id = useId();
  return (
    <div className="flex min-h-11 items-center gap-2 md:min-h-9">
      <Checkbox id={id} checked={checked} onCheckedChange={(next) => onChange(next === true)} />
      <Label htmlFor={id}>{FORMER_CHECKBOX}</Label>
    </div>
  );
}

type BarValues = TaskFilterValues & { period: PeriodValue };

const ALL_PERIOD = { preset: "todos", from: null, to: null } as const;

function useTaskChips(
  values: TaskFilterValues,
  period: PeriodParams,
  onChange: (values: TaskFilterValues) => void,
): FilterChip[] {
  const areas = useQuery({
    ...areaListQueryOptions({ per_page: AREAS_PAGE_SIZE, include_removed: true }),
    enabled: values.area !== null,
  });
  const sectors = useQuery({
    ...sectorListQueryOptions({ per_page: SECTORS_PAGE_SIZE, include_removed: true }),
    enabled: values.setor !== null,
  });
  const memberId = values.pediu;
  const responsibleName = useResponsibleFilterName(values.responsavel);
  const me = useQuery({ ...meQueryOptions(), enabled: memberId !== null });
  const members = useQuery({
    queryKey: memberNameKeys.list({ per_page: PICKER_PAGE_SIZE }),
    queryFn: ({ signal }) => fetchMemberNames({ per_page: PICKER_PAGE_SIZE }, { signal }),
    enabled: memberId !== null,
  });
  const memberName = (id: string) =>
    me.data?.id === id
      ? MEMBER_ME_LABEL
      : (members.data?.data.find((member) => member.user_id === id)?.name ?? UNKNOWN_MEMBER_NAME);
  const chip = (key: string, label: string, value: string, patch: Partial<TaskFilterValues>, show: FilterChip["show"] = "always"): FilterChip => ({
    key,
    label,
    value,
    show,
    onRemove: () => onChange({ ...values, ...patch }),
  });
  const chips: FilterChip[] = [];
  if (values.status !== "open") {
    chips.push(chip("status", "Status", STATUS_FILTER_LABELS[values.status], { status: "open" }, "phone"));
  }
  if (values.situacao) {
    chips.push(chip("situacao", "Situação", TASK_SITUATION_LABELS[values.situacao], { situacao: null }, "phone"));
  }
  if (values.responsavel && values.responsavel !== FORMER) {
    chips.push(chip("responsavel", "Responsável", responsibleName ?? UNKNOWN_MEMBER_NAME, { responsavel: null }, "phone"));
  }
  if (values.area) {
    const name =
      values.area === NO_AREA_FILTER
        ? NO_AREA_LABEL
        : (areas.data?.data.find((area) => area.id === values.area)?.name ?? values.area);
    chips.push(chip("area", "Área", name, { area: null, setor: null }));
  }
  if (values.setor) {
    const name = sectors.data?.data.find((sector) => sector.id === values.setor)?.name ?? values.setor;
    chips.push(chip("setor", "Setor", name, { setor: null }));
  }
  if (values.prioridade) {
    chips.push(chip("prioridade", "Prioridade", PRIORITY_LABELS[values.prioridade], { prioridade: null }));
  }
  if (values.pediu) chips.push(chip("pediu", "Quem pediu", memberName(values.pediu), { pediu: null }));
  if (period.value.preset !== "todos") {
    chips.push({
      key: "criada",
      label: "Criada em",
      value: periodLabel(period.value, "Criada em"),
      onRemove: () => period.setValue(ALL_PERIOD),
    });
  }
  if (values.responsavel === FORMER) {
    chips.push(chip("ex", "Responsável", FORMER_LABEL, { responsavel: null }));
  }
  return chips;
}

export function TasksFilters({
  busca,
  values,
  onSearch,
  onChange,
  period,
  isFiltered,
  activeCount,
  onClear,
}: {
  busca: string;
  values: TaskFilterValues;
  onSearch: (busca: string) => void;
  onChange: (values: TaskFilterValues) => void;
  period: PeriodParams;
  isFiltered: boolean;
  activeCount: number;
  onClear: () => void;
}) {
  const chips = useTaskChips(values, period, onChange);
  const moreActiveCount =
    (values.area ? 1 : 0) +
    (values.setor ? 1 : 0) +
    (values.prioridade ? 1 : 0) +
    (values.pediu ? 1 : 0) +
    (values.responsavel === FORMER ? 1 : 0) +
    (period.value.preset !== "todos" ? 1 : 0);
  return (
    <FilterBar<BarValues>
      search={
        <SearchInput
          value={busca}
          onSearch={onSearch}
          label="Buscar tarefas"
          placeholder="Buscar por número ou tarefa"
        />
      }
      values={{ ...values, period: period.value }}
      onChange={({ period: nextPeriod, ...rest }) => {
        onChange(rest);
        if (nextPeriod !== period.value) period.setValue(nextPeriod);
      }}
      renderFilters={(draft, change) => (
        <>
          <FilterField kind="select">
            <FilterSelect
              label="Status"
              allLabel="Abertas"
              options={STATUS_OPTIONS}
              value={draft.status === "open" ? null : draft.status}
              onChange={(next) => change({ status: pick(STATUS_FILTERS, next) ?? "open" })}
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label="Situação"
              allLabel="Todas"
              options={SITUATION_OPTIONS}
              value={draft.situacao}
              onChange={(next) => change({ situacao: pick(SITUATIONS, next) })}
            />
          </FilterField>
          <FilterField kind="combobox">
            <ResponsibleFilter value={draft.responsavel} onChange={(responsavel) => change({ responsavel })} />
          </FilterField>
        </>
      )}
      renderMore={(draft, change) => (
        <>
          <FilterField kind="select">
            <AreaSelect
              variant="filter"
              offersNoArea
              value={draft.area}
              onChange={(area) => change({ area, setor: null })}
            />
          </FilterField>
          <FilterField kind="select">
            <SectorSelect
              variant="filter"
              areaId={draft.area === NO_AREA_FILTER ? null : draft.area}
              disabled={draft.area === NO_AREA_FILTER}
              value={draft.setor}
              onChange={(setor) => change({ setor })}
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label="Prioridade"
              allLabel="Todas"
              options={PRIORITY_OPTIONS}
              value={draft.prioridade}
              onChange={(next) => change({ prioridade: pick(PRIORITIES, next) })}
            />
          </FilterField>
          <FilterField kind="combobox">
            <MemberCombobox
              variant="filter"
              label="Quem pediu"
              allLabel="Todos"
              value={draft.pediu}
              onChange={(pediu) => change({ pediu })}
            />
          </FilterField>
          <FilterField kind="period">
            <PeriodFilter
              label="Criada em"
              value={draft.period}
              allowAll
              onChange={(next: PeriodValue) => change({ period: next })}
            />
          </FilterField>
          <FilterField kind="switch">
            <FormerCheckbox
              checked={draft.responsavel === FORMER}
              onChange={(checked) =>
                change({ responsavel: checked ? FORMER : draft.responsavel === FORMER ? null : draft.responsavel })
              }
            />
          </FilterField>
        </>
      )}
      moreActiveCount={moreActiveCount}
      chips={chips}
      filterCount={9}
      activeCount={activeCount}
      isFiltered={isFiltered}
      onClear={onClear}
    />
  );
}
