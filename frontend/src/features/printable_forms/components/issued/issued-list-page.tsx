"use client";

import { ClipboardList, FileCheck2, FileText } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryStates } from "nuqs";
import { useId, useState, type ReactNode } from "react";

import { ActionsMenu } from "@/components/shared/actions-menu";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL, FilterBar, useFilterOnPaper } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { PendingButton } from "@/components/shared/pending-button";
import { PeriodFilter } from "@/components/shared/period-filter";
import { SearchInput } from "@/components/shared/search-input";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { EMPTY_VALUE, formatDateTime } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodDateParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";

import { ISSUED_PAGE_SIZE, fetchIssuedPdf, useIssuedForms } from "../../api/issued";
import { useTemplates } from "../../api/templates";
import type { IssuedFormRow, IssuedListQuery } from "../../api/types";
import { TEMPLATES_PATH, issuedHref } from "../../lib/paths";
import { TEXTS } from "../../lib/texts";
import { PDF_TEXTS, usePdfFile } from "./pdf-actions";

export const ISSUED_LIST_TEXTS = {
  title: "Formulários emitidos",
  caption: "Lista de formulários emitidos",
  count: (n: number) => (n === 1 ? "1 formulário" : `${n} formulários`),
  ownOnly: "Somente os que você emitiu.",
  searchLabel: "Buscar em nomes e textos preenchidos",
  searchPlaceholder: "Buscar por nome, contrato ou texto",
  template: "Modelo",
  templateHelper: "Mostra também os formulários emitidos com o nome antigo do modelo.",
  templateUnknown: "Modelo não encontrado",
  number: "Número da ficha",
  numberAddon: "Nº",
  numberError: "Use só números.",
  columns: { number: "Nº", kind: "Tipo", template: "Modelo", data: "Dados", issuedAt: "Emitido em", issuedBy: "Emitido por", origin: "Origem", actions: "Ações" },
  documentLink: (number: string) => `Documento ${number}`,
  formLink: (number: string) => `Ficha ${number}`,
  documentActions: (number: string) => `Ações do documento ${number}`,
  formActions: (number: string) => `Ações da ficha ${number}`,
  see: "Ver",
  duplicatedFrom: (number: string) => `Duplicado da ${number}`,
  emptyTitle: "Nenhum formulário emitido",
  emptyText: "Os documentos e as fichas que você emitir aparecem aqui, do mais novo para o mais antigo.",
  seeTemplates: "Ver modelos",
  filteredTitle: "Nada encontrado",
  filteredText: "Nenhum formulário com estes filtros. Confira o número, o período ou o texto.",
};

const filterParsers = { busca: parseAsString, modelo: parseAsString, numero: parseAsString };
const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type SheetValues = { period: PeriodValue; modelo: string | null; numero: string | null };

function KindBadge({ kind }: { kind: IssuedFormRow["kind"] }) {
  return kind === "document" ? (
    <StatusBadge variant="outline" icon={FileText} label={TEXTS.documentBadge} />
  ) : (
    <StatusBadge variant="outline" icon={ClipboardList} label={TEXTS.formBadge} />
  );
}

function RowActions({ row, phone }: { row: IssuedFormRow; phone?: boolean }) {
  const pdf = usePdfFile(() => fetchIssuedPdf(row.id), { notFoundMessage: TEXTS.documentGone });
  const document = row.kind === "document";
  return (
    <span className="inline-flex items-center gap-1">
      {phone ? null : (
        <PendingButton
          type="button"
          variant="outline"
          size="sm"
          pending={pdf.pending === "print"}
          pendingLabel={PDF_TEXTS.preparing}
          onClick={() => void pdf.print()}
          className="max-xl:hidden"
        >
          {PDF_TEXTS.reprint}
        </PendingButton>
      )}
      <ActionsMenu
        label={document ? ISSUED_LIST_TEXTS.documentActions(row.number_text) : ISSUED_LIST_TEXTS.formActions(row.number_text)}
        entries={[
          { kind: "link", label: ISSUED_LIST_TEXTS.see, href: issuedHref(row.id) },
          { kind: "action", label: PDF_TEXTS.reprint, onSelect: () => void pdf.print() },
          { kind: "action", label: PDF_TEXTS.download, onSelect: () => void pdf.download() },
        ]}
      />
      <span className="sr-only" role="status">
        {pdf.status}
      </span>
    </span>
  );
}

