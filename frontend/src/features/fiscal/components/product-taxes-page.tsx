"use client";

import { Package } from "lucide-react";
import { parseAsStringLiteral } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { EmptyValue, Ncm } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCount } from "@/lib/formatters";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { normalizeSearch } from "@/lib/normalize-search";
import { productCategoryText } from "@/lib/product-categories";

import { useProductCatalog, useProductSearch, useProductTaxes } from "../api/product-taxes";
import { REMOVED_PRODUCT_LABEL, productCountText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { MissingNcmBadge } from "./fiscal-badges";
import { CreateLink, FilteredEmpty, InfoNotice, ListCount } from "./page-parts";
import { ProductTaxDialog, type ProductTaxTarget } from "./product-tax-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const PRODUCT_TAXES_TEXTS = {
  title: "Dados fiscais dos produtos",
  description: "O NCM e a unidade que saem na nota. Sem NCM, uma venda do produto não recebe nota fiscal.",
  caption: "Dados fiscais dos produtos",
  searchLabel: "Buscar produto",
  searchPlaceholder: "Buscar por nome",
  filter: "Dados fiscais",
  withNcm: "Com NCM",
  withoutNcm: "Sem NCM",
  edit: "Editar dados fiscais",
  inform: "Informar NCM",
  seeProduct: "Ver produto",
  history: "Ver histórico",
  noProductPermission:
    "Você não tem permissão para ver os produtos, então a lista mostra só os que já têm dados fiscais.",
  truncated: "A lista mostra os primeiros 1.000 produtos. Use a busca para achar os outros.",
  emptyTitle: "Nenhum produto cadastrado",
  emptyText: "Os produtos do estoque aparecem aqui para receber o NCM.",
  createProduct: "Cadastrar produto",
  filteredText: "Nenhum produto corresponde à busca ou ao filtro.",
} as const;

export type ProductTaxRow = {
  productId: string;
  name: string | null;
  category: string | null;
  subcategory: string | null;
  ncm: string | null;
  unit: string | null;
};

const filters = {
  busca: searchParser,
  fiscal: parseAsStringLiteral(["true", "false"] as const),
};

export function joinRows(
  products: readonly { id: string; name: string; category: string; subcategory: string | null }[],
  taxes: readonly { product_id: string; product_name: string | null; category: string | null; subcategory: string | null; ncm: string; unit: string }[],
): ProductTaxRow[] {
  const byProduct = new Map(taxes.map((tax) => [tax.product_id, tax]));
  const rows: ProductTaxRow[] = products.map((product) => {
    const tax = byProduct.get(product.id);
    return {
      productId: product.id,
      name: product.name,
      category: product.category,
      subcategory: product.subcategory,
      ncm: tax?.ncm ?? null,
      unit: tax?.unit ?? null,
    };
  });
  const listed = new Set(products.map((product) => product.id));
  for (const tax of taxes) {
    if (listed.has(tax.product_id)) continue;
    rows.push({
      productId: tax.product_id,
      name: tax.product_name,
      category: tax.category,
      subcategory: tax.subcategory,
      ncm: tax.ncm,
      unit: tax.unit,
    });
  }
  return rows.sort((a, b) => {
    if ((a.ncm === null) !== (b.ncm === null)) return a.ncm === null ? -1 : 1;
    return normalizeSearch(a.name ?? "").localeCompare(normalizeSearch(b.name ?? ""), "pt-BR");
  });
}

export function headerCount(rows: readonly ProductTaxRow[]): string {
  const missing = rows.filter((row) => row.ncm === null).length;
  const base = productCountText(rows.length);
  return missing > 0 ? `${base} · ${formatCount(missing)} sem NCM` : base;
}

