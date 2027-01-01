"use client";

import { ArrowLeftRight, Download, Undo2 } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { saveBlob } from "@/lib/files";
import { formatDate } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { periodDateParams, periodLabel, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";

import { fetchEncontrosCsv, useEncontroAuthors, useEncontros, type EncontroRow } from "../api/encontros";
import type { EncontroListParams } from "../api/keys";
import { ENCONTRO_PAGE_TEXTS as TEXTS } from "../lib/encontro-texts";
import { usePartnerChipName } from "../lib/filter-names";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { memberName } from "../lib/not-charged-texts";
import { isForbidden } from "../lib/page-errors";
import { partnerPath, titleHref } from "../lib/paths";
import { shortText } from "../lib/text-limits";

export const ENCONTRO_CSV_ROWS = 10_000;

const STATUSES = ["live", "reversed"] as const;
const AUTHORS = ["same", "different", "unknown", "system", "integration"] as const;

const encontroFilters = {
  parceiro: parseAsString,
  registrou: parseAsString,
  lancou: parseAsString,
  autor: parseAsStringLiteral(AUTHORS),
  situacao: parseAsStringLiteral(STATUSES),
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  parceiro: string | null;
  registrou: string | null;
  lancou: string | null;
  autor: (typeof AUTHORS)[number] | null;
  situacao: (typeof STATUSES)[number] | null;
};

const STATUS_OPTIONS = STATUSES.map((value) => ({ value, label: TEXTS.statuses[value] }));
const AUTHOR_OPTIONS = AUTHORS.map((value) => ({ value, label: TEXTS.authorKinds[value] }));

function payableAuthor(row: EncontroRow): string {
  if (row.payable_created_by_kind === "unknown") return TEXTS.unknownAuthor;
  if (row.payable_created_by_kind === "system") return TEXTS.system;
  if (row.payable_created_by_kind === "integration") return TEXTS.integration;
  return memberName(row.payable_created_by_name);
}

function Partner({ row }: { row: EncontroRow }) {
  const canRead = useCan("partner:read");
  if (row.partner_name === null) return <>{canRead ? REMOVED_PARTNER_LABEL : TEXTS.hiddenPartner}</>;
  return canRead && row.partner_id ? (
    <TextLink href={partnerPath(row.partner_id)} className="wrap-anywhere">
      {row.partner_name}
    </TextLink>
  ) : (
    <span className="wrap-anywhere">{row.partner_name}</span>
  );
}

function Accounts({ row }: { row: EncontroRow }) {
  return (
    <span className="flex flex-col items-start gap-0.5 text-sm">
      {(["payable", "receivable"] as const).map((kind) => (
        <TextLink
          key={kind}
          href={titleHref(row[kind].title_id, kind)}
          className="flex min-h-6 items-center wrap-anywhere max-md:min-h-11"
        >
          {TEXTS.account(kind, shortText(row[kind].description), row[kind].installment_number)}
        </TextLink>
      ))}
      {row.reason ? <span className="text-muted-foreground wrap-anywhere">{TEXTS.reason(row.reason)}</span> : null}
    </span>
  );
}

function Authors({ row }: { row: EncontroRow }) {
  return (
    <span className="flex flex-col items-start gap-0.5 text-sm">
      <span>{TEXTS.recordedBy(memberName(row.created_by_name))}</span>
      <span className="text-muted-foreground">{TEXTS.enteredBy(payableAuthor(row))}</span>
    </span>
  );
}

function Status({ row }: { row: EncontroRow }) {
  if (!row.reversed) return <span className="text-sm">{TEXTS.statuses.live}</span>;
  return (
    <span className="flex flex-col items-start gap-1">
      <StatusBadge variant="secondary" icon={Undo2} label={TEXTS.reversedBadge} />
      <span className="text-sm text-muted-foreground wrap-anywhere">
        {TEXTS.reversedLine(memberName(row.reversed.by_name), formatDate(row.reversed.at), row.reversed.reason)}
      </span>
    </span>
  );
}

function EncontroList() {
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(encontroFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: "todos", allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const filterParams: EncontroListParams = {
    purpose: "encontro",
    ...periodDateParams(period.value, today),
    ...(filters.parceiro ? { partner_id: filters.parceiro } : {}),
    ...(filters.registrou ? { created_by: filters.registrou } : {}),
    ...(filters.lancou ? { payable_created_by: filters.lancou } : {}),
    ...(filters.autor ? { payable_author: filters.autor } : {}),
    ...(filters.situacao ? { status: filters.situacao } : {}),
  };
  const encontros = useEncontros({ ...pagination.apiParams, ...filterParams });
  const error = usePageError(encontros);
  const authors = useEncontroAuthors();
  const partnerName = usePartnerChipName(filters.parceiro);
  const [downloading, setDownloading] = useState(false);

  if (isForbidden(error)) return <ForbiddenState />;

  const periodChanged = period.value.preset !== "todos";
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const total = encontros.data?.meta.total;
  const authorOptions = (authors.data ?? []).map((author) => ({ value: author.id, label: author.name }));

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const download = async () => {
    setDownloading(true);
    try {
      saveBlob(await fetchEncontrosCsv(filterParams), "encontros.csv");
    } catch {
      notify.error(TEXTS.csvError);
    } finally {
      setDownloading(false);
    }
  };

  const chip = (key: keyof typeof encontroFilters, label: string, value: string | null | undefined): FilterChip[] =>
    filters[key] ? [{ key, label, value: value ?? "", show: "phone", onRemove: () => setFilters({ [key]: null }) }] : [];
  const nameOf = (id: string | null) => authorOptions.find((option) => option.value === id)?.label;

  const chips: FilterChip[] = [
    ...chip("situacao", TEXTS.status, filters.situacao && TEXTS.statuses[filters.situacao]),
    ...chip("parceiro", TEXTS.partner, partnerName),
    ...chip("registrou", TEXTS.recorder, nameOf(filters.registrou)),
    ...chip("lancou", TEXTS.payableCreator, nameOf(filters.lancou)),
    ...chip("autor", TEXTS.authorKind, filters.autor && TEXTS.authorKinds[filters.autor]),
    ...(periodChanged
      ? [
          {
            key: "periodo",
            label: "Período",
            value: periodLabel(period.value, "Período"),
            show: "phone" as const,
            onRemove: () => period.setValue({ preset: "todos", from: null, to: null }),
          },
        ]
      : []),
  ];

  const helper = createDataTableColumnHelper<EncontroRow>();
  const columns = helper.columns([
    helper.display({
      id: "when",
      header: "Data · Parceiro",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-0.5">
          <DateTime value={info.row.original.settled_on} format="date" />
          <Partner row={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "accounts",
      header: "Contas",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => <Accounts row={info.row.original} />,
    }),
    helper.display({
      id: "amount",
      header: "Valor",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.amount} />,
    }),
    helper.display({
      id: "authors",
      header: "Quem fez",
      meta: { className: "whitespace-normal max-lg:hidden" },
      cell: (info) => <Authors row={info.row.original} />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      meta: { className: "whitespace-normal" },
      cell: (info) => <Status row={info.row.original} />,
    }),
  ]);

  const values: FilterValues = { period: period.value, ...filters };
  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  return (
    <div className="flex flex-col">
      <PageHeader
        title={TEXTS.title}
        count={<ListCount text={total === undefined ? null : TEXTS.count(total)} />}
        description={TEXTS.description}
      />
      <div className="mb-4 flex flex-col gap-3">
        <FilterBar<FilterValues>
          values={values}
          onChange={apply}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="period">
                <PeriodFilter value={draft.period} allowAll onChange={(next) => change({ period: next })} />
              </FilterField>
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label={TEXTS.partner}
                  allOptionLabel={TEXTS.allPartners}
                  value={draft.parceiro}
                  onChange={(parceiro) => change({ parceiro })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label={TEXTS.recorder}
                  allLabel="Todos"
                  options={authorOptions}
                  value={draft.registrou}
                  onChange={(registrou) => change({ registrou })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label={TEXTS.payableCreator}
                  allLabel="Todos"
                  options={authorOptions}
                  value={draft.lancou}
                  onChange={(lancou) => change({ lancou })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label={TEXTS.authorKind}
                  allLabel="Todos"
                  options={AUTHOR_OPTIONS}
                  value={draft.autor}
                  onChange={(next) => change({ autor: AUTHORS.find((each) => each === next) ?? null })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label={TEXTS.status}
                  allLabel="Todas"
                  options={STATUS_OPTIONS}
                  value={draft.situacao}
                  onChange={(next) => change({ situacao: STATUSES.find((each) => each === next) ?? null })}
                />
              </FilterField>
            </>
          )}
          chips={chips}
          filterCount={6}
          activeCount={activeKeys.length + (periodChanged ? 1 : 0)}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
        <div className="flex flex-col gap-1">
          <Button
            type="button"
            variant="outline"
            className="self-start max-sm:w-full"
            disabled={downloading || !total}
            onClick={() => void download()}
          >
            <Download aria-hidden="true" data-icon="inline-start" />
            {downloading ? TEXTS.csvPending : TEXTS.csv}
          </Button>
          {total !== undefined && total > ENCONTRO_CSV_ROWS ? (
            <p role="status" className="text-sm text-muted-foreground">
              {TEXTS.csvCut}
            </p>
          ) : null}
        </div>
      </div>
      <DataTable<EncontroRow>
        caption={TEXTS.caption}
        columns={columns}
        data={encontros.data?.data}
        total={total}
        getRowId={(row) => row.offset_id}
        isPending={encontros.isPending}
        isFetching={encontros.isFetching}
        error={encontros.error}
        onRetry={() => void encontros.refetch()}
        empty={
          isFiltered ? (
            <FilteredEmpty description={TEXTS.filteredText} onClear={clearAll} />
          ) : (
            <EmptyState icon={ArrowLeftRight} title={TEXTS.noneTitle} description={TEXTS.noneText} />
          )
        }
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(row) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-2">
              <span className="min-w-0">
                <Partner row={row} />
              </span>
              <span className="tabular-nums">
                <Money value={row.amount} />
              </span>
            </div>
            <span className="text-sm">
              <DateTime value={row.settled_on} format="date" />
            </span>
            <Accounts row={row} />
            <Authors row={row} />
            <Status row={row} />
          </div>
        )}
      />
    </div>
  );
}

export function EncontrosPage() {
  const readsSettlements = useCan("settlement:read");
  const readsTitles = useCan("title:read");
  return readsSettlements && readsTitles ? <EncontroList /> : <ForbiddenState />;
}
