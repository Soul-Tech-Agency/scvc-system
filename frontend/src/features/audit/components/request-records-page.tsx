"use client";

import { Activity } from "lucide-react";
import { useQueryStates } from "nuqs";
import { useRef, useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodLabel, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { hiddenChips, phoneChips } from "@/lib/filter-chip-sources";

import { useRequestRecords } from "../api/request-records";
import type { RequestRecordListParams, RequestRecordSummary } from "../api/types";
import {
  REQUEST_RECORDS_PATH,
  REQUEST_RECORDS_TITLE,
  periodKeys,
  requestRecordFilters,
} from "../lib/audit-params";
import {
  METHOD_OPTIONS,
  STATUS_OPTIONS,
  isMethod,
  methodWord,
  statusText,
  type Method,
} from "../lib/request-labels";
import { FILTER_WIDTH, NOTHING_FOUND, optionCountText } from "../lib/audit-labels";
import { ActorFilter } from "./actor-filter";
import { useActorChipName, useAssistantChipName } from "./audit-chip-names";
import { AssistantFilter } from "./assistant-filter";
import { ActorName } from "./actor-name";
import { Duration, RequestStatusBadge } from "./request-parts";
import { FilteredEmpty, RecordCount, openPeriod } from "./list-parts";
import { RouteFilter } from "./route-filter";
import { TextLink } from "@/components/shared/text-link";

const DESCRIPTION =
  "Tudo o que foi aberto ou enviado ao sistema, por pessoas e por programas. Consultar esta página também fica registrado.";
const DEFAULT_PERIOD = "hoje";
const SHEET_KEYS = ["metodo", "resultado", "rota", "quem", "assistente"] as const;

type FilterValues = {
  period: PeriodValue;
  quem: string | null;
  assistente: string | null;
  metodo: Method | null;
  resultado: number | null;
  rota: string | null;
};

function RequestLink({ record }: { record: RequestRecordSummary }) {
  return (
    <TextLink href={`${REQUEST_RECORDS_PATH}/${record.id}`} className="max-w-full self-start wrap-anywhere">
      {methodWord(record.method)}
    </TextLink>
  );
}

function RouteText({ route }: { route: string }) {
  return <span className="text-sm wrap-anywhere text-muted-foreground">{route}</span>;
}

function RequestRecordsList() {
  const meId = useMe().data?.id ?? null;
  const filtersRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(requestRecordFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD });
  const [today] = useState(() => todayInBrasilia());
  const [announce, setAnnounce] = useState(false);
  const [clears, setClears] = useState(0);
  const params: RequestRecordListParams = {
    ...pagination.apiParams,
    ...period.apiParams(today),
    ...(filters.quem ? { actor_id: filters.quem } : {}),
    ...(filters.assistente ? { assistant_connection_id: filters.assistente } : {}),
    ...(filters.metodo ? { method: filters.metodo } : {}),
    ...(filters.resultado !== null ? { status: filters.resultado } : {}),
    ...(filters.rota ? { route: filters.rota } : {}),
  };
  const records = useRequestRecords(params);
  const actorChipName = useActorChipName(filters.quem, meId, records.data?.data ?? []);
  const assistantChipName = useAssistantChipName(filters.assistente);

  if (isApiError(records.error) && records.error.status === 403) return <ForbiddenState />;

  const rows = records.data?.data;
  const periodChanged = period.value.preset !== DEFAULT_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const sheetActive =
    activeKeys.filter((key) => (SHEET_KEYS as readonly string[]).includes(key)).length + (periodChanged ? 1 : 0);

  const change = (patch: Partial<typeof filters>) => {
    setAnnounce(true);
    setFilters(patch);
  };
  const changePeriod = (next: PeriodValue) => {
    setAnnounce(true);
    period.setValue(next);
  };
  const clearAll = () => {
    setAnnounce(true);
    setClears((count) => count + 1);
    clearFilters();
    void setPeriodKeys(null);
  };

  const apply = ({ period: next, ...rest }: FilterValues) => {
    change(rest);
    if (next !== period.value) changePeriod(next);
  };
  const filterChips = [
    ...phoneChips([
      {
        key: "periodo",
        label: "Período",
        value: periodChanged ? periodLabel(period.value, "Período") : null,
        onRemove: () => changePeriod({ preset: DEFAULT_PERIOD, from: null, to: null }),
      },
      {
        key: "metodo",
        label: "Tipo",
        value: METHOD_OPTIONS.find((option) => option.value === filters.metodo)?.label ?? null,
        onRemove: () => change({ metodo: null }),
      },
      {
        key: "resultado",
        label: "Resultado",
        value: filters.resultado === null ? null : statusText(filters.resultado),
        onRemove: () => change({ resultado: null }),
      },
    ]),
    ...hiddenChips([
      { key: "quem", label: "Quem fez", value: actorChipName, onRemove: () => change({ quem: null }) },
      { key: "assistente", label: "Assistente", value: assistantChipName, onRemove: () => change({ assistente: null }) },
      { key: "rota", label: "Rota", value: filters.rota, onRemove: () => change({ rota: null }) },
    ]),
  ];

  const helper = createDataTableColumnHelper<RequestRecordSummary>();
  const columns = helper.columns([
    helper.display({
      id: "request",
      header: "O que foi pedido",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex min-w-0 flex-col gap-1">
          <RequestLink record={info.row.original} />
          <RouteText route={info.row.original.route} />
        </span>
      ),
    }),
    helper.display({
      id: "actor",
      header: "Quem fez",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => <ActorName actor={info.row.original} meId={meId} />,
    }),
    helper.display({
      id: "status",
      header: "Resultado",
      cell: (info) => <RequestStatusBadge status={info.row.original.status} />,
    }),
    helper.display({
      id: "duration",
      header: "Duração",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <Duration ms={info.row.original.duration_ms} />,
    }),
    helper.display({
      id: "when",
      header: "Quando",
      meta: { align: "right" },
      cell: (info) => <DateTime value={info.row.original.occurred_at} format="seconds" />,
    }),
  ]);

  const total = records.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty onClear={clearAll} />
  ) : (
    <EmptyState
      icon={Activity}
      title="Nenhuma requisição neste período"
      description="Quando alguém abrir ou enviar algo no sistema, o registro aparece aqui. Escolha um período maior para ver mais."
      action={
        <Button type="button" variant="outline" onClick={() => openPeriod(filtersRef.current)}>
          Mudar o período
        </Button>
      }
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={REQUEST_RECORDS_TITLE}
        count={<RecordCount total={total} announce={announce} />}
        description={DESCRIPTION}
      />
      <div ref={filtersRef} className="mb-4 flex flex-col gap-3">
        <FilterBar<FilterValues>
          values={{
            period: period.value,
            quem: filters.quem,
            assistente: filters.assistente,
            metodo: filters.metodo,
            resultado: filters.resultado,
            rota: filters.rota,
          }}
          onChange={apply}
          renderFilters={(draft, update) => (
            <>
              <FilterField kind="period">
                <PeriodFilter value={draft.period} active={draft.period.preset !== DEFAULT_PERIOD} onChange={(next) => update({ period: next })} />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Tipo"
                  options={METHOD_OPTIONS}
                  value={draft.metodo}
                  onChange={(next) => update({ metodo: next !== null && isMethod(next) ? next : null })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <OptionCombobox
                  variant="filter"
                  label="Resultado"
                  searchLabel="Buscar resultado"
                  emptyText={NOTHING_FOUND}
                  countText={optionCountText}
                  className={FILTER_WIDTH}
                  allLabel="Todos"
                  value={draft.resultado === null ? null : String(draft.resultado)}
                  options={STATUS_OPTIONS}
                  selectedLabel={draft.resultado === null ? null : statusText(draft.resultado)}
                  onChange={(next) => update({ resultado: next === null ? null : Number(next) })}
                />
              </FilterField>
            </>
          )}
          renderMore={(draft, update) => (
            <>
              <FilterField kind="combobox">
                <ActorFilter value={draft.quem} onChange={(quem) => update({ quem })} meId={meId} rows={rows} />
              </FilterField>
              <FilterField kind="combobox">
                <AssistantFilter value={draft.assistente} onChange={(assistente) => update({ assistente })} />
              </FilterField>
              <FilterField kind="combobox">
                <RouteFilter key={clears} value={draft.rota} onChange={(rota) => update({ rota })} />
              </FilterField>
            </>
          )}
          moreActiveCount={(filters.quem ? 1 : 0) + (filters.assistente ? 1 : 0) + (filters.rota ? 1 : 0)}
          chips={filterChips}
          filterCount={6}
          activeCount={sheetActive}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      <DataTable<RequestRecordSummary>
        caption="Registros de requisições"
        columns={columns}
        data={rows}
        total={total}
        getRowId={(record) => record.id}
        isPending={records.isPending}
        isFetching={records.isFetching}
        error={records.error}
        onRetry={() => void records.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(record) => (
          <div className="flex min-w-0 flex-col gap-1 wrap-anywhere">
            <RequestLink record={record} />
            <RouteText route={record.route} />
            <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted-foreground">
              <ActorName actor={record} meId={meId} />
              <span aria-hidden="true">·</span>
              <DateTime value={record.occurred_at} format="seconds" />
            </span>
            <span>
              <RequestStatusBadge status={record.status} />
            </span>
          </div>
        )}
      />
    </div>
  );
}

export function RequestRecordsPage() {
  const canRead = useCan("request_record:read");
  return canRead ? <RequestRecordsList /> : <ForbiddenState />;
}
