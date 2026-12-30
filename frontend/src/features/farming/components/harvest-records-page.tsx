"use client";

import { SearchX, Wheat } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryStates } from "nuqs";
import { useState, type ReactNode } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Quantity } from "@/components/shared/formatted-values";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { SearchInput } from "@/components/shared/search-input";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { periodChipValue, phoneChips } from "@/lib/filter-chip-sources";
import { formatCalendarDate } from "@/lib/formatters";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodDateParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { usePartnerChipName } from "@/lib/record-chip-names";
import { useMediaQuery } from "@/lib/use-media-query";

import { useHarvestRecords, type HarvestRecord } from "../api/harvest-records";
import type { HarvestRecordListParams } from "../api/keys";
import { harvestRecordCountText } from "../lib/labels";
import { harvestRecordPath, historyPath, newHarvestRecordInHarvestPath, plantingPath } from "../lib/paths";
import {
  ALL_HARVESTS,
  PropertyFilter,
  useDefaultHarvest,
  useFieldChipName,
  usePropertyChipName,
} from "./farm-filters";
import { FieldCombobox } from "@/components/shared/field-combobox";
import {
  HARVEST_RECORD_TEXTS,
  RemoveHarvestRecordDialog,
  TicketMark,
  harvestFieldName,
  harvestSeasonName,
} from "./harvest-record-parts";

export const HARVEST_RECORDS_TEXTS = {
  title: "Colheitas",
  description:
    "As cargas colhidas em cada talhão, com o peso do ticket da cerealista. Aqui é só o registro: a colheita não muda o estoque.",
  create: "Registrar colheita",
  caption: "Lista de colheitas",
  searchLabel: "Buscar colheitas",
  searchPlaceholder: "Buscar pelo código do ticket",
  searchHelp: "Digite o código inteiro e tecle Enter.",
  allHarvests: "Todas as safras",
  emptyTitle: "Nenhuma colheita registrada",
  emptyText:
    "Registre as cargas que saíram de cada talhão, com o peso do ticket da cerealista. Assim você vê quantas sacas por hectare cada talhão produziu e quanto custou cada saca.",
  filteredTitle: "Nada encontrado",
  filteredText:
    "Nenhuma colheita corresponde aos filtros escolhidos. Confira a safra, o talhão e o código do ticket, ou limpe os filtros.",
  clear: "Limpar filtros",
  edit: "Editar",
  view: "Ver",
  seeField: "Ver o talhão na safra",
  history: "Ver histórico",
  remove: "Remover",
};

const harvestRecordFilters = {
  busca: parseAsString,
  safra: parseAsString,
  talhao: parseAsString,
  propriedade: parseAsString,
  destino: parseAsString,
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  safra: string | null;
  talhao: string | null;
  propriedade: string | null;
  destino: string | null;
};

function useHarvestRecordActions(onRemove: (record: HarvestRecord) => void) {
  const canUpdate = useCan("field_harvest:update");
  const canDelete = useCan("field_harvest:delete");
  const canSeeField = useCan("field:read");
  const canSeeHistory = useCan("change_record:read");
  return (record: HarvestRecord): MenuEntry[] => [
    {
      kind: "link",
      label: canUpdate ? HARVEST_RECORDS_TEXTS.edit : HARVEST_RECORDS_TEXTS.view,
      href: harvestRecordPath(record.id),
    },
    ...(canSeeField
      ? [{ kind: "link" as const, label: HARVEST_RECORDS_TEXTS.seeField, href: plantingPath(record.planting_id) }]
      : []),
    ...(canSeeHistory
      ? [
          {
            kind: "link" as const,
            label: HARVEST_RECORDS_TEXTS.history,
            href: historyPath("harvest_record", record.id),
          },
        ]
      : []),
    ...(canDelete
      ? [{ kind: "destructive" as const, label: HARVEST_RECORDS_TEXTS.remove, onSelect: () => onRemove(record) }]
      : []),
  ];
}

function DestinationText({ record }: { record: HarvestRecord }) {
  if (record.destination_id === null) return <span>—</span>;
  if (record.destination_name === null) {
    return <span className="text-muted-foreground">{HARVEST_RECORD_TEXTS.removedDestination}</span>;
  }
  return <span className="wrap-anywhere">{record.destination_name}</span>;
}

function FinalWeight({ record, abbr }: { record: HarvestRecord; abbr: boolean }) {
  return <Quantity value={record.final_grams} unit="kg" also="sc" abbr={abbr} className="items-end" />;
}

