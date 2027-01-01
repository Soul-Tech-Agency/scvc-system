"use client";

import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { CheckCircle2, ClipboardList, Package, Plus, Settings } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryStates } from "nuqs";
import { useState, type ReactNode } from "react";

import { AttentionButton, AttentionStrip, type AttentionLine } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL, FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { EmptyValue, Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { PurchaseTabs } from "@/components/shared/purchase-tabs";
import { SearchInput } from "@/components/shared/search-input";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import { periodChipValue, phoneChips } from "@/lib/filter-chip-sources";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";
import { periodDateParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { useProductChipName } from "@/lib/record-chip-names";

import { procurementKeys, type PurchaseRequestListParams } from "../api/keys";
import {
  PURCHASE_REQUESTS_PAGE_SIZE,
  fetchPersonNames,
  usePurchaseRequestCount,
  usePurchaseRequests,
  useProcurementSettings,
  type ProcurementSettings,
  type PurchaseRequestListItem,
} from "../api/purchase-requests";
import {
  APPROVAL_STATUSES,
  OPEN_STATUSES,
  STATUS_LABELS,
  choiceSource,
  isRequestStatus,
  quantityText,
  requestCountText,
  storeCountText,
  type RequestStatus,
} from "../lib/labels";
import { NEW_REQUEST_PATH, SETTINGS_PATH, editRequestHref, historyHref, requestHref, taskText } from "../lib/paths";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { freePurchase, rulesFor } from "../lib/approval";
import { boughtText, expenseState, launchHref, launchKind } from "../lib/expense";
import type { RenderCategory } from "./bill-fields";
import { ExpenseBadge, RequestStatusBadge, useSeesExpense } from "./request-badges";
import { useExpenseRights } from "./request-expense";
import { RowDialogs, type OpenedRowAction, type RowAction } from "./row-dialogs";
import { TextLink } from "@/components/shared/text-link";

export const REQUESTS_TEXTS = {
  title: "Pedidos de compra",
  description: "O que a companhia precisa comprar: quem pediu, o que cada loja cotou e onde foi comprado.",
  caption: "Lista de pedidos de compra",
  create: "Novo pedido",
  settings: "Configurações",
  stripTitle: "Pedidos que precisam de você",
  seeRequests: "Ver pedidos",
  noneTitle: "Nenhum pedido de compra ainda",
  noneText:
    "Aqui ficam os pedidos de quem precisa de algo para a lavoura, a oficina ou o escritório, o que cada loja cotou e onde foi comprado.",
  openEmptyTitle: "Nenhum pedido em andamento",
  openEmptyText: "Todos os pedidos foram comprados ou cancelados. Veja-os em “Situação: Todas”.",
  seeAll: "Ver todos",
  filteredText:
    "Nenhum pedido corresponde à busca e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
};

const DEFAULT_SITUATION = "em-andamento";
const ALL_SITUATIONS = "todas";
const PENDING_EXPENSE = "falta-lancar";

const requestFilters = {
  busca: parseAsString,
  situacao: parseAsString,
  solicitante: parseAsString,
  produto: parseAsString,
};
const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type SheetValues = { period: PeriodValue; situacao: string | null; solicitante: string | null; produto: string | null };

export function awaitingLine(count: number): string {
  return count === 1 ? "1 pedido espera a sua aprovação." : `${count} pedidos esperam a sua aprovação.`;
}

export function approvedLine(count: number): string {
  return count === 1 ? "1 pedido aprovado espera a compra." : `${count} pedidos aprovados esperam a compra.`;
}

export function rejectedLine(count: number): string {
  return count === 1
    ? "1 pedido não foi aprovado e espera outra loja."
    : `${count} pedidos não foram aprovados e esperam outra loja.`;
}

export function pendingExpenseLine(count: number): string {
  return count === 1
    ? "Falta lançar a despesa de 1 pedido comprado."
    : `Falta lançar a despesa de ${count} pedidos comprados.`;
}

export function statusParam(situation: string | null): string | undefined {
  if (situation === null || situation === DEFAULT_SITUATION) return OPEN_STATUSES.join(",");
  if (situation === ALL_SITUATIONS || situation === PENDING_EXPENSE) return undefined;
  return isRequestStatus(situation) ? situation : OPEN_STATUSES.join(",");
}

function ValueCell({ row, align = "end" }: { row: PurchaseRequestListItem; align?: "start" | "end" }) {
  const alignment = align === "end" ? "items-end" : "items-start";
  if (row.status === "canceled") return <EmptyValue />;
  if (row.choice) {
    return (
      <span className={`flex flex-col ${alignment}`}>
        <Money value={row.choice.amount} />
        <span className="text-sm text-muted-foreground wrap-anywhere">{choiceSource(row.choice)}</span>
      </span>
    );
  }
  if (row.lowest_total !== null && (row.quotes_count ?? 0) > 0) {
    return (
      <span className={`flex flex-col ${alignment}`}>
        <span className="text-muted-foreground tabular-nums">{`a partir de ${formatMoney(row.lowest_total)}`}</span>
        <span className="text-sm text-muted-foreground">{storeCountText(row.quotes_count ?? 0)}</span>
      </span>
    );
  }
  return <EmptyValue />;
}

function ExpenseCell({ row }: { row: PurchaseRequestListItem }) {
  const text = expenseState(row);
  if (!text) return <EmptyValue />;
  return <span className={row.expense?.recorded ? undefined : "text-muted-foreground"}>{text}</span>;
}

function moneyLine(row: PurchaseRequestListItem): string | null {
  if (row.status === "canceled") return null;
  if (row.choice) {
    return [row.expense?.recorded ? expenseState(row) : null, boughtText(row)].filter(Boolean).join(" · ");
  }
  if (row.lowest_total !== null && (row.quotes_count ?? 0) > 0) {
    return `a partir de ${formatMoney(row.lowest_total)} · ${storeCountText(row.quotes_count ?? 0)}`;
  }
  return null;
}

function ItemCell({ row }: { row: PurchaseRequestListItem }) {
  return (
    <span className="flex flex-col">
      <span className="flex items-center gap-1 wrap-anywhere">
        {row.item}
        {row.product_id ? (
          <>
            <Package aria-hidden="true" className="size-3.5 shrink-0 text-muted-foreground" />
            <span className="sr-only">Produto do estoque</span>
          </>
        ) : null}
      </span>
      <span className="text-sm text-muted-foreground">{quantityText(row)}</span>
      {row.task ? <span className="text-sm text-muted-foreground">{taskText(row.task)}</span> : null}
    </span>
  );
}

function useRowEntries(settings: ProcurementSettings | undefined) {
  const expenseRights = useExpenseRights();
  const can = {
    quoteCreate: useCan("quote:create"),
    quoteUpdate: useCan("quote:update"),
    approve: useCan("purchase_approval:create"),
    edit: useCan("purchase_request:update"),
    history: useCan("change_record:read"),
    cancel: useCan("purchase_request:delete"),
  };
  return (row: PurchaseRequestListItem, act: (action: RowAction) => void): MenuEntry[] => {
    const status = row.status;
    const noQuote = (row.quotes_count ?? 0) === 0;
    const entries: MenuEntry[] = [{ kind: "link", label: "Ver pedido", href: requestHref(row.id) }];
    if (can.quoteCreate && ["waiting", "quoting", "rejected"].includes(status)) {
      entries.push({ kind: "action", label: "Adicionar cotação", onSelect: () => act({ id: row.id, kind: "quote" }) });
    }
    if (can.quoteUpdate && settings && ["waiting", "rejected"].includes(status) && noQuote) {
      const purchase = freePurchase(rulesFor(settings, row));
      entries.push({
        kind: "action",
        label: purchase.label,
        onSelect: () => act({ id: row.id, kind: "buy-free", purchase }),
      });
    }
    if (can.approve && status === "awaiting_approval") {
      entries.push({ kind: "action", label: "Aprovar", onSelect: () => act({ id: row.id, kind: "approve" }) });
      entries.push({ kind: "action", label: "Não aprovar", onSelect: () => act({ id: row.id, kind: "reject" }) });
    }
    const launch = launchKind(row, expenseRights);
    if (launch) entries.push({ kind: "link", label: "Lançar despesa", href: launchHref(launch, row.id) });
    if (can.edit && status !== "canceled") {
      entries.push({ kind: "link", label: "Editar", href: editRequestHref(row.id) });
    }
    if (can.history) entries.push({ kind: "link", label: "Ver histórico", href: historyHref(row.id) });
    if (can.cancel && status !== "bought" && status !== "canceled") {
      entries.push({ kind: "destructive", label: "Cancelar pedido", onSelect: () => act({ id: row.id, kind: "cancel" }) });
    }
    return entries;
  };
}

function PersonFilter({ value, onChange, me }: { value: string | null; onChange: (value: string | null) => void; me: string | null }) {
  const [term, setTerm] = useState("");
  const names = useQuery({
    queryKey: procurementKeys.personNames(term),
    queryFn: ({ signal }) => fetchPersonNames(term, signal),
    placeholderData: keepPreviousData,
  });
  const options = [
    ...(me && term === "" ? [{ value: me, label: `Meus pedidos (${me})` }] : []),
    ...(names.data ?? []).filter((name) => name !== me || term !== "").map((name) => ({ value: name, label: name })),
  ];
  return (
    <OptionCombobox
      variant="filter"
      label="Solicitado por"
      allLabel="Todos"
      value={value}
      onChange={onChange}
      options={options}
      onSearch={(next) => setTerm(next.trim())}
      selectedLabel={value}
      searchLabel="Buscar quem pediu"
      emptyText="Nenhum nome encontrado."
      countText={(count) => (count === 1 ? "1 nome" : `${count} nomes`)}
      isLoading={names.isPending || names.isPlaceholderData}
      isError={names.isError}
      onRetry={() => void names.refetch()}
    />
  );
}

function RequestsList({
  renderCategory,
  receiptsActive,
}: {
  renderCategory: RenderCategory | undefined;
  receiptsActive: boolean;
}) {
  const canCreate = useCan("purchase_request:create");
  const canSeePrices = useCan("quote:read");
  const canProduct = useCan("product:read");
  const canApprove = useCan("purchase_approval:create");
  const canBuy = useCan("quote:update");
  const me = useMe().data?.name ?? null;
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters } = useListFilters(requestFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: "todos", allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const settings = useProcurementSettings();
  const entriesFor = useRowEntries(settings.data);
  const [action, setAction] = useState<OpenedRowAction | null>(null);

  const situation = filters.situacao ?? DEFAULT_SITUATION;
  const params: PurchaseRequestListParams = {
    page: pagination.page,
    per_page: PURCHASE_REQUESTS_PAGE_SIZE,
    ...periodDateParams(period.value, today),
    ...(statusParam(situation) ? { status: statusParam(situation) } : {}),
    ...(situation === PENDING_EXPENSE ? { pending_expense: true } : {}),
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.solicitante ? { requested_by: filters.solicitante } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
  };
  const requests = usePurchaseRequests(params);
  const requestsError = usePageError(requests);
  const productName = useProductChipName(filters.produto);
  const awaiting = usePurchaseRequestCount({ status: "awaiting_approval" }, canApprove);
  const approved = usePurchaseRequestCount({ status: "approved" }, canBuy);
  const rejected = usePurchaseRequestCount({ status: "rejected" }, canBuy);
  const seesExpense = useSeesExpense();
  const rights = useExpenseRights();
  const canLaunch = rights.title || rights.input_purchase;
  const pending = usePurchaseRequestCount({ pending_expense: true }, canLaunch);

  const isDefault =
    situation === DEFAULT_SITUATION &&
    !filters.busca &&
    !filters.solicitante &&
    !filters.produto &&
    period.value.preset === "todos";
  const total = requests.data?.meta.total;
  const anyRequest = usePurchaseRequestCount({}, isDefault && total === 0);

  if (isApiError(requestsError) && requestsError.status === 403) return <ForbiddenState />;

  const isFiltered = !isDefault;
  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };
  const showSituation = (value: string) => {
    setFilters({ situacao: value });
    void setPeriodKeys({ periodo: "todos", de: null, ate: null });
  };

  const lines: AttentionLine[] = [];
  const addLine = (id: RequestStatus | typeof PENDING_EXPENSE, count: number | undefined, text: (count: number) => string) => {
    if (count && count > 0 && situation !== id) {
      lines.push({
        id,
        text: text(count),
        actions: <AttentionButton onClick={() => showSituation(id)}>{REQUESTS_TEXTS.seeRequests}</AttentionButton>,
      });
    }
  };
  if (canApprove) addLine("awaiting_approval", awaiting.count, awaitingLine);
  if (canBuy) addLine("approved", approved.count, approvedLine);
  if (canBuy) addLine("rejected", rejected.count, rejectedLine);
  if (canLaunch) addLine(PENDING_EXPENSE, pending.count, pendingExpenseLine);
  const stripReady = [canApprove ? awaiting : null, canBuy ? approved : null, canBuy ? rejected : null, canLaunch ? pending : null].every(
    (count) => count === null || !count.isPending || count.isError,
  );

  const listedStatuses = Object.keys(STATUS_LABELS).filter(
    (status) =>
      !APPROVAL_STATUSES.includes(status as RequestStatus) || settings.data?.approval_required === true || situation === status,
  ) as RequestStatus[];
  const situationOptions = [
    { value: ALL_SITUATIONS, label: "Todas" },
    ...(seesExpense ? [{ value: PENDING_EXPENSE, label: "Falta lançar" }] : []),
    ...listedStatuses.map((status) => ({ value: status, label: STATUS_LABELS[status] })),
  ];

  const createButton = (variant: "default" | "outline" = "default") =>
    canCreate ? (
      <Button asChild variant={variant} className="max-sm:w-full">
        <Link href={NEW_REQUEST_PATH}>
          <Plus aria-hidden="true" data-icon="inline-start" />
          {REQUESTS_TEXTS.create}
        </Link>
      </Button>
    ) : null;

  const menuLabel = (row: PurchaseRequestListItem) => `Ações do pedido ${row.number}`;
  const menu = (row: PurchaseRequestListItem) => (
    <ActionsMenu label={menuLabel(row)} entries={entriesFor(row, (next) => setAction({ ...next, seq: Date.now() }))} />
  );
  const numberLink = (row: PurchaseRequestListItem, className?: string) => (
    <TextLink href={requestHref(row.id)} className={className}>
      <span className="sr-only">Pedido</span> {row.number}
    </TextLink>
  );

  const helper = createDataTableColumnHelper<PurchaseRequestListItem>();
  const columns = helper.columns([
    helper.display({
      id: "number",
      header: "Pedido",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col">
          {numberLink(info.row.original, "tabular-nums")}
          <span className="text-sm text-muted-foreground wrap-anywhere">
            {`${formatCalendarDate(info.row.original.requested_on)} · ${info.row.original.requested_by}`}
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "item",
      header: "Item",
      meta: { className: "whitespace-normal" },
      cell: (info) => <ItemCell row={info.row.original} />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => (
        <span className="flex flex-wrap gap-1">
          <RequestStatusBadge status={info.row.original.status} />
          <ExpenseBadge request={info.row.original} />
        </span>
      ),
    }),
    ...(canSeePrices
      ? [
          helper.display({
            id: "value",
            header: "Valor",
            meta: { align: "right", className: "whitespace-normal tabular-nums" },
            cell: (info) => (
              <span className="flex flex-col items-end gap-1">
                <ValueCell row={info.row.original} />
                {info.row.original.expense ? (
                  <span className="text-sm lg:hidden">
                    <ExpenseCell row={info.row.original} />
                  </span>
                ) : null}
              </span>
            ),
          }),
          helper.display({
            id: "expense",
            header: "Despesa",
            meta: { align: "right", className: "whitespace-normal tabular-nums max-lg:hidden" },
            cell: (info) => <ExpenseCell row={info.row.original} />,
          }),
        ]
      : []),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => menu(info.row.original),
    }),
  ]);

  let empty: ReactNode;
  if (isDefault && anyRequest.count === 0) {
    empty = (
      <EmptyState icon={ClipboardList} title={REQUESTS_TEXTS.noneTitle} description={REQUESTS_TEXTS.noneText} action={createButton()} />
    );
  } else if (isDefault) {
    empty = (
      <EmptyState
        icon={ClipboardList}
        title={REQUESTS_TEXTS.openEmptyTitle}
        description={REQUESTS_TEXTS.openEmptyText}
        action={
          <div className="flex flex-wrap justify-center gap-2">
            <Button type="button" variant="outline" onClick={() => setFilters({ situacao: ALL_SITUATIONS })}>
              {REQUESTS_TEXTS.seeAll}
            </Button>
            {createButton()}
          </div>
        }
      />
    );
  } else if (situation === PENDING_EXPENSE) {
    empty = (
      <EmptyState
        icon={CheckCircle2}
        title="Nenhuma despesa para lançar"
        description="Todo pedido comprado já tem a despesa lançada no financeiro."
        action={
          <Button type="button" variant="outline" onClick={() => setFilters({ situacao: ALL_SITUATIONS })}>
            {REQUESTS_TEXTS.seeAll}
          </Button>
        }
      />
    );
  } else {
    empty = (
      <EmptyState
        icon={ClipboardList}
        title="Nada encontrado"
        description={REQUESTS_TEXTS.filteredText}
        action={
          <Button type="button" variant="outline" onClick={clearAll}>
            {CLEAR_FILTERS_LABEL}
          </Button>
        }
      />
    );
  }

  const sheetValues: SheetValues = { period: period.value, situacao: filters.situacao, solicitante: filters.solicitante, produto: filters.produto };
  const loading = !stripReady || (requests.isPending && !requests.data) || (isDefault && total === 0 && anyRequest.isPending);

  return (
    <div className="flex min-w-0 flex-col">
      <PageHeader
        title={REQUESTS_TEXTS.title}
        count={total === undefined ? undefined : <span aria-live="polite">{requestCountText(total)}</span>}
        description={REQUESTS_TEXTS.description}
        links={[{ label: REQUESTS_TEXTS.settings, href: SETTINGS_PATH, icon: Settings }]}
        primaryAction={createButton()}
      />
      <PurchaseTabs />
      <AttentionStrip title={REQUESTS_TEXTS.stripTitle} lines={stripReady ? lines : []} className="mb-4" />
      <div className="mb-4">
        <FilterBar<SheetValues>
          search={
            <SearchInput
              value={filters.busca ?? ""}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar pedidos"
              placeholder="Buscar por item ou número (12/2026)"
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
                  label="Situação"
                  allLabel="Em andamento"
                  options={situationOptions}
                  value={draft.situacao === null || draft.situacao === DEFAULT_SITUATION ? null : draft.situacao}
                  onChange={(situacao) => change({ situacao })}
                />
              </FilterField>
              <FilterField kind="period">
                <PeriodFilter value={draft.period} allowAll onChange={(next) => change({ period: next })} />
              </FilterField>
              <FilterField kind="combobox">
                <PersonFilter value={draft.solicitante} onChange={(solicitante) => change({ solicitante })} me={me} />
              </FilterField>
              {canProduct ? (
                <FilterField kind="combobox">
                  <ProductCombobox
                    variant="filter"
                    label="Produto"
                    allLabel="Todos"
                    allOptionLabel="Todos os produtos"
                    value={draft.produto}
                    onChange={(produto) => change({ produto })}
                  />
                </FilterField>
              ) : (
                <p className="text-sm text-muted-foreground">{PRODUCTS_NO_PERMISSION}</p>
              )}
            </>
          )}
          chips={phoneChips([
            {
              key: "situacao",
              label: "Situação",
              value:
                situation === DEFAULT_SITUATION
                  ? null
                  : (situationOptions.find((option) => option.value === situation)?.label ?? null),
              onRemove: () => setFilters({ situacao: null }),
            },
            {
              key: "periodo",
              label: "Período",
              value: period.value.preset === "todos" ? null : periodChipValue(period.value),
              onRemove: () => period.setValue({ preset: "todos", from: null, to: null }),
            },
            {
              key: "solicitante",
              label: "Solicitado por",
              value: filters.solicitante || null,
              onRemove: () => setFilters({ solicitante: null }),
            },
            { key: "produto", label: "Produto", value: productName, onRemove: () => setFilters({ produto: null }) },
          ])}
          filterCount={4}
          activeCount={
            [filters.solicitante, filters.produto].filter(Boolean).length +
            (situation === DEFAULT_SITUATION ? 0 : 1) +
            (period.value.preset === "todos" ? 0 : 1)
          }
          isFiltered={isFiltered}
          onClear={clearAll}
        />
      </div>
      {loading ? (
        <LoadingState rows={8} mobileRows={5} />
      ) : (
        <DataTable<PurchaseRequestListItem>
          caption={REQUESTS_TEXTS.caption}
          columns={columns}
          data={requests.data?.data}
          total={total}
          getRowId={(row) => row.id}
          isPending={requests.isPending}
          isFetching={requests.isFetching}
          error={requests.error}
          onRetry={() => void requests.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: PURCHASE_REQUESTS_PAGE_SIZE,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: [PURCHASE_REQUESTS_PAGE_SIZE],
          }}
          mobileRow={(row) => {
            const money = canSeePrices ? moneyLine(row) : null;
            return (
              <div className="flex min-w-0 flex-col gap-1">
                <div className="flex items-start justify-between gap-3">
                  {numberLink(row, "inline-flex min-h-11 items-center tabular-nums")}
                  {menu(row)}
                </div>
                <span className="wrap-anywhere">{row.item}</span>
                <span className="text-sm text-muted-foreground wrap-anywhere">
                  {`${quantityText(row)} · ${row.requested_by} · ${formatCalendarDate(row.requested_on)}`}
                </span>
                {money ? <span className="text-sm tabular-nums wrap-anywhere">{money}</span> : null}
                {row.task ? <span className="text-sm text-muted-foreground">{taskText(row.task)}</span> : null}
                <span className="flex flex-wrap gap-1">
                  <RequestStatusBadge status={row.status} />
                  <ExpenseBadge request={row} />
                </span>
              </div>
            );
          }}
        />
      )}
      <RowDialogs
        action={action}
        renderCategory={renderCategory}
        receiptsActive={receiptsActive}
        onClose={() => setAction(null)}
      />
    </div>
  );
}

export function PurchaseRequestsPage({
  renderCategory,
  receiptsActive = false,
}: {
  renderCategory?: RenderCategory;
  receiptsActive?: boolean;
}) {
  const canRead = useCan("purchase_request:read");
  return canRead ? (
    <RequestsList renderCategory={renderCategory} receiptsActive={receiptsActive} />
  ) : (
    <ForbiddenState />
  );
}
