"use client";

import { Info, Percent } from "lucide-react";
import { useState } from "react";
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

import { useDiscountAliases, useUpdateDiscountAlias, type DiscountAlias, type DiscountAliasListParams } from "../api/aliases";
import { discountCountText, discountsFoundText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { CodeName } from "./code-text";
import { CodesNav, ScaleFilter, useScaleOptions } from "./codes-parts";
import { FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";

export const DISCOUNTS_DESCRIPTION =
  "Os tipos de desconto que a balança aplica nos tickets. Eles aparecem aqui sozinhos, quando chegam no primeiro ticket que os usa. Marque o que é a umidade: é por ele que os contratos de serviço calculam a secagem cobrada por ponto de umidade.";

const discountFilters = {
  busca: searchParser,
  balanca: parseAsString,
  umidade: parseAsStringLiteral(["true", "false"]),
};

type FilterValues = { balanca: string | null; umidade: "true" | "false" | null };

const MOISTURE_OPTIONS = [
  { value: "true", label: "Só os marcados como umidade" },
  { value: "false", label: "Só os não marcados" },
];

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

function aliasLabel(alias: DiscountAlias): string {
  return `É umidade: ${alias.name ?? `Código ${alias.external_id}`} (código ${alias.external_id})`;
}

function MoistureSwitch({
  alias,
  canUpdate,
  pending,
  onToggle,
}: {
  alias: DiscountAlias;
  canUpdate: boolean;
  pending: boolean;
  onToggle: (alias: DiscountAlias, moisture: boolean) => void;
}) {
  const word = alias.moisture ? "Sim" : "Não";
  if (!canUpdate) return <span>{word}</span>;
  return (
    <span className="flex items-center gap-2">
      <Switch
        checked={alias.moisture}
        aria-label={aliasLabel(alias)}
        aria-disabled={pending || undefined}
        onCheckedChange={(moisture) => {
          if (!pending) onToggle(alias, moisture);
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
  const [pendingIds, setPendingIds] = useState<ReadonlySet<string>>(new Set());
  const handleToggle = (alias: DiscountAlias, moisture: boolean) => {
    setPendingIds((ids) => new Set(ids).add(alias.id));
    update
      .mutateAsync({ id: alias.id, body: { moisture } })
      .then(
        () => notify.success(moisture ? "Desconto marcado como umidade." : "Desconto desmarcado."),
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
  const params: DiscountAliasListParams = {
    ...pagination.apiParams,
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.balanca ? { scale_id: filters.balanca } : {}),
    ...(filters.umidade ? { moisture: filters.umidade === "true" } : {}),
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
    helper.display({
      id: "moisture",
      header: "É umidade",
      cell: (info) => (
        <MoistureSwitch
          alias={info.row.original}
          canUpdate={canUpdate}
          pending={pendingIds.has(info.row.original.id)}
          onToggle={handleToggle}
        />
      ),
    }),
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
      description="Os descontos (umidade, impureza, quebra…) aparecem aqui quando chega o primeiro ticket que os usa. Depois, marque qual deles é a umidade."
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
          values={{ balanca: filters.balanca, umidade: filters.umidade }}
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
                  onChange={(umidade) => change({ umidade: umidade === "true" || umidade === "false" ? umidade : null })}
                />
              </FilterField>
            </>
          )}
          filterCount={scales.show ? 2 : 1}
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
            <div className="flex min-h-11 items-center justify-between">
              <span>É umidade</span>
              <MoistureSwitch
                alias={alias}
                canUpdate={canUpdate}
                pending={pendingIds.has(alias.id)}
                onToggle={handleToggle}
              />
            </div>
          </div>
        )}
      />
    </div>
  );
}

export function DiscountAliasesPage() {
  const canRead = useCan("discount_alias:read");
  return canRead ? <DiscountsList /> : <ForbiddenState />;
}
