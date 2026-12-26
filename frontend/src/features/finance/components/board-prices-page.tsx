"use client";

import { SearchX, TrendingUp } from "lucide-react";
import { parseAsString } from "nuqs";
import { useRef, useState, type RefObject } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { CLEAR_FILTERS_LABEL, FilterBar } from "@/components/shared/filter-bar";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { FilterField } from "@/components/shared/filter-field";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";
import { periodApiParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { useMediaQuery } from "@/lib/use-media-query";

import { useBoardPrices, useBoardPricesInEffectNow, type BoardPrice } from "../api/board-prices";
import type { BoardPriceListParams } from "../api/keys";
import { brasiliaParts } from "../lib/moment";
import { isForbidden } from "../lib/page-errors";
import { historyPath, productPurchasesPath } from "../lib/paths";
import { BoardPriceDialog } from "./board-price-dialog";
import { PerSackMoney } from "./contract-parts";
import { CreateButton } from "@/components/shared/list-parts";
import { RemoveBoardPriceDialog, boardPriceProduct } from "./remove-board-price-dialog";
import { RowActions, type RowAction } from "./row-actions";

export const DEFAULT_BOARD_PRICE_PERIOD = "7d";

export const BOARD_PRICES_TEXTS = {
  title: "Lousa",
  description:
    "O preço por saca que a companhia paga pelo grão. Cada mudança é uma lousa nova, que vale a partir da hora dita. O que já foi comprado não muda.",
  noEdit: "A lousa não se edita: um preço novo é uma lousa nova.",
  create: "Lançar lousa",
  current: "Em vigor agora",
  history: "Histórico",
  currentCaption: "Lousa em vigor agora",
  historyCaption: "Histórico da lousa",
  update: "Atualizar",
  noneCurrent: "Nenhum grão tem lousa em vigor agora.",
  emptyTitle: "Nenhuma lousa lançada",
  emptyText:
    "A lousa é o preço por saca que a companhia paga pelo grão. Lance a lousa de cada grão para que as compras tomem o preço do dia.",
  filteredText:
    "Nenhuma lousa corresponde ao período e ao produto escolhidos. Confira o que você escolheu ou limpe os filtros.",
};

const boardPriceFilters = { produto: parseAsString };

type FilterValues = { period: PeriodValue; produto: string | null };

function sinceShort(effectiveAt: string, today: string): string {
  const { date } = brasiliaParts(effectiveAt);
  const text = date === today ? brasiliaParts(effectiveAt).time : formatDateTime(effectiveAt);
  return `desde ${text}`;
}

function SectionHeading({
  id,
  headingRef,
  children,
}: {
  id: string;
  headingRef?: RefObject<HTMLHeadingElement | null>;
  children: string;
}) {
  return (
    <h2
      id={id}
      ref={headingRef}
      tabIndex={-1}
      className="rounded-sm text-lg font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
    >
      {children}
    </h2>
  );
}

function UpdateButton({ entry, wide, onUpdate }: { entry: BoardPrice; wide: boolean; onUpdate: () => void }) {
  return (
    <Button
      type="button"
      variant="outline"
      size={wide ? "default" : "sm"}
      aria-label={`${BOARD_PRICES_TEXTS.update} a lousa de ${boardPriceProduct(entry)}`}
      onClick={onUpdate}
    >
      {BOARD_PRICES_TEXTS.update}
    </Button>
  );
}

function CurrentSection({
  entries,
  isPending,
  isFetching,
  error,
  onRetry,
  canCreate,
  today,
  onPost,
}: {
  entries: readonly BoardPrice[] | undefined;
  isPending: boolean;
  isFetching: boolean;
  error: unknown;
  onRetry: () => void;
  canCreate: boolean;
  today: string;
  onPost: (productId: string | null) => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const busy = isFetching || undefined;
  let body;
  if (isPending && !entries) {
    body = <LoadingState rows={3} mobileRows={3} />;
  } else if (error) {
    body = <ErrorAlert message={errorMessage(error)} onRetry={onRetry} />;
  } else if (!entries || entries.length === 0) {
    body = (
      <div className="flex flex-col items-start gap-3 surface p-4">
        <p className="text-sm text-muted-foreground">{BOARD_PRICES_TEXTS.noneCurrent}</p>
        {canCreate ? (
          <Button type="button" variant="outline" onClick={() => onPost(null)}>
            {BOARD_PRICES_TEXTS.create}
          </Button>
        ) : null}
      </div>
    );
  } else if (isDesktop) {
    body = (
      <div className={busy ? "surface opacity-60" : "surface"}>
        <Table aria-busy={busy}>
          <caption className="sr-only">{BOARD_PRICES_TEXTS.currentCaption}</caption>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                Produto
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">
                Preço por saca
              </TableHead>
              <TableHead scope="col" className="bg-muted px-3 text-right">
                Vale desde
              </TableHead>
              <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right">
                <span className="sr-only">Ações</span>
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {entries.map((entry, index) => (
              <TableRow key={entry.id} className="h-10 hover:bg-transparent">
                <TableCell className="px-3 whitespace-normal wrap-anywhere">{boardPriceProduct(entry)}</TableCell>
                <TableCell className="px-3 text-right">
                  <PerSackMoney value={entry.price_per_sack} abbr={index === 0} />
                </TableCell>
                <TableCell className="px-3 text-right tabular-nums">
                  <DateTime value={entry.effective_at} />
                </TableCell>
                <TableCell className="px-3 text-right">
                  {canCreate ? (
                    <UpdateButton entry={entry} wide={false} onUpdate={() => onPost(entry.product_id)} />
                  ) : null}
                </TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    );
  } else {
    body = (
      <ul
        aria-label={BOARD_PRICES_TEXTS.currentCaption}
        aria-busy={busy}
        className={busy ? "divide-y surface opacity-60" : "divide-y surface"}
      >
        {entries.map((entry, index) => (
          <li key={entry.id} className="flex flex-col gap-2 p-3">
            <div className="flex items-start justify-between gap-3">
              <span className="min-w-0 font-medium wrap-anywhere">{boardPriceProduct(entry)}</span>
              <PerSackMoney value={entry.price_per_sack} abbr={index === 0} className="shrink-0" />
            </div>
            <span className="text-sm text-muted-foreground tabular-nums">
              {sinceShort(entry.effective_at, today)}
            </span>
            {canCreate ? <UpdateButton entry={entry} wide onUpdate={() => onPost(entry.product_id)} /> : null}
          </li>
        ))}
      </ul>
    );
  }
  return (
    <section aria-labelledby="em-vigor-agora" className="flex flex-col gap-3">
      <SectionHeading id="em-vigor-agora">{BOARD_PRICES_TEXTS.current}</SectionHeading>
      {body}
    </section>
  );
}

function useBoardPriceActions() {
  const canCreate = useCan("board_price:create");
  const canDelete = useCan("board_price:delete");
  const canSeePurchases = useCan("purchase:read");
  const canSeeHistory = useCan("change_record:read");
  return (entry: BoardPrice, post: () => void, remove: () => void): RowAction[] => {
    const product = boardPriceProduct(entry);
    return [
      ...(canCreate ? [{ kind: "select" as const, label: `Lançar outra lousa de ${product}`, onSelect: post }] : []),
      ...(canSeePurchases
        ? [{ kind: "link" as const, label: `Ver compras de ${product}`, href: productPurchasesPath(entry.product_id) }]
        : []),
      ...(canSeeHistory
        ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("board_price", entry.id) }]
        : []),
      ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: remove }] : []),
    ];
  };
}

