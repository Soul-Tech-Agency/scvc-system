"use client";

import { History } from "lucide-react";
import { useQueryStates } from "nuqs";
import { useRef, useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { isApiError } from "@/lib/api/api-error";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodLabel, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { hiddenChips, phoneChips } from "@/lib/filter-chip-sources";

import { useChangeRecords } from "../api/change-records";
import type { ChangeRecord, ChangeRecordListParams } from "../api/types";
import { recordName } from "../lib/audit-fields";
import {
  actionEntities,
  actionFitsEntity,
  actionLabel,
  actionOptions,
  entityLabel,
  entityOptions,
  FILTER_WIDTH,
  NOTHING_FOUND,
  optionCountText,
} from "../lib/audit-labels";
import {
  CHANGE_RECORDS_PATH,
  CHANGE_RECORDS_TITLE,
  changeRecordFilters,
  periodKeys,
} from "../lib/audit-params";
import { ActorFilter } from "./actor-filter";
import { useActorChipName, useAssistantChipName } from "./audit-chip-names";
import { AssistantFilter } from "./assistant-filter";
import { ActorName } from "./actor-name";
import { RecordNameValue } from "./field-value";
import { FilterChip, FilteredEmpty, RecordCount, openPeriod } from "./list-parts";
import { TextLink } from "@/components/shared/text-link";

const DESCRIPTION =
  "Quem mudou o quê, e quando. Os registros não podem ser editados nem apagados. Consultar esta página também fica registrado.";
const DEFAULT_PERIOD = "7d";

type FilterValues = {
  period: PeriodValue;
  quem: string | null;
  assistente: string | null;
  entidade: string | null;
  acao: string | null;
};

function RecordCell({ record }: { record: ChangeRecord }) {
  const name = recordName(record.before, record.after);
  return (
    <span className="flex min-w-0 flex-col wrap-anywhere">
      <span>{entityLabel(record.entity)}</span>
      {name ? (
        <span className="text-sm text-muted-foreground">
          <RecordNameValue name={name} />
        </span>
      ) : null}
    </span>
  );
}

function ActionLink({ record }: { record: ChangeRecord }) {
  return (
    <TextLink href={`${CHANGE_RECORDS_PATH}/${record.id}`} className="max-w-full self-start wrap-anywhere">
      {actionLabel(record.action)}
    </TextLink>
  );
}

function ChangeRecordsList() {
  const meId = useMe().data?.id ?? null;
  const filtersRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(changeRecordFilters);
  const fromRecord = Boolean(filters.registro || filters.requisicao);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({
    defaultPreset: fromRecord ? "todos" : DEFAULT_PERIOD,
    allowAll: fromRecord,
  });
  const [today] = useState(() => todayInBrasilia());
  const [announce, setAnnounce] = useState(false);
  const params: ChangeRecordListParams = {
    ...pagination.apiParams,
    ...period.apiParams(today),
    ...(filters.quem ? { actor_id: filters.quem } : {}),
    ...(filters.assistente ? { assistant_connection_id: filters.assistente } : {}),
    ...(filters.entidade ? { entity: filters.entidade } : {}),
    ...(filters.acao ? { action: filters.acao } : {}),
    ...(filters.registro ? { entity_id: filters.registro } : {}),
    ...(filters.requisicao ? { request_id: filters.requisicao } : {}),
  };
  const records = useChangeRecords(params);
  const actorChipName = useActorChipName(filters.quem, meId, records.data?.data ?? []);
  const assistantChipName = useAssistantChipName(filters.assistente);

  if (isApiError(records.error) && records.error.status === 403) return <ForbiddenState />;

  const rows = records.data?.data;
  const periodChanged = !fromRecord && period.value.preset !== DEFAULT_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const sheetActive =
    activeKeys.filter((key) => key === "entidade" || key === "acao" || key === "quem" || key === "assistente")
      .length + (periodChanged ? 1 : 0);

  const change = (patch: Partial<typeof filters>) => {
    setAnnounce(true);
    setFilters(patch);
  };
  const apply = ({ period: next, ...rest }: FilterValues) => {
    change(rest);
    if (next !== period.value) changePeriod(next);
  };
  const changePeriod = (next: PeriodValue) => {
    setAnnounce(true);
    period.setValue(next);
  };
  const clearAll = () => {
    setAnnounce(true);
    clearFilters();
    void setPeriodKeys(null);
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
        key: "entidade",
        label: "Registro",
        value: filters.entidade ? entityLabel(filters.entidade) : null,
        onRemove: () => change({ entidade: null }),
      },
      {
        key: "acao",
        label: "Ação",
        value: filters.acao ? actionLabel(filters.acao) : null,
        onRemove: () => change({ acao: null }),
      },
    ]),
    ...hiddenChips([
      { key: "quem", label: "Quem fez", value: actorChipName, onRemove: () => change({ quem: null }) },
      { key: "assistente", label: "Assistente", value: assistantChipName, onRemove: () => change({ assistente: null }) },
    ]),
  ];
  const seenEntities = (rows ?? []).map((row) => row.entity);
  const seenActions = (rows ?? []).map((row) => ({
    code: row.action,
    entities: [...new Set([...actionEntities(row.action), row.entity])],
  }));

  const helper = createDataTableColumnHelper<ChangeRecord>();
  const columns = helper.columns([
    helper.display({
      id: "action",
      header: "O que foi feito",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex min-w-0 flex-col gap-1">
          <ActionLink record={info.row.original} />
          <span className="lg:hidden">
            <RecordCell record={info.row.original} />
          </span>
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
      id: "record",
      header: "Registro",
      meta: { className: "whitespace-normal wrap-anywhere max-lg:hidden" },
      cell: (info) => <RecordCell record={info.row.original} />,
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
      icon={History}
      title="Nenhuma alteração neste período"
      description="Quando alguém cadastrar, alterar ou remover algo, o registro aparece aqui. Escolha um período maior para ver mais."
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
        title={CHANGE_RECORDS_TITLE}
        count={<RecordCount total={total} announce={announce} />}
        description={DESCRIPTION}
      />
      <div ref={filtersRef} className="mb-4 flex flex-col gap-3">
        <FilterBar<FilterValues>
          values={{
            period: period.value,
            quem: filters.quem,
            assistente: filters.assistente,
            entidade: filters.entidade,
            acao: filters.acao,
          }}
          onChange={apply}
          renderFilters={(draft, update) => (
            <>
              <FilterField kind="period">
                <PeriodFilter
                  value={draft.period}
                  allowAll={fromRecord}
                  onChange={(next) => update({ period: next })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <OptionCombobox
                  variant="filter"
                  label="Registro"
                  searchLabel="Buscar registro"
                  emptyText={NOTHING_FOUND}
                  countText={optionCountText}
                  className={FILTER_WIDTH}
                  allLabel="Todos"
                  value={draft.entidade}
                  options={entityOptions(seenEntities)}
                  onChange={(entidade) => {
                    const keepsAction =
                      entidade === null || draft.acao === null || actionFitsEntity(draft.acao, entidade);
                    update(keepsAction ? { entidade } : { entidade, acao: null });
                  }}
                />
              </FilterField>
              <FilterField kind="combobox">
                <OptionCombobox
                  variant="filter"
                  label="Ação"
                  searchLabel="Buscar ação"
                  emptyText={NOTHING_FOUND}
                  countText={optionCountText}
                  className={FILTER_WIDTH}
                  allLabel="Todas"
                  value={draft.acao}
                  options={actionOptions(draft.entidade, seenActions)}
                  selectedLabel={draft.acao ? actionLabel(draft.acao) : null}
                  onChange={(acao) => update({ acao })}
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
            </>
          )}
          moreActiveCount={(filters.quem ? 1 : 0) + (filters.assistente ? 1 : 0)}
          chips={filterChips}
          filterCount={5}
          activeCount={sheetActive}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
        {filters.registro || filters.requisicao ? (
          <div className="flex flex-wrap gap-2">
            {filters.registro ? (
              <FilterChip
                removeLabel="Remover o filtro: só este registro"
                onRemove={() => {
                  change({ registro: null });
                  focusPageHeading();
                }}
              >
                Só este registro
              </FilterChip>
            ) : null}
            {filters.requisicao ? (
              <FilterChip
                removeLabel="Remover o filtro: só esta requisição"
                onRemove={() => {
                  change({ requisicao: null });
                  focusPageHeading();
                }}
              >
                Só esta requisição
              </FilterChip>
            ) : null}
          </div>
        ) : null}
      </div>
      <DataTable<ChangeRecord>
        caption="Registros de alterações"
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
            <ActionLink record={record} />
            <span className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1 text-sm text-muted-foreground">
              <ActorName actor={record} meId={meId} />
              <span aria-hidden="true">·</span>
              <DateTime value={record.occurred_at} format="seconds" />
            </span>
            <span className="text-sm">
              <RecordCell record={record} />
            </span>
          </div>
        )}
      />
    </div>
  );
}

export function ChangeRecordsPage() {
  const canRead = useCan("change_record:read");
  return canRead ? <ChangeRecordsList /> : <ForbiddenState />;
}