function ProductTaxesList() {
  const canReadProducts = useCan("product:read");
  const canCreateProducts = useCan("product:create");
  const canUpdate = useCan("product_tax:update");
  const canSeeHistory = useCan("change_record:read");
  const pagination = usePaginationParams();
  const { filters: values, setFilters, clearFilters, isFiltered, activeKeys } = useListFilters(filters);
  const taxes = useProductTaxes();
  const catalog = useProductCatalog({ enabled: canReadProducts });
  const truncated = catalog.data?.truncated ?? false;
  const searchStock = truncated && values.busca !== "";
  const searched = useProductSearch(values.busca, { enabled: searchStock });
  const [target, setTarget] = useState<ProductTaxTarget | null>(null);
  const [dialogOpen, setDialogOpen] = useState(false);

  const error = [taxes, catalog].find((query) => query.isLoadingError)?.error;
  if (taxes.isLoadingError && isForbidden(taxes.error)) return <ForbiddenState />;

  const header = (count: string | null) => (
    <PageHeader
      title={PRODUCT_TAXES_TEXTS.title}
      count={<ListCount text={count} />}
      description={PRODUCT_TAXES_TEXTS.description}
    />
  );

  const pending = taxes.isPending || (canReadProducts && catalog.isPending);
  if (pending) {
    return (
      <div className="flex flex-col">
        {header(null)}
        <LoadingState />
      </div>
    );
  }
  if (error) {
    return (
      <div className="flex flex-col">
        {header(null)}
        <ErrorAlert
          message={errorMessage(error)}
          onRetry={() => {
            void taxes.refetch();
            if (canReadProducts) void catalog.refetch();
          }}
        />
      </div>
    );
  }

  const taxRows = taxes.data ?? [];
  const all = joinRows(searchStock ? (searched.data ?? []) : (catalog.data?.products ?? []), taxRows);
  const query = normalizeSearch(values.busca);
  const filtered = all.filter((row) => {
    if (query && !normalizeSearch(row.name ?? REMOVED_PRODUCT_LABEL).includes(query)) return false;
    if (values.fiscal === "true" && row.ncm === null) return false;
    if (values.fiscal === "false" && row.ncm !== null) return false;
    return true;
  });
  const start = (pagination.page - 1) * pagination.perPage;
  const page = filtered.slice(start, start + pagination.perPage);
  const totalRows = searchStock ? joinRows(catalog.data?.products ?? [], taxRows) : all;

  const open = (row: ProductTaxRow) => {
    setTarget({ productId: row.productId, name: row.name ?? REMOVED_PRODUCT_LABEL, ncm: row.ncm, unit: row.unit });
    setDialogOpen(true);
  };

  const actionsFor = (row: ProductTaxRow): RowAction[] => [
    ...(canUpdate && row.name !== null
      ? [{ label: row.ncm === null ? PRODUCT_TAXES_TEXTS.inform : PRODUCT_TAXES_TEXTS.edit, onSelect: () => open(row), dialog: true }]
      : []),
    ...(canReadProducts && row.name !== null
      ? [{ label: PRODUCT_TAXES_TEXTS.seeProduct, href: `/estoque/produtos/${row.productId}` }]
      : []),
    ...(canSeeHistory
      ? [{ label: PRODUCT_TAXES_TEXTS.history, href: `/auditoria/alteracoes?entidade=product_tax&registro=${row.productId}` }]
      : []),
  ];

  const nameOf = (row: ProductTaxRow) =>
    row.name === null ? (
      <span className="font-medium">{REMOVED_PRODUCT_LABEL}</span>
    ) : canReadProducts ? (
      <TextLink href={`/estoque/produtos/${row.productId}`}>{row.name}</TextLink>
    ) : (
      <span className="font-medium">{row.name}</span>
    );

  const kindOf = (row: ProductTaxRow) => productCategoryText(row.category, row.subcategory);

  const helper = createDataTableColumnHelper<ProductTaxRow>();
  const columns = helper.columns([
    helper.display({
      id: "product",
      header: "Produto",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col items-start">
          {nameOf(info.row.original)}
          {kindOf(info.row.original) ? (
            <span className="text-muted-foreground">{kindOf(info.row.original)}</span>
          ) : null}
        </span>
      ),
    }),
    helper.display({
      id: "ncm",
      header: "NCM",
      cell: (info) => (info.row.original.ncm ? <Ncm value={info.row.original.ncm} /> : <MissingNcmBadge />),
    }),
    helper.display({
      id: "unit",
      header: "Unidade na nota",
      cell: (info) => info.row.original.unit ?? <EmptyValue />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions
          label={`Ações de ${info.row.original.name ?? REMOVED_PRODUCT_LABEL}`}
          actions={actionsFor(info.row.original)}
        />
      ),
    }),
  ]);

  const empty = isFiltered ? (
    <FilteredEmpty description={PRODUCT_TAXES_TEXTS.filteredText} onClear={clearFilters} />
  ) : (
    <EmptyState
      icon={Package}
      title={PRODUCT_TAXES_TEXTS.emptyTitle}
      description={PRODUCT_TAXES_TEXTS.emptyText}
      action={
        canCreateProducts ? (
          <CreateLink href="/estoque/produtos/novo">{PRODUCT_TAXES_TEXTS.createProduct}</CreateLink>
        ) : null
      }
    />
  );

  return (
    <div className="flex flex-col">
      {header(headerCount(totalRows))}
      {!canReadProducts ? <InfoNotice className="mb-4">{PRODUCT_TAXES_TEXTS.noProductPermission}</InfoNotice> : null}
      {truncated ? <InfoNotice className="mb-4">{PRODUCT_TAXES_TEXTS.truncated}</InfoNotice> : null}
      <div className="mb-4">
        <FilterBar<{ fiscal: string | null }>
          search={
            <SearchInput
              value={values.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label={PRODUCT_TAXES_TEXTS.searchLabel}
              placeholder={PRODUCT_TAXES_TEXTS.searchPlaceholder}
            />
          }
          values={{ fiscal: values.fiscal }}
          onChange={(next) => setFilters({ fiscal: next.fiscal === "true" || next.fiscal === "false" ? next.fiscal : null })}
          renderFilters={(current, change) => (
            <FilterField kind="select">
              <FilterSelect
                label={PRODUCT_TAXES_TEXTS.filter}
                value={current.fiscal}
                onChange={(fiscal) => change({ fiscal })}
                options={[
                  { value: "false", label: PRODUCT_TAXES_TEXTS.withoutNcm },
                  { value: "true", label: PRODUCT_TAXES_TEXTS.withNcm },
                ]}
              />
            </FilterField>
          )}
          filterCount={1}
          activeCount={activeKeys.filter((key) => key !== "busca").length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<ProductTaxRow>
        caption={PRODUCT_TAXES_TEXTS.caption}
        columns={columns}
        data={searchStock && searched.isPending ? undefined : page}
        total={filtered.length}
        getRowId={(row) => row.productId}
        isPending={searchStock && searched.isPending}
        isFetching={taxes.isFetching || catalog.isFetching}
        error={searched.error}
        onRetry={() => void searched.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(row) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1 text-sm">
              {nameOf(row)}
              {kindOf(row) ? <span className="text-muted-foreground">{kindOf(row)}</span> : null}
              <span className="flex flex-wrap items-center gap-2">
                {row.ncm ? <Ncm value={row.ncm} /> : <MissingNcmBadge />}
                {row.unit ? <span>{row.unit}</span> : null}
              </span>
            </div>
            <RowActions label={`Ações de ${row.name ?? REMOVED_PRODUCT_LABEL}`} actions={actionsFor(row)} />
          </div>
        )}
      />
      <ProductTaxDialog open={dialogOpen} onOpenChange={setDialogOpen} target={target} />
    </div>
  );
}

export function ProductTaxesPage() {
  const canRead = useCan("product_tax:read");
  return canRead ? <ProductTaxesList /> : <ForbiddenState />;
}
