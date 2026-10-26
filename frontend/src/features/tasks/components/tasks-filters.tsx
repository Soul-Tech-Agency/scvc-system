"use client";

import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useId, useState } from "react";

import { FilterBar, useInsideFilterSheet } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { MemberCombobox } from "@/components/shared/member-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { SearchInput } from "@/components/shared/search-input";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Collapsible, CollapsibleContent } from "@/components/ui/collapsible";
import { Label } from "@/components/ui/label";
import { searchParser } from "@/lib/list-params";
import type { PeriodParams, PeriodValue } from "@/lib/period";

import type { TaskListParams } from "../api/keys";
import type { Priority, TaskSituation, TaskStatus } from "../api/tasks";
import { PRIORITY_LABELS, TASK_SITUATION_LABELS } from "../lib/labels";
import { AreaSelect, SectorSelect } from "./area-select";

export const STATUS_FILTERS = ["open", "to_do", "in_progress", "done", "canceled", "all"] as const;
export type StatusFilter = (typeof STATUS_FILTERS)[number];
export const SITUATIONS = ["on_schedule", "due_today", "overdue", "on_time", "late"] as const;
export const PRIORITIES = ["high", "medium", "low"] as const;
export const FORMER = "ex";
export const FORMER_LABEL = "Quem saiu da companhia";
export const FORMER_CHECKBOX = "Só de quem saiu da companhia";
export const MORE_FILTERS = "Mais filtros";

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

export const MORE_KEYS = ["setor", "pediu"] as const;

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
    ...(filters.area ? { area_id: filters.area } : {}),
    ...(filters.setor ? { sector_id: filters.setor } : {}),
    ...(filters.responsavel === FORMER
      ? { former_responsible: true }
      : filters.responsavel
        ? { responsible_id: filters.responsavel }
        : {}),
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

function MoreFilters({
  active,
  children,
}: {
  active: boolean;
  children: React.ReactNode;
}) {
  const inSheet = useInsideFilterSheet();
  const contentId = useId();
  const [open, setOpen] = useState(active);
  if (inSheet) return <>{children}</>;
  const shown = open || active;
  return (
    <Collapsible open={shown} onOpenChange={setOpen} className="contents">
      <Button
        type="button"
        variant="outline"
        aria-expanded={shown}
        aria-controls={contentId}
        onClick={() => setOpen(!shown)}
      >
        {MORE_FILTERS}
      </Button>
      <CollapsibleContent id={contentId} className="flex basis-full flex-col gap-3 md:flex-row md:flex-wrap md:items-center">
        {children}
      </CollapsibleContent>
    </Collapsible>
  );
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
  const moreActive =
    MORE_KEYS.some((key) => values[key] !== null) || values.responsavel === FORMER || period.value.preset !== "todos";
  return (
    <FilterBar<TaskFilterValues>
      search={
        <SearchInput
          value={busca}
          onSearch={onSearch}
          label="Buscar tarefas"
          placeholder="Buscar por número ou tarefa"
        />
      }
      values={values}
      onChange={onChange}
      renderFilters={(draft, change) => (
        <>
          <FilterSelect
            label="Status"
            allLabel="Abertas"
            options={STATUS_OPTIONS}
            value={draft.status === "open" ? null : draft.status}
            onChange={(next) => change({ status: pick(STATUS_FILTERS, next) ?? "open" })}
          />
          <FilterSelect
            label="Situação"
            allLabel="Todas"
            options={SITUATION_OPTIONS}
            value={draft.situacao}
            onChange={(next) => change({ situacao: pick(SITUATIONS, next) })}
          />
          <AreaSelect
            variant="filter"
            value={draft.area}
            onChange={(area) => change({ area, setor: null })}
          />
          <MemberCombobox
            variant="filter"
            label="Responsável"
            allLabel="Todos"
            leadingOptions={[{ value: FORMER, label: FORMER_LABEL }]}
            value={draft.responsavel}
            onChange={(responsavel) => change({ responsavel })}
            className="md:w-56"
          />
          <FilterSelect
            label="Prioridade"
            allLabel="Todas"
            options={PRIORITY_OPTIONS}
            value={draft.prioridade}
            onChange={(next) => change({ prioridade: pick(PRIORITIES, next) })}
          />
          <MoreFilters active={moreActive}>
            <SectorSelect
              variant="filter"
              areaId={draft.area}
              value={draft.setor}
              onChange={(setor) => change({ setor })}
            />
            <MemberCombobox
              variant="filter"
              label="Quem pediu"
              allLabel="Todos"
              value={draft.pediu}
              onChange={(pediu) => change({ pediu })}
              className="md:w-56"
            />
            <PeriodFilter
              label="Criada em"
              value={period.value}
              allowAll
              onChange={(next: PeriodValue) => period.setValue(next)}
            />
            <FormerCheckbox
              checked={draft.responsavel === FORMER}
              onChange={(checked) =>
                change({ responsavel: checked ? FORMER : draft.responsavel === FORMER ? null : draft.responsavel })
              }
            />
          </MoreFilters>
        </>
      )}
      filterCount={9}
      activeCount={activeCount}
      isFiltered={isFiltered}
      onClear={onClear}
    />
  );
}
