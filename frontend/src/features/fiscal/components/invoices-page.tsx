"use client";

import { FileText, Paperclip, Search } from "lucide-react";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useCallback, useEffect, useId, useRef, useState } from "react";

import { AttentionButton, AttentionStrip, type AttentionLine } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { DateTime, Document, EmptyValue, Money } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group";
import { useCan } from "@/lib/account/active-company-context";
import { DOCUMENT_MESSAGES } from "@/lib/form-schemas";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { maskDocument, normalizeDocument } from "@/lib/masks";
import { periodLabel, periodRange, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import {
  INVOICE_STATUSES,
  type Invoice,
  type InvoiceIssueStatus,
  type InvoiceListParams,
} from "@/lib/records/invoices";
import { INVOICE_STATUS_BADGES } from "@/components/shared/invoice-badges";

import { useAttentionCount, useInvoices } from "../api/invoices";
import {
  INVOICE_DIRECTIONS,
  INVOICE_DIRECTION_FILTER_LABELS,
  INVOICE_KINDS,
  INVOICE_KIND_LABELS,
  INVOICE_OPERATIONS,
  OPERATION_CHIP_LABELS,
  asInvoiceOperation,
  invoiceCountText,
} from "../lib/labels";
import { counterpartyOf, invoiceHref, invoiceLinkName, isIssued } from "../lib/invoice-view";
import { isForbidden } from "../lib/page-errors";
import { hiddenChips, phoneChips } from "@/lib/filter-chip-sources";
import { InvoiceDirectionBadge, InvoiceKindBadge, InvoiceSituation, NoOperationBadge, NoteMarkBadges } from "./fiscal-badges";
import { InvoiceRowActions } from "./invoice-actions";
import { InvoicesNav } from "./fiscal-section-nav";
import { OperationText, useOperationTarget } from "./operation-link";
import { CreateLink, FilteredEmpty, ListCount } from "./page-parts";
import { RemoveInvoiceDialog } from "./remove-invoice-dialog";
import { TextLink } from "@/components/shared/text-link";

export const INVOICES_TEXTS = {
  title: "Notas",
  description:
    "As notas que você emite pelas vendas e as que recebe e anexa. Para emitir uma nota, abra a venda e use Emitir nota fiscal.",
  attach: "Anexar nota recebida",
  strip: "Notas que precisam de você",
  seeNotes: "Ver notas",
  noOperation: "Sem operação",
  caption: "Lista de notas fiscais",
  documentLabel: "CPF ou CNPJ do cliente ou fornecedor",
  documentPlaceholder: "CPF ou CNPJ",
  receivedHasNoSituation: "Só as notas emitidas têm situação.",
  emptyTitle: "Nenhuma nota ainda",
  emptyText: "As notas que você emitir pelas vendas e as que anexar aparecem aqui.",
  filteredText: "Nenhuma nota corresponde aos filtros.",
} as const;

const DOCUMENT_LENGTHS = [11, 14];

const NO_OPERATION = "none";

const invoiceFilters = {
  sentido: parseAsStringLiteral(INVOICE_DIRECTIONS),
  especie: parseAsStringLiteral(INVOICE_KINDS),
  situacao: parseAsStringLiteral(INVOICE_STATUSES),
  documento: parseAsString,
  operacao: parseAsStringLiteral([...INVOICE_OPERATIONS, NO_OPERATION]),
  operacao_id: parseAsString,
};

type FilterValues = {
  period: PeriodValue;
  sentido: string | null;
  vinculo: string | null;
  especie: string | null;
  situacao: string | null;
  documento: string | null;
};

export function rejectedLine(count: number): string {
  return count === 1
    ? "1 nota foi rejeitada pela SEFAZ e espera correção."
    : `${count} notas foram rejeitadas pela SEFAZ e esperam correção.`;
}

export function processingLine(count: number): string {
  return count === 1
    ? "1 nota ainda espera a resposta da SEFAZ."
    : `${count} notas ainda esperam a resposta da SEFAZ.`;
}

function DocumentFilter({
  value,
  onApply,
  onIncompleteChange,
  blockedApplies,
}: {
  value: string | null;
  onApply: (document: string | null) => void;
  onIncompleteChange: (incomplete: boolean) => void;
  blockedApplies: number;
}) {
  const errorId = useId();
  const inputRef = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(value ?? "");
  const [shown, setShown] = useState(value);
  const [error, setError] = useState(false);
  const [seenBlocked, setSeenBlocked] = useState(blockedApplies);

  if (blockedApplies !== seenBlocked) {
    setSeenBlocked(blockedApplies);
    setError(true);
  }

  const mountedAt = useRef(blockedApplies);
  useEffect(() => {
    if (blockedApplies !== mountedAt.current) inputRef.current?.focus();
  }, [blockedApplies]);

  const incomplete = !(text === "" || DOCUMENT_LENGTHS.includes(text.length));
  useEffect(() => {
    onIncompleteChange(incomplete);
    return () => onIncompleteChange(false);
  }, [incomplete, onIncompleteChange]);

  if (value !== shown) {
    setShown(value);
    setText(value ?? "");
    setError(false);
  }

  const complete = (document: string) => document === "" || DOCUMENT_LENGTHS.includes(document.length);

  const change = (raw: string) => {
    const document = normalizeDocument(raw);
    setText(document);
    if (complete(document)) {
      setError(false);
      if ((document || null) !== value) onApply(document || null);
    }
  };

  const check = () => setError(!complete(text));

  return (
    <div className="flex flex-col gap-1">
      <InputGroup className="max-md:h-11">
        <InputGroupAddon>
          <Search aria-hidden="true" />
        </InputGroupAddon>
        <InputGroupInput
          ref={inputRef}
          aria-label={INVOICES_TEXTS.documentLabel}
          placeholder={INVOICES_TEXTS.documentPlaceholder}
          value={maskDocument(text)}
          inputMode="text"
          autoCapitalize="characters"
          autoComplete="off"
          spellCheck={false}
          aria-invalid={error || undefined}
          aria-describedby={error ? errorId : undefined}
          onChange={(event) => change(event.target.value)}
          onBlur={check}
          onKeyDown={(event) => {
            if (event.key === "Enter") check();
          }}
          className="tabular-nums"
        />
      </InputGroup>
      {error ? <FieldErrorMessage id={errorId} message={DOCUMENT_MESSAGES.incomplete} /> : null}
    </div>
  );
}

function Counterparty({ invoice }: { invoice: Invoice }) {
  const counterparty = counterpartyOf(invoice);
  return (
    <span className="flex flex-col">
      <span>{counterparty.name}</span>
      <Document value={counterparty.document} className="text-muted-foreground" />
    </span>
  );
}

function NoteCell({ invoice }: { invoice: Invoice }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <TextLink href={invoiceHref(invoice)} aria-label={invoiceLinkName(invoice)} className="tabular-nums">
        {invoice.number}
      </TextLink>
      {invoice.series ? <span className="text-muted-foreground">{`Série ${invoice.series}`}</span> : null}
      <span className="flex flex-wrap gap-1">
        <InvoiceKindBadge kind={invoice.kind} />
        <InvoiceDirectionBadge direction={invoice.direction} />
        <NoteMarkBadges invoice={invoice} />
        {invoice.operation || invoice.direction !== "received" ? null : (
          <span className="lg:hidden">
            <NoOperationBadge />
          </span>
        )}
      </span>
      {invoice.late_remark ? <span className="text-muted-foreground whitespace-normal">{invoice.late_remark}</span> : null}
    </span>
  );
}