function HarvestRecordsList() {
  const canCreate = useCan("field_harvest:create");
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(harvestRecordFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: "todos", allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const defaultHarvest = useDefaultHarvest(today, filters.safra);
  const [removing, setRemoving] = useState<HarvestRecord | null>(null);
  const harvestId = filters.safra === ALL_HARVESTS ? null : (filters.safra ?? defaultHarvest.id);
  const range = periodDateParams(period.value, today);
  const params: HarvestRecordListParams = {
    ...pagination.apiParams,
    ...(range.from ? { harvested_from: range.from } : {}),
    ...(range.to ? { harvested_to: range.to } : {}),
    ...(harvestId ? { harvest_id: harvestId } : {}),
    ...(filters.talhao ? { field_id: filters.talhao } : {}),
    ...(filters.propriedade ? { property_id: filters.propriedade } : {}),
    ...(filters.destino ? { destination_id: filters.destino } : {}),
    ...(filters.busca ? { ticket_code: filters.busca } : {}),
  };
  const records = useHarvestRecords(params, defaultHarvest.ready);
  const actionsFor = useHarvestRecordActions(setRemoving);
  const fieldName = useFieldChipName(filters.talhao);
  const propertyName = usePropertyChipName(filters.propriedade);
  const destinationName = usePartnerChipName(filters.destino);

  if (isApiError(records.error) && records.error.status === 403) return <ForbiddenState />;

  const periodChanged = period.value.preset !== "todos";
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const createLink = canCreate ? (
    <Button asChild className="max-sm:w-full">
      <Link href={newHarvestRecordInHarvestPath(harvestId)}>{HARVEST_RECORDS_TEXTS.create}</Link>
    </Button>
  ) : null;

  const menuLabel = (record: HarvestRecord) =>
    `Ações da colheita de ${formatCalendarDate(record.harvested_on)} do ${harvestFieldName(record)}`;
  const rowActions = (record: HarvestRecord) => <ActionsMenu label={menuLabel(record)} entries={actionsFor(record)} />;

  const helper = createDataTableColumnHelper<HarvestRecord>();
  const columns = helper.columns([
    helper.display({
      id: "harvest",
      header: "Colheita",
      meta: { className: "whitespace-normal" },
      cell: (info) => {
        const record = info.row.original;
        return (
          <span className="flex flex-col">
            <TextLink href={harvestRecordPath(record.id)} className="tabular-nums">
              {formatCalendarDate(record.harvested_on)}
            </TextLink>
            {record.ticket_code ? (
              <span className="text-sm text-muted-foreground wrap-anywhere">{`ticket ${record.ticket_code}`}</span>
            ) : null}
            <TicketMark ticket={record.ticket} />
            <span className="text-sm lg:hidden">{`${harvestFieldName(record)} · ${harvestSeasonName(record)}`}</span>
          </span>
        );
      },
    }),
    helper.display({
      id: "field",
      header: "Talhão e safra",
      meta: { className: "whitespace-normal wrap-anywhere max-lg:hidden" },
      cell: (info) => {
        const record = info.row.original;
        return (
          <span className="flex flex-col">
            <span>{`${harvestFieldName(record)} · ${harvestSeasonName(record)}`}</span>
            {record.property_name ? (
              <span className="text-sm text-muted-foreground">{record.property_name}</span>
            ) : null}
          </span>
        );
      },
    }),
    helper.display({
      id: "destination",
      header: "Destino",
      meta: { className: "whitespace-normal" },
      cell: (info) => <DestinationText record={info.row.original} />,
    }),
    helper.display({
      id: "net",
      header: "Líquido",
      meta: { align: "right" },
      cell: (info) => <Quantity value={info.row.original.net_grams} unit="kg" />,
    }),
    helper.display({
      id: "final",
      header: "Final",
      meta: { align: "right" },
      cell: (info) => <FinalWeight record={info.row.original} abbr={info.row.index === 0} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => rowActions(info.row.original),
    }),
  ]);

  const total = records.data?.meta.total;
  const empty = isFiltered ? (
    <EmptyState
      icon={SearchX}
      title={HARVEST_RECORDS_TEXTS.filteredTitle}
      description={HARVEST_RECORDS_TEXTS.filteredText}
      action={
        <Button type="button" variant="outline" onClick={clearAll}>
          {HARVEST_RECORDS_TEXTS.clear}
        </Button>
      }
    />
  ) : (
    <EmptyState
      icon={Wheat}
      title={HARVEST_RECORDS_TEXTS.emptyTitle}
      description={HARVEST_RECORDS_TEXTS.emptyText}
      action={createLink}
    />
  );

  const values: FilterValues = {
    period: period.value,
    safra: filters.safra,
    talhao: filters.talhao,
    propriedade: filters.propriedade,
    destino: filters.destino,
  };
  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  const harvestControl = (value: string | null, change: (next: string | null) => void) => (
    <HarvestSelect
      variant="filter"
      label="Safra"
      allOptionLabel={HARVEST_RECORDS_TEXTS.allHarvests}
      allLabel={HARVEST_RECORDS_TEXTS.allHarvests}
      value={value === ALL_HARVESTS ? null : (value ?? defaultHarvest.id)}
      active={value !== null && value !== ALL_HARVESTS}
      onChange={(next) => change(next === null ? ALL_HARVESTS : next === defaultHarvest.id ? null : next)}
    />
  );
  const otherControls = (draft: FilterValues, change: (patch: Partial<FilterValues>) => void) => (
    <>
      <FieldCombobox variant="filter" value={draft.talhao} onChange={(talhao) => change({ talhao })} />
      <PropertyFilter value={draft.propriedade} onChange={(propriedade) => change({ propriedade })} />
      <PartnerCombobox
        variant="filter"
        label="Destino"
        typeFirst="grain_merchant"
        allLabel="Todos"
        allOptionLabel="Todos os destinos"
        value={draft.destino}
        onChange={(destino) => change({ destino })}
      />
      <PeriodFilter value={draft.period} allowAll onChange={(next) => change({ period: next })} />
    </>
  );

  const search = (
    <div className="flex flex-col gap-1">
      <SearchInput
        value={filters.busca ?? ""}
        searchOn="enter"
        describedBy="busca-ajuda"
        label={HARVEST_RECORDS_TEXTS.searchLabel}
        placeholder={HARVEST_RECORDS_TEXTS.searchPlaceholder}
        onSearch={(busca) => setFilters({ busca: busca === "" ? null : busca })}
      />
      <p id="busca-ajuda" className="text-sm text-muted-foreground">
        {HARVEST_RECORDS_TEXTS.searchHelp}
      </p>
    </div>
  );

  let filterArea: ReactNode;
  if (isDesktop) {
    filterArea = (
      <div className="flex flex-col gap-3">
        {search}
        <FilterBar<FilterValues>
          values={values}
          onChange={apply}
          renderFilters={(draft, change) => (
            <>
              {harvestControl(draft.safra, (safra) => change({ safra }))}
              {otherControls(draft, change)}
            </>
          )}
          filterCount={5}
          activeCount={activeKeys.filter((key) => key !== "busca").length + (periodChanged ? 1 : 0)}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
    );
  } else {
    filterArea = (
      <div className="flex flex-col gap-3">
        {search}
        {harvestControl(filters.safra, (safra) => setFilters({ safra }))}
        <FilterBar<FilterValues>
          values={values}
          onChange={apply}
          renderFilters={otherControls}
          chips={phoneChips([
            {
              key: "periodo",
              label: "Período",
              value: periodChanged ? periodChipValue(period.value) : null,
              onRemove: () => period.setValue({ preset: "todos", from: null, to: null }),
            },
            { key: "talhao", label: "Talhão", value: fieldName, onRemove: () => setFilters({ talhao: null }) },
            {
              key: "propriedade",
              label: "Propriedade",
              value: propertyName,
              onRemove: () => setFilters({ propriedade: null }),
            },
            { key: "destino", label: "Destino", value: destinationName, onRemove: () => setFilters({ destino: null }) },
          ])}
          filterCount={4}
          activeCount={activeKeys.filter((key) => key !== "busca" && key !== "safra").length + (periodChanged ? 1 : 0)}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      <PageHeader
        title={HARVEST_RECORDS_TEXTS.title}
        count={<span aria-live="polite">{total === undefined ? null : harvestRecordCountText(total)}</span>}
        description={HARVEST_RECORDS_TEXTS.description}
        primaryAction={createLink}
      />
      <div className="mb-4">{filterArea}</div>
      <DataTable<HarvestRecord>
        caption={HARVEST_RECORDS_TEXTS.caption}
        columns={columns}
        data={records.data?.data}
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
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <TextLink href={harvestRecordPath(record.id)} className="min-h-11 min-w-0 pt-2.5 tabular-nums">
                {[formatCalendarDate(record.harvested_on), record.ticket_code ? `ticket ${record.ticket_code}` : null]
                  .filter(Boolean)
                  .join(" · ")}
              </TextLink>
              {rowActions(record)}
            </div>
            <TicketMark ticket={record.ticket} />
            <span className="text-sm wrap-anywhere">{`${harvestFieldName(record)} · ${harvestSeasonName(record)}`}</span>
            <span className="text-sm">
              <DestinationText record={record} />
            </span>
            <span className="text-sm">
              {"Final "}
              <Quantity value={record.final_grams} unit="kg" also="sc" layout="inline" />
            </span>
            <span className="text-sm">
              {"Líquido "}
              <Quantity value={record.net_grams} unit="kg" />
            </span>
          </div>
        )}
      />
      <RemoveHarvestRecordDialog
        record={removing}
        onClose={() => setRemoving(null)}
        onRemoved={() => {
          setRemoving(null);
          void records.refetch();
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function HarvestRecordsPage() {
  const canRead = useCan("field_harvest:read");
  return canRead ? <HarvestRecordsList /> : <ForbiddenState />;
}