function NumberFilter({ value, onChange }: { value: string | null; onChange: (value: string | null) => void }) {
  const id = useId();
  const [text, setText] = useState(value ?? "");
  const [error, setError] = useState<string | null>(null);
  const [lastValue, setLastValue] = useState(value);
  useFilterOnPaper(ISSUED_LIST_TEXTS.number, value);
  if (value !== lastValue) {
    setLastValue(value);
    setText(value ?? "");
  }
  const commit = () => {
    const trimmed = text.trim();
    if (trimmed === "") {
      setError(null);
      onChange(null);
      return;
    }
    if (!/^\d+$/.test(trimmed) || Number(trimmed) < 1) {
      setError(ISSUED_LIST_TEXTS.numberError);
      return;
    }
    setError(null);
    onChange(String(Number(trimmed)));
  };
  return (
    <div className="flex flex-col gap-1">
      <Label htmlFor={id} className="sr-only">
        {ISSUED_LIST_TEXTS.number}
      </Label>
      <div className="flex items-center">
        <span id={`${id}-addon`} className="flex h-9 items-center rounded-l-md border border-r-0 px-2 text-sm text-muted-foreground max-md:h-11">
          {ISSUED_LIST_TEXTS.numberAddon}
        </span>
        <Input
          id={id}
          inputMode="numeric"
          value={text}
          aria-describedby={error ? `${id}-addon ${id}-error` : `${id}-addon`}
          aria-invalid={error ? true : undefined}
          onChange={(event) => setText(event.target.value)}
          onBlur={commit}
          onKeyDown={(event) => {
            if (event.key === "Enter") {
              event.preventDefault();
              commit();
            }
          }}
          className="w-28 rounded-l-none max-md:h-11"
        />
      </div>
      {error ? (
        <p id={`${id}-error`} className="text-sm text-destructive">
          {error}
        </p>
      ) : null}
    </div>
  );
}

