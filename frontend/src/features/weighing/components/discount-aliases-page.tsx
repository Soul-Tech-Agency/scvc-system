"use client";

import { Info, Percent } from "lucide-react";
import { Fragment, useState } from "react";
import { parseAsString, parseAsStringLiteral } from "nuqs";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { SearchInput } from "@/components/shared/search-input";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Switch } from "@/components/ui/switch";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";

import {
  useDiscountAliases,
  useReadReceivedTickets,
  useUpdateDiscountAlias,
  type DiscountAlias,
  type DiscountAliasListParams,
  type DiscountMark,
  type ReceivedTickets,
} from "../api/aliases";
import { discountCountText, discountsFoundText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { CodeName } from "./code-text";
import { CodesNav, ScaleFilter, useScaleOptions } from "./codes-parts";
import { ReceivedTicketsButton, ReceivedTicketsDialog, type ReceivedQuestion } from "./received-tickets";
import { FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";

export const DISCOUNTS_DESCRIPTION =
  "Os tipos de desconto que a balança aplica nos tickets. Eles aparecem aqui sozinhos, quando chegam no primeiro ticket que os usa. Marque o que é a umidade: é por ele que os contratos de serviço calculam a secagem cobrada por ponto de umidade. Mudar a marca vale só para os próximos tickets; os já lançados não mudam. Marque também o que é a impureza; por enquanto, essa marca só identifica o desconto e não muda o estoque.";

const discountFilters = {
  busca: searchParser,
  balanca: parseAsString,
  umidade: parseAsStringLiteral(["true", "false"]),
  impureza: parseAsStringLiteral(["true", "false"]),
};

type MarkFilter = "true" | "false" | null;

type FilterValues = { balanca: string | null; umidade: MarkFilter; impureza: MarkFilter };

const MOISTURE_OPTIONS = [
  { value: "true", label: "Só os marcados como umidade" },
  { value: "false", label: "Só os não marcados" },
];

const IMPURITY_OPTIONS = [{ value: "true", label: "Só os marcados como impureza" }, MOISTURE_OPTIONS[1]];

const MARKS = {
  moisture: { label: "É umidade", marked: "Desconto marcado como umidade." },
  impurity: { label: "É impureza", marked: "Desconto marcado como impureza." },
} as const;

type Mark = keyof typeof MARKS;

function markFilter(value: string | null): MarkFilter {
  return value === "true" || value === "false" ? value : null;
}

function MoistureNotice({ canUpdate }: { canUpdate: boolean }) {
  const any = useDiscountAliases({ per_page: 1 });
  const marked = useDiscountAliases({ per_page: 1, moisture: true });
  if (!any.data || !marked.data || any.data.meta.total === 0 || marked.data.meta.total > 0) return null;
  return (
    <Alert variant="info" role="status" className="mb-4">
      <Info aria-hidden />
      <AlertTitle>Nenhum desconto está marcado como umidade.</AlertTitle>
      <AlertDescription>
        Sem isso, os contratos de serviço não conseguem calcular a secagem cobrada por ponto de umidade.
        {canUpdate ? "" : " Peça a um dono da companhia ou a quem pode editar os descontos para marcar."}
      </AlertDescription>
    </Alert>
  );
}

function switchLabel(alias: DiscountAlias, mark: Mark): string {
  return `${MARKS[mark].label}: ${alias.name ?? `Código ${alias.external_id}`} (código ${alias.external_id})`;
}

function MarkSwitch({
  alias,
  mark,
  canUpdate,
  pending,
  onToggle,
}: {
  alias: DiscountAlias;
  mark: Mark;
  canUpdate: boolean;
  pending: boolean;
  onToggle: (alias: DiscountAlias, mark: Mark, on: boolean) => void;
}) {
  const word = alias[mark] ? "Sim" : "Não";
  if (!canUpdate) return <span>{word}</span>;
  return (
    <span className="flex items-center gap-2">
      <Switch
        checked={alias[mark]}
        aria-label={switchLabel(alias, mark)}
        aria-disabled={pending || undefined}
        onCheckedChange={(on) => {
          if (!pending) onToggle(alias, mark, on);
        }}
      />
      <span aria-hidden>{word}</span>
    </span>
  );
}

function DiscountsList() {
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, isFiltered, activeKeys } = useListFilters(discountFilters);
  const scales = useScaleOptions();
  const canUpdate = useCan("discount_alias:update");
  const update = useUpdateDiscountAlias();
  const readReceived = useReadReceivedTickets();
  const [pendingIds, setPendingIds] = useState<ReadonlySet<string>>(new Set());
  const [question, setQuestion] = useState<ReceivedQuestion | null>(null);
  const ask = (alias: DiscountAlias, count: ReceivedTickets) => {
    if (count.tickets > 0) setQuestion((current) => (current?.open ? current : { alias, count, open: true }));
  };
  const handleToggle = (alias: DiscountAlias, mark: Mark, on: boolean) => {
    const body: DiscountMark = mark === "moisture" ? { moisture: on } : { impurity: on };
    setPendingIds((ids) => new Set(ids).add(alias.id));
    update
      .mutateAsync({ id: alias.id, body })
      .then(
        () => {
          notify.success(on ? MARKS[mark].marked : "Desconto desmarcado.");
          if (mark === "impurity") return;
          const changed = { ...alias, moisture: on };
          readReceived(changed).then(
            (count) => ask(changed, count),
            () => undefined,
          );
        },
        (error: unknown) => notify.error(errorMessage(error)),
      )
      .finally(() =>
        setPendingIds((ids) => {
          const next = new Set(ids);
          next.delete(alias.id);
          return next;
        }),
      );
  };
  const receivedButton = (alias: DiscountAlias) =>
    canUpdate ? <ReceivedTicketsButton alias={alias} pending={pendingIds.has(alias.id)} onAsk={ask} /> : null;
  const params: DiscountAliasListParams = {
    ...pagination.apiParams,
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.balanca ? { scale_id: filters.balanca } : {}),
    ...(filters.umidade ? { moisture: filters.umidade === "true" } : {}),
    ...(filters.impureza ? { impurity: filters.impureza === "true" } : {}),
  };
  const aliases = useDiscountAliases(params);

  if (isForbidden(aliases.error)) return <ForbiddenState />;

  const total = aliases.data?.meta.total;
  const helper = createDataTableColumnHelper<DiscountAlias>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Desconto",
      meta: { className: "whitespace-normal" },
      cell: (info) => <CodeName name={info.row.original.name} code={info.row.original.external_id} />,
    }),
    helper.display({
      id: "code",
      header: "Código",
      meta: { className: "tabular-nums" },
      cell: (info) => info.row.original.external_id,
    }),
    helper.display({
      id: "scale",
      header: "Balança",
      meta: { className: "whitespace-normal" },
      cell: (info) => info.row.original.scale_name,
    }),
    ...(["moisture", "impurity"] as const).map((mark) =>
      helper.display({
        id: mark,
        header: MARKS[mark].label,
        cell: (info) => (
          <span className="flex flex-col items-start gap-2">
            <MarkSwitch
              alias={info.row.original}
              mark={mark}
              canUpdate={canUpdate}
              pending={pendingIds.has(info.row.original.id)}
              onToggle={handleToggle}
            />
            {mark === "moisture" ? receivedButton(info.row.original) : null}
          </span>
        ),
      }),
    ),
  ]);

  const empty = isFiltered ? (
    <FilteredEmpty
      description="Nenhum desconto corresponde à busca ou aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros."
      onClear={clearFilters}
    />
  ) : (
    <EmptyState
      icon={Percent}
      title="Nenhum desconto ainda"
      description="Os descontos (umidade, impureza, quebra…) aparecem aqui quando chega o primeiro ticket que os usa. Depois, marque qual deles é a umidade e qual é a impureza."
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Descontos da balança"
        count={total === undefined ? undefined : discountCountText(total)}
        description={DISCOUNTS_DESCRIPTION}
      />
      <MoistureNotice canUpdate={canUpdate} />
      <CodesNav />
      <FoundAnnouncement
        text={isFiltered && total !== undefined && !aliases.isFetching ? discountsFoundText(total) : ""}
      />
      <div className="mb-4">
        <FilterBar<FilterValues>
          search={
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar descontos"
              placeholder="Buscar pelo nome ou código na balança"
            />
          }
          values={{ balanca: filters.balanca, umidade: filters.umidade, impureza: filters.impureza }}
          onChange={(next) => setFilters(next)}
          renderFilters={(draft, change) => (
            <>
              {scales.show ? (
                <FilterField kind="select">
                  <ScaleFilter value={draft.balanca} options={scales.options} onChange={(balanca) => change({ balanca })} />
                </FilterField>
              ) : null}
              <FilterField kind="select">
                <FilterSelect
                  label="Umidade"
                  options={MOISTURE_OPTIONS}
                  value={draft.umidade}
                  onChange={(umidade) => change({ umidade: markFilter(umidade) })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Impureza"
                  options={IMPURITY_OPTIONS}
                  value={draft.impureza}
                  onChange={(impureza) => change({ impureza: markFilter(impureza) })}
                />
              </FilterField>
            </>
          )}
          filterCount={scales.show ? 3 : 2}
          activeCount={activeKeys.filter((key) => key !== "busca").length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<DiscountAlias>
        caption="Códigos de descontos da balança"
        columns={columns}
        data={aliases.data?.data}
        total={total}
        getRowId={(alias) => alias.id}
        isPending={aliases.isPending}
        isFetching={aliases.isFetching}
        error={aliases.error}
        onRetry={() => void aliases.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(alias) => (
          <div className="flex flex-col gap-1">
            <CodeName name={alias.name} code={alias.external_id} className="font-medium" />
            <span className="text-sm text-muted-foreground">
              {[`código ${alias.external_id}`, alias.scale_name].filter(Boolean).join(" · ")}
            </span>
            {(["moisture", "impurity"] as const).map((mark) => (
              <Fragment key={mark}>
                <div className="flex min-h-11 items-center justify-between">
                  <span>{MARKS[mark].label}</span>
                  <MarkSwitch
                    alias={alias}
                    mark={mark}
                    canUpdate={canUpdate}
                    pending={pendingIds.has(alias.id)}
                    onToggle={handleToggle}
                  />
                </div>
                {mark === "moisture" ? receivedButton(alias) : null}
              </Fragment>
            ))}
          </div>
        )}
      />
      {question ? <ReceivedTicketsDialog question={question} onChange={setQuestion} /> : null}
    </div>
  );
}

export function DiscountAliasesPage() {
  const canRead = useCan("discount_alias:read");
  return canRead ? <DiscountsList /> : <ForbiddenState />;
}
