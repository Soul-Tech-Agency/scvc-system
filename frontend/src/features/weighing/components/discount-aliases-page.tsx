"use client";

import { Percent } from "lucide-react";
import { parseAsString } from "nuqs";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { useCan } from "@/lib/account/active-company-context";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";

import { useDiscountAliases, type DiscountAlias, type DiscountAliasListParams } from "../api/aliases";
import { discountCountText, discountsFoundText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { CodeName } from "./code-text";
import { CodesNav, ScaleFilter, useScaleOptions } from "./codes-parts";
import { FilteredEmpty, FoundAnnouncement } from "./list-parts";

export const DISCOUNTS_DESCRIPTION =
  "Os tipos de desconto que a balança aplica nos tickets. Eles aparecem aqui sozinhos, quando chegam no primeiro ticket que os usa.";

const discountFilters = {
  busca: searchParser,
  balanca: parseAsString,
};

type FilterValues = { balanca: string | null };

function DiscountsList() {
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, isFiltered, activeKeys } = useListFilters(discountFilters);
  const scales = useScaleOptions();
  const params: DiscountAliasListParams = {
    ...pagination.apiParams,
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.balanca ? { scale_id: filters.balanca } : {}),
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
  ]);

  const empty = isFiltered ? (
    <FilteredEmpty
      description="Nenhum desconto corresponde à busca ou à balança escolhida. Confira o que você escolheu ou limpe os filtros."
      onClear={clearFilters}
    />
  ) : (
    <EmptyState
      icon={Percent}
      title="Nenhum desconto ainda"
      description="Os descontos (umidade, impureza, quebra…) aparecem aqui quando chega o primeiro ticket que os usa."
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Descontos da balança"
        count={total === undefined ? undefined : discountCountText(total)}
        description={DISCOUNTS_DESCRIPTION}
      />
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
          values={{ balanca: filters.balanca }}
          onChange={(next) => setFilters(next)}
          renderFilters={
            scales.show
              ? (draft, change) => (
                  <ScaleFilter
                    value={draft.balanca}
                    options={scales.options}
                    onChange={(balanca) => change({ balanca })}
                  />
                )
              : undefined
          }
          filterCount={scales.show ? 1 : 0}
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