function BoardPricesView() {
  const canCreate = useCan("board_price:create");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(boardPriceFilters);
  const period = usePeriodParams({ defaultPreset: DEFAULT_BOARD_PRICE_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const historyHeading = useRef<HTMLHeadingElement>(null);
  const params: BoardPriceListParams = {
    ...pagination.apiParams,
    ...periodApiParams(period.value, today),
    ...(filters.produto ? { product_id: filters.produto } : {}),
  };
  const history = useBoardPrices(params);
  const historyError = usePageError(history);
  const current = useBoardPricesInEffectNow();
  const currentError = usePageError(current);
  const actionsFor = useBoardPriceActions();
  const [posting, setPosting] = useState<{ product: string | null } | null>(null);
  const [removing, setRemoving] = useState<BoardPrice | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(historyError) || isForbidden(currentError)) return <ForbiddenState />;

  const periodChanged = period.value.preset !== DEFAULT_BOARD_PRICE_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const refreshNow = () => void current.refetch();
  const clearAll = () => {
    clearFilters();
    period.setValue({ preset: DEFAULT_BOARD_PRICE_PERIOD, from: null, to: null });
  };
  const openPost = (product: string | null) => setPosting({ product: product ?? filters.produto });
  const createButton = canCreate ? (
    <CreateButton onClick={() => openPost(null)}>{BOARD_PRICES_TEXTS.create}</CreateButton>
  ) : null;

  const noneEver =
    current.data !== undefined &&
    current.data.data.length === 0 &&
    history.data !== undefined &&
    history.data.meta.total === 0;

  const menuLabel = (entry: BoardPrice) =>
    `Ações da lousa de ${boardPriceProduct(entry)} de ${formatDateTime(entry.effective_at)}`;
  const actions = (entry: BoardPrice) =>
    actionsFor(
      entry,
      () => setPosting({ product: entry.product_id }),
      () => {
        setRemoved(false);
        setRemoving(entry);
        setConfirming(true);
      },
    );

  const helper = createDataTableColumnHelper<BoardPrice>();
  const columns = helper.columns([
    helper.display({
      id: "effective",
      header: "Vale desde",
      meta: { className: "tabular-nums" },
      cell: (info) => <DateTime value={info.row.original.effective_at} />,
    }),
    helper.display({
      id: "product",
      header: "Produto",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => boardPriceProduct(info.row.original),
    }),
    helper.display({
      id: "price",
      header: "Preço por saca",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.price_per_sack} per="sc" />,
    }),
    helper.display({
      id: "created",
      header: "Lançada em",
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => <DateTime value={info.row.original.created_at} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const values: FilterValues = { period: period.value, produto: filters.produto };
  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  const empty = (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado"
      description={BOARD_PRICES_TEXTS.filteredText}
      action={
        isFiltered ? (
          <Button type="button" variant="outline" onClick={clearAll}>
            {CLEAR_FILTERS_LABEL}
          </Button>
        ) : undefined
      }
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={BOARD_PRICES_TEXTS.title}
        description={BOARD_PRICES_TEXTS.description}
        primaryAction={createButton}
        className="pb-2"
      />
      <p className="mb-6 text-sm text-muted-foreground">{BOARD_PRICES_TEXTS.noEdit}</p>
      {noneEver ? (
        <div className="surface">
          <EmptyState
            icon={TrendingUp}
            title={BOARD_PRICES_TEXTS.emptyTitle}
            description={BOARD_PRICES_TEXTS.emptyText}
            headingLevel={2}
            action={
              canCreate ? (
                <Button type="button" onClick={() => openPost(null)}>
                  {BOARD_PRICES_TEXTS.create}
                </Button>
              ) : undefined
            }
          />
        </div>
      ) : (
        <div className="flex flex-col gap-8">
          <CurrentSection
            entries={current.data?.data}
            isPending={current.isPending}
            isFetching={current.isFetching}
            error={current.error}
            onRetry={() => void current.refetch()}
            canCreate={canCreate}
            today={today}
            onPost={openPost}
          />
          <section aria-labelledby="historico" className="flex flex-col gap-3">
            <SectionHeading id="historico" headingRef={historyHeading}>
              {BOARD_PRICES_TEXTS.history}
            </SectionHeading>
            <FilterBar<FilterValues>
              values={values}
              onChange={apply}
              renderFilters={(draft, change) => (
                <>
                  <FilterField kind="combobox">
                    <ProductCombobox
                      variant="filter"
                      label="Produto"
                      allOptionLabel="Todos os produtos"
                      category={GRAIN_CATEGORY}
                      value={draft.produto}
                      onChange={(produto) => change({ produto })}
                    />
                  </FilterField>
                  <FilterField kind="period">
                    <PeriodFilter value={draft.period} active={draft.period.preset !== DEFAULT_BOARD_PRICE_PERIOD} allowAll onChange={(next) => change({ period: next })} />
                  </FilterField>
                </>
              )}
              filterCount={2}
              activeCount={activeKeys.length + (periodChanged ? 1 : 0)}
              isFiltered={isFiltered}
              onClear={clearAll}
            />
            <DataTable<BoardPrice>
              caption={BOARD_PRICES_TEXTS.historyCaption}
              columns={columns}
              data={history.data?.data}
              total={history.data?.meta.total}
              getRowId={(entry) => entry.id}
              isPending={history.isPending}
              isFetching={history.isFetching}
              error={history.error}
              onRetry={() => void history.refetch()}
              empty={empty}
              pagination={{
                page: pagination.page,
                perPage: pagination.perPage,
                onPageChange: pagination.setPage,
                onPerPageChange: pagination.setPerPage,
              }}
              mobileRow={(entry) => (
                <div className="flex flex-col gap-1">
                  <div className="flex items-start justify-between gap-3">
                    <span className="min-w-0 pt-2.5 font-medium wrap-anywhere">{boardPriceProduct(entry)}</span>
                    <div className="flex shrink-0 items-start gap-1">
                      <Money value={entry.price_per_sack} per="sc" className="pt-2.5" />
                      <RowActions label={menuLabel(entry)} actions={actions(entry)} />
                    </div>
                  </div>
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {"Vale desde "}
                    <DateTime value={entry.effective_at} />
                  </span>
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {"Lançada em "}
                    <DateTime value={entry.created_at} />
                  </span>
                </div>
              )}
            />
          </section>
        </div>
      )}
      <BoardPriceDialog
        open={posting !== null}
        onOpenChange={(open) => {
          if (!open) setPosting(null);
        }}
        productId={posting?.product ?? null}
        onPosted={refreshNow}
      />
      <RemoveBoardPriceDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => {
          setRemoved(true);
          refreshNow();
        }}
        onGone={() => {
          setConfirming(false);
          refreshNow();
          void history.refetch();
        }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          setRemoved(false);
          event.preventDefault();
          historyHeading.current?.focus();
        }}
      />
    </div>
  );
}

export function BoardPricesPage() {
  const canRead = useCan("board_price:read");
  return canRead ? <BoardPricesView /> : <ForbiddenState />;
}