function useAttentionLines(status: string | null, onShow: (status: InvoiceIssueStatus) => void) {
  const rejected = useAttentionCount("rejected");
  const processing = useAttentionCount("processing");
  const lines: AttentionLine[] = [];
  const add = (key: InvoiceIssueStatus, count: number | undefined, text: (count: number) => string) => {
    if (!count || status === key) return;
    lines.push({
      id: key,
      text: text(count),
      actions: <AttentionButton onClick={() => onShow(key)}>{INVOICES_TEXTS.seeNotes}</AttentionButton>,
    });
  };
  add("rejected", rejected.data, rejectedLine);
  add("processing", processing.data, processingLine);
  return { lines, pending: rejected.isPending || processing.isPending };
}

function InvoicesList() {
  const canCreate = useCan("invoice:create");
  const pagination = usePaginationParams();
  const period = usePeriodParams({ defaultPreset: "30d", allowAll: true });
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(invoiceFilters);
  const [documentIncomplete, setDocumentIncomplete] = useState(false);
  const [blockedApplies, setBlockedApplies] = useState(0);
  const handleApplyBlocked = useCallback(() => setBlockedApplies((count) => count + 1), []);
  const operationTarget = useOperationTarget();
  const [removing, setRemoving] = useState<Invoice | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  const received = filters.sentido === "received";
  const range = periodRange(period.value, todayInBrasilia());
  const operation = asInvoiceOperation(filters.operacao);
  const chip = operation && filters.operacao_id ? OPERATION_CHIP_LABELS[operation] : null;
  const params: InvoiceListParams = {
    ...pagination.apiParams,
    ...(filters.sentido ? { direction: filters.sentido } : {}),
    ...(filters.especie ? { kind: filters.especie } : {}),
    ...(filters.situacao && !received ? { status: filters.situacao } : {}),
    ...(filters.documento ? { document: filters.documento } : {}),
    ...(filters.operacao === NO_OPERATION ? { operation: NO_OPERATION } : {}),
    ...(chip && operation && filters.operacao_id ? { operation, operation_id: filters.operacao_id } : {}),
    ...(range.start ? { from: range.start } : {}),
    ...(range.end ? { to: range.end } : {}),
  };
  const invoices = useInvoices(params);
  const attention = useAttentionLines(received ? null : filters.situacao, (status) => {
    setFilters({ situacao: status, sentido: "issued" });
    period.setValue({ preset: "todos", from: null, to: null });
  });

  if (isForbidden(invoices.error)) return <ForbiddenState />;

  const periodChanged = period.value.preset !== "30d";
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const clearAll = () => {
    clearFilters();
    period.setValue({ preset: "30d", from: null, to: null });
  };
  const filterChips = [
    ...(chip
      ? [{ key: "operacao", label: chip, onRemove: () => setFilters({ operacao: null, operacao_id: null }) }]
      : []),
    ...phoneChips([
      {
        key: "vinculo",
        label: "Vínculo",
        value: filters.operacao === NO_OPERATION ? INVOICES_TEXTS.noOperation : null,
        onRemove: () => setFilters({ operacao: null }),
      },
      {
        key: "periodo",
        label: "Período",
        value: periodChanged ? periodLabel(period.value, "Período") : null,
        onRemove: () => period.setValue({ preset: "30d", from: null, to: null }),
      },
      {
        key: "situacao",
        label: "Situação",
        value: received || !filters.situacao ? null : INVOICE_STATUS_BADGES[filters.situacao].label,
        onRemove: () => setFilters({ situacao: null }),
      },
      {
        key: "sentido",
        label: "Sentido",
        value: filters.sentido ? INVOICE_DIRECTION_FILTER_LABELS[filters.sentido] : null,
        onRemove: () => setFilters({ sentido: null, situacao: filters.situacao }),
      },
    ]),
    ...hiddenChips([
      {
        key: "especie",
        label: "Espécie",
        value: filters.especie ? INVOICE_KIND_LABELS[filters.especie] : null,
        onRemove: () => setFilters({ especie: null }),
      },
      {
        key: "documento",
        label: "Documento",
        value: filters.documento ? maskDocument(filters.documento) : null,
        onRemove: () => setFilters({ documento: null }),
      },
    ]),
  ];
  const askRemove = (invoice: Invoice) => {
    setRemoved(false);
    setRemoving(invoice);
    setConfirming(true);
  };

  const helper = createDataTableColumnHelper<Invoice>();
  const columns = helper.columns([
    helper.display({ id: "note", header: "Nota", cell: (info) => <NoteCell invoice={info.row.original} /> }),
    helper.display({
      id: "counterparty",
      header: "Cliente ou fornecedor",
      meta: { className: "whitespace-normal" },
      cell: (info) => <Counterparty invoice={info.row.original} />,
    }),
    helper.display({
      id: "date",
      header: "Data",
      meta: { align: "right" },
      cell: (info) => <DateTime value={info.row.original.issued_on} format="date" />,
    }),
    helper.display({
      id: "total",
      header: "Total",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.total} />,
    }),
    helper.display({
      id: "situation",
      header: "Situação",
      cell: (info) =>
        isIssued(info.row.original) ? <InvoiceSituation invoice={info.row.original} /> : <EmptyValue />,
    }),
    helper.display({
      id: "operation",
      header: "Vínculo",
      meta: { className: "max-lg:hidden" },
      cell: (info) => {
        const target = operationTarget(info.row.original);
        return target || info.row.original.direction !== "received" ? <OperationText target={target} /> : <NoOperationBadge />;
      },
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <InvoiceRowActions invoice={info.row.original} onRemove={() => askRemove(info.row.original)} />,
    }),
  ]);

  const total = invoices.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty description={INVOICES_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={FileText}
      title={INVOICES_TEXTS.emptyTitle}
      description={INVOICES_TEXTS.emptyText}
      action={
        canCreate ? (
          <CreateLink href="/fiscal/notas/anexar" icon={Paperclip}>
            {INVOICES_TEXTS.attach}
          </CreateLink>
        ) : null
      }
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={INVOICES_TEXTS.title}
        count={<ListCount text={total === undefined ? null : invoiceCountText(total)} />}
        description={INVOICES_TEXTS.description}
        primaryAction={
          canCreate ? (
            <CreateLink href="/fiscal/notas/anexar" icon={Paperclip}>
              {INVOICES_TEXTS.attach}
            </CreateLink>
          ) : null
        }
      />
      <InvoicesNav />
      <AttentionStrip title={INVOICES_TEXTS.strip} lines={attention.lines} className="mb-4" />
      <div className="mb-4 flex flex-col gap-3">
        <FilterBar<FilterValues>
          canApply={!documentIncomplete}
          onApplyBlocked={handleApplyBlocked}
          values={{
            period: period.value,
            sentido: filters.sentido,
            vinculo: filters.operacao === NO_OPERATION ? NO_OPERATION : null,
            especie: filters.especie,
            situacao: filters.situacao,
            documento: filters.documento,
          }}
          onChange={({ period: nextPeriod, ...values }) => {
            if (values.vinculo === NO_OPERATION) setFilters({ operacao: NO_OPERATION, operacao_id: null });
            else if (filters.operacao === NO_OPERATION) setFilters({ operacao: null });
            setFilters({
              sentido: INVOICE_DIRECTIONS.find((item) => item === values.sentido) ?? null,
              especie: INVOICE_KINDS.find((item) => item === values.especie) ?? null,
              situacao: INVOICE_STATUSES.find((item) => item === values.situacao) ?? null,
              documento: values.documento,
            });
            if (nextPeriod !== period.value) period.setValue(nextPeriod);
          }}
          renderFilters={(values, change) => (
            <>
              <FilterField kind="period">
                <PeriodFilter value={values.period} active={values.period.preset !== "30d"} onChange={(next) => change({ period: next })} allowAll />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Situação"
                  allLabel="Todas"
                  value={values.sentido === "received" ? null : values.situacao}
                  onChange={(situacao) => change({ situacao })}
                  options={INVOICE_STATUSES.map((value) => ({ value, label: INVOICE_STATUS_BADGES[value].label }))}
                  disabled={values.sentido === "received"}
                  description={values.sentido === "received" ? INVOICES_TEXTS.receivedHasNoSituation : undefined}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Sentido"
                  allLabel="Todas"
                  value={values.sentido}
                  onChange={(sentido) => change({ sentido })}
                  options={INVOICE_DIRECTIONS.map((value) => ({
                    value,
                    label: INVOICE_DIRECTION_FILTER_LABELS[value],
                  }))}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Vínculo"
                  allLabel="Todos"
                  value={values.vinculo}
                  onChange={(vinculo) => change({ vinculo })}
                  options={[{ value: NO_OPERATION, label: INVOICES_TEXTS.noOperation }]}
                />
              </FilterField>
            </>
          )}
          renderMore={(values, change) => (
            <>
              <FilterField kind="select">
                <FilterSelect
                  label="Espécie"
                  allLabel="Todas"
                  value={values.especie}
                  onChange={(especie) => change({ especie })}
                  options={INVOICE_KINDS.map((value) => ({ value, label: INVOICE_KIND_LABELS[value] }))}
                />
              </FilterField>
              <FilterField kind="combobox">
                <DocumentFilter
                  value={values.documento}
                  onApply={(documento) => change({ documento })}
                  onIncompleteChange={setDocumentIncomplete}
                  blockedApplies={blockedApplies}
                />
              </FilterField>
            </>
          )}
          moreActiveCount={(filters.especie ? 1 : 0) + (filters.documento ? 1 : 0)}
          chips={filterChips}
          filterCount={6}
          activeCount={
            [filters.sentido, filters.especie, received ? null : filters.situacao, filters.documento].filter(Boolean)
              .length +
            (periodChanged ? 1 : 0) +
            (filters.operacao === NO_OPERATION ? 1 : 0)
          }
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      <DataTable<Invoice>
        caption={INVOICES_TEXTS.caption}
        columns={columns}
        data={attention.pending ? undefined : invoices.data?.data}
        total={total}
        getRowId={(invoice) => invoice.id}
        isPending={invoices.isPending || attention.pending}
        isFetching={invoices.isFetching}
        error={invoices.error}
        onRetry={() => void invoices.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(invoice) => {
          const counterparty = counterpartyOf(invoice);
          return (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1 text-sm">
                <TextLink href={invoiceHref(invoice)} className="self-start">
                  {invoice.series ? `Nota ${invoice.number} · série ${invoice.series}` : `Nota ${invoice.number}`}
                </TextLink>
                <span>{counterparty.name}</span>
                <span className="text-muted-foreground">
                  <DateTime value={invoice.issued_on} format="date" /> · <Money value={invoice.total} />
                </span>
                <span className="flex flex-wrap gap-1">
                  <InvoiceKindBadge kind={invoice.kind} />
                  <InvoiceDirectionBadge direction={invoice.direction} />
                  <NoteMarkBadges invoice={invoice} />
                  {invoice.direction === "received" && !invoice.operation ? <NoOperationBadge /> : null}
                </span>
                {isIssued(invoice) ? <InvoiceSituation invoice={invoice} /> : null}
                {invoice.late_remark ? <span className="text-muted-foreground">{invoice.late_remark}</span> : null}
              </div>
              <InvoiceRowActions invoice={invoice} onRemove={() => askRemove(invoice)} />
            </div>
          );
        }}
      />
      <RemoveInvoiceDialog
        invoice={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onRefresh={() => void invoices.refetch()}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function InvoicesPage() {
  const canRead = useCan("invoice:read");
  return canRead ? <InvoicesList /> : <ForbiddenState />;
}