function IssuedList({ ownOnly }: { ownOnly: boolean }) {
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters } = useListFilters(filterParsers);
  const periodErrorId = useId();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: "todos", allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const templates = useTemplates({});
  const number = filters.numero && /^\d+$/.test(filters.numero) ? Number(filters.numero) : undefined;
  const query: IssuedListQuery = {
    page: pagination.page,
    ...periodDateParams(period.value, today),
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.modelo ? { template_id: filters.modelo } : {}),
    ...(number ? { number } : {}),
  };
  const issued = useIssuedForms(query);

  if (isApiError(issued.error) && issued.error.status === 403) return <ForbiddenState />;

  const isFiltered = Boolean(filters.busca || filters.modelo || filters.numero) || period.value.preset !== "todos";
  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };
  const periodField = isApiError(issued.error) && issued.error.status === 422 ? issued.error.field : null;
  const periodError = periodField === "from" || periodField === "to" ? (issued.error?.message ?? undefined) : undefined;
  const templateOptions = (templates.data?.items ?? []).map((template) => ({ value: template.id, label: template.name }));
  if (filters.modelo && templates.data && !templateOptions.some((option) => option.value === filters.modelo)) {
    templateOptions.push({ value: filters.modelo, label: ISSUED_LIST_TEXTS.templateUnknown });
  }
  const total = issued.data?.total;
  const templateName = filters.modelo ? (templateOptions.find((option) => option.value === filters.modelo)?.label ?? ISSUED_LIST_TEXTS.templateUnknown) : null;
  const chips = [
    ...(filters.modelo && templates.data
      ? [{ key: "modelo", label: ISSUED_LIST_TEXTS.template, value: templateName ?? "", onRemove: () => setFilters({ modelo: null }) }]
      : []),
    ...(filters.numero ? [{ key: "numero", label: ISSUED_LIST_TEXTS.columns.number, value: filters.numero, onRemove: () => setFilters({ numero: null }) }] : []),
  ];

  const helper = createDataTableColumnHelper<IssuedFormRow>();
  const numberLink = (row: IssuedFormRow, className?: string) => (
    <TextLink href={issuedHref(row.id)} className={className}>
      <span className="sr-only">{row.kind === "document" ? "Documento" : "Ficha"}</span> {row.number_text}
    </TextLink>
  );
  const originCell = (row: IssuedFormRow): ReactNode =>
    row.duplicated_from_number_text ? (
      row.duplicated_from_id ? (
        <TextLink href={issuedHref(row.duplicated_from_id)} className="text-muted-foreground">
          {ISSUED_LIST_TEXTS.duplicatedFrom(row.duplicated_from_number_text)}
        </TextLink>
      ) : (
        <span className="text-muted-foreground">{ISSUED_LIST_TEXTS.duplicatedFrom(row.duplicated_from_number_text)}</span>
      )
    ) : null;
  const secondLine = (row: IssuedFormRow) =>
    [row.issued_by_name ?? EMPTY_VALUE, row.duplicated_from_number_text ? ISSUED_LIST_TEXTS.duplicatedFrom(row.duplicated_from_number_text) : null]
      .filter(Boolean)
      .join(" · ");

  const columns = helper.columns([
    helper.display({ id: "number", header: ISSUED_LIST_TEXTS.columns.number, meta: { className: "tabular-nums" }, cell: (info) => numberLink(info.row.original) }),
    helper.display({ id: "kind", header: ISSUED_LIST_TEXTS.columns.kind, cell: (info) => <KindBadge kind={info.row.original.kind} /> }),
    helper.display({
      id: "template",
      header: ISSUED_LIST_TEXTS.columns.template,
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col">
          <span className="wrap-anywhere">
            {info.row.original.template_name}
            <span className="text-muted-foreground">{` · v${info.row.original.template_version}`}</span>
          </span>
          <span className="text-sm text-muted-foreground xl:hidden">{secondLine(info.row.original)}</span>
        </span>
      ),
    }),
    helper.display({
      id: "data",
      header: ISSUED_LIST_TEXTS.columns.data,
      meta: { className: "max-w-64 truncate" },
      cell: (info) => {
        const label = info.row.original.record_label;
        return label ? <span title={label}>{label}</span> : EMPTY_VALUE;
      },
    }),
    helper.display({
      id: "issuedAt",
      header: ISSUED_LIST_TEXTS.columns.issuedAt,
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => formatDateTime(info.row.original.issued_at),
    }),
    helper.display({
      id: "issuedBy",
      header: ISSUED_LIST_TEXTS.columns.issuedBy,
      meta: { className: "max-xl:hidden" },
      cell: (info) => info.row.original.issued_by_name ?? EMPTY_VALUE,
    }),
    helper.display({ id: "origin", header: ISSUED_LIST_TEXTS.columns.origin, meta: { className: "max-xl:hidden" }, cell: (info) => originCell(info.row.original) }),
    helper.display({
      id: "actions",
      header: ISSUED_LIST_TEXTS.columns.actions,
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions row={info.row.original} />,
    }),
  ]);

  const empty = isFiltered ? (
    <EmptyState
      icon={FileCheck2}
      title={ISSUED_LIST_TEXTS.filteredTitle}
      description={ISSUED_LIST_TEXTS.filteredText}
      action={
        <Button type="button" variant="outline" onClick={clearAll}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  ) : (
    <EmptyState
      icon={FileCheck2}
      title={ISSUED_LIST_TEXTS.emptyTitle}
      description={ISSUED_LIST_TEXTS.emptyText}
      action={
        <Button asChild variant="outline">
          <Link href={TEMPLATES_PATH}>{ISSUED_LIST_TEXTS.seeTemplates}</Link>
        </Button>
      }
    />
  );

  const sheetValues: SheetValues = { period: period.value, modelo: filters.modelo, numero: filters.numero };

  return (
    <div className="flex min-w-0 flex-col">
      <PageHeader
        title={ISSUED_LIST_TEXTS.title}
        breadcrumb={<span className="text-sm text-muted-foreground">{TEXTS.areaGroup}</span>}
        count={total === undefined ? undefined : <span aria-live="polite">{ISSUED_LIST_TEXTS.count(total)}</span>}
        description={ownOnly ? <span className="text-sm text-muted-foreground">{ISSUED_LIST_TEXTS.ownOnly}</span> : undefined}
      />
      <div className="mb-4">
        <FilterBar<SheetValues>
          search={
            <SearchInput
              value={filters.busca ?? ""}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label={ISSUED_LIST_TEXTS.searchLabel}
              placeholder={ISSUED_LIST_TEXTS.searchPlaceholder}
            />
          }
          values={sheetValues}
          onChange={({ period: nextPeriod, ...rest }) => {
            setFilters(rest);
            if (nextPeriod !== period.value) period.setValue(nextPeriod);
          }}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="select">
                <FilterSelect
                  label={ISSUED_LIST_TEXTS.template}
                  options={templateOptions}
                  value={draft.modelo}
                  description={ISSUED_LIST_TEXTS.templateHelper}
                  onChange={(modelo) => change({ modelo })}
                />
              </FilterField>
              <FilterField kind="select">
                <NumberFilter value={draft.numero} onChange={(numero) => change({ numero })} />
              </FilterField>
              <FilterField kind="period">
                <PeriodFilter value={draft.period} allowAll error={periodError} errorField={periodField === "from" ? "from" : "to"} onChange={(next) => change({ period: next })} />
              </FilterField>
            </>
          )}
          chips={chips}
          errorId={periodError ? periodErrorId : undefined}
          filterCount={3}
          activeCount={[filters.modelo, filters.numero].filter(Boolean).length + (period.value.preset === "todos" ? 0 : 1)}
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      {periodError && !isDesktop ? (
        <p id={periodErrorId} role="alert" className="mb-4 text-sm text-destructive">
          {periodError}
        </p>
      ) : null}
      {issued.isPending && !issued.data ? (
        <LoadingState rows={8} mobileRows={5} />
      ) : (
        <DataTable<IssuedFormRow>
          caption={ISSUED_LIST_TEXTS.caption}
          columns={columns}
          data={issued.data?.items}
          total={total}
          getRowId={(row) => row.id}
          isPending={issued.isPending}
          isFetching={issued.isFetching}
          error={periodError ? null : issued.error}
          onRetry={() => void issued.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: ISSUED_PAGE_SIZE,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: [ISSUED_PAGE_SIZE],
          }}
          mobileRow={(row) => (
            <div className="flex min-w-0 flex-col gap-1">
              <div className="flex items-start justify-between gap-3">
                <span className="flex min-w-0 flex-wrap items-center gap-1">
                  {numberLink(row, "inline-flex min-h-11 items-center tabular-nums")}
                  <span className="wrap-anywhere">{`· ${row.template_name}`}</span>
                </span>
                <RowActions row={row} phone />
              </div>
              <span>
                <KindBadge kind={row.kind} />
              </span>
              <span className="text-sm text-muted-foreground tabular-nums">{`${formatDateTime(row.issued_at)} · ${row.issued_by_name ?? EMPTY_VALUE}`}</span>
              {row.record_label ? <span className="text-sm wrap-anywhere">{row.record_label}</span> : null}
              {originCell(row)}
            </div>
          )}
        />
      )}
    </div>
  );
}

export function IssuedListPage() {
  const canRead = useCan("printable_form:read");
  const canIssue = useCan("printable_form:issue");
  return canRead || canIssue ? <IssuedList ownOnly={!canRead} /> : <ForbiddenState />;
}
