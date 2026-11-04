"use client";

import { Package } from "lucide-react";
import { parseAsString } from "nuqs";
import { useState } from "react";

import {
  DataTable,
  createDataTableColumnHelper,
} from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { EMPTY_VALUE } from "@/lib/formatters";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import {
  categoryLabel,
  productCategory,
  productCategoryText,
  subcategoryLabel,
} from "@/lib/product-categories";
import type { Product, ProductListParams } from "@/lib/records/products";
import { isProductUnit, productUnitSymbol } from "@/lib/units";

import { useProducts } from "../api/products";
import { UNIT_NAMES, productCountText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { RemoveProductDialog } from "./remove-dialogs";
import { RowActions, type RowAction } from "./row-actions";
import { CategoryFilter, SubcategoryFilter } from "./stock-filters";
import { TextLink } from "@/components/shared/text-link";
import { ALL_HARVESTS_PARAM } from "@/lib/default-harvest";

const productFilters = {
  busca: searchParser,
  categoria: parseAsString,
  tipo: parseAsString,
};

type FilterValues = { categoria: string | null; tipo: string | null };

function typeText(product: Product): string {
  return product.subcategory ? subcategoryLabel(product.category, product.subcategory) : EMPTY_VALUE;
}

function UnitText({ unit }: { unit: string }) {
  const symbol = productUnitSymbol(unit);
  if (!symbol || !isProductUnit(unit)) return <>{unit}</>;
  return <abbr title={UNIT_NAMES[unit]} className="no-underline">{symbol}</abbr>;
}

function subcategoryFilterLabel(category: string | null): string {
  return category && productCategory(category)?.typeLabel === "Cultura" ? "Cultura" : "Tipo";
}

function useProductActions() {
  const canUpdate = useCan("product:update");
  const canSeeBalances = useCan("stock_balance:read");
  const canSeeMovements = useCan("movement:read");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("product:delete");
  return (product: Product, onRemove: () => void): RowAction[] => [
    { label: canUpdate ? "Editar" : "Ver", href: `/estoque/produtos/${product.id}` },
    ...(canSeeBalances
      ? [{ label: "Ver saldos", href: `/estoque/saldos?produto=${product.id}&safra=${ALL_HARVESTS_PARAM}` }]
      : []),
    ...(canSeeMovements
      ? [{ label: "Ver movimentos", href: `/estoque/movimentos?produto=${product.id}&safra=${ALL_HARVESTS_PARAM}` }]
      : []),
    ...(canSeeHistory
      ? [
          {
            label: "Ver histórico",
            href: `/auditoria/alteracoes?entidade=product&registro=${product.id}`,
          },
        ]
      : []),
    ...(canDelete ? [{ label: "Remover", onSelect: onRemove, destructive: true as const }] : []),
  ];
}

function ProductsList() {
  const canCreate = useCan("product:create");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, isFiltered, activeKeys } =
    useListFilters(productFilters);
  const params: ProductListParams = {
    ...pagination.apiParams,
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.categoria ? { category: filters.categoria } : {}),
    ...(filters.tipo ? { subcategory: filters.tipo } : {}),
  };
  const products = useProducts(params);
  const actionsFor = useProductActions();
  const [removing, setRemoving] = useState<Product | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(products.error)) return <ForbiddenState />;

  const askRemove = (product: Product) => {
    setRemoved(false);
    setRemoving(product);
    setConfirming(true);
  };

  const helper = createDataTableColumnHelper<Product>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <TextLink href={`/estoque/produtos/${info.row.original.id}`}>
          {info.row.original.name}
        </TextLink>
      ),
    }),
    helper.display({
      id: "category",
      header: "Categoria",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col">
          <span>{categoryLabel(info.row.original.category)}</span>
          <span className="text-muted-foreground lg:hidden">{typeText(info.row.original)}</span>
        </span>
      ),
    }),
    helper.display({
      id: "type",
      header: "Tipo",
      meta: { className: "whitespace-normal max-lg:hidden" },
      cell: (info) => typeText(info.row.original),
    }),
    helper.display({
      id: "unit",
      header: "Unidade",
      cell: (info) => <UnitText unit={info.row.original.unit} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions
          name={info.row.original.name}
          actions={actionsFor(info.row.original, () => askRemove(info.row.original))}
        />
      ),
    }),
  ]);

  const total = products.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty
      description="Nenhum produto corresponde à busca ou aos filtros escolhidos. Confira o que você digitou ou limpe os filtros."
      onClear={clearFilters}
    />
  ) : (
    <EmptyState
      icon={Package}
      title="Nenhum produto cadastrado"
      description="Cadastre o que a companhia guarda ou usa: grãos, sementes, adubo, defensivos, combustível, peças. Sem produto não há como registrar estoque."
      action={
        canCreate ? <CreateLink href="/estoque/produtos/novo">Cadastrar produto</CreateLink> : null
      }
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Produtos"
        count={<ListCount text={total === undefined ? null : productCountText(total)} />}
        primaryAction={
          canCreate ? <CreateLink href="/estoque/produtos/novo">Novo produto</CreateLink> : null
        }
      />
      <div className="mb-4">
        <FilterBar<FilterValues>
          search={
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar produtos"
              placeholder="Buscar por nome"
            />
          }
          values={{ categoria: filters.categoria, tipo: filters.tipo }}
          onChange={(values) =>
            setFilters({
              categoria: values.categoria,
              tipo: values.categoria === filters.categoria ? values.tipo : null,
            })
          }
          renderFilters={(values, change) => (
            <>
              <FilterField kind="combobox">
                <CategoryFilter
                  value={values.categoria}
                  onChange={(categoria) => change({ categoria, tipo: null })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <SubcategoryFilter
                  category={values.categoria}
                  label={subcategoryFilterLabel(values.categoria)}
                  value={values.tipo}
                  onChange={(tipo) => change({ tipo })}
                />
              </FilterField>
            </>
          )}
          filterCount={2}
          activeCount={activeKeys.filter((key) => key !== "busca").length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<Product>
        caption="Lista de produtos"
        columns={columns}
        data={products.data?.data}
        total={total}
        getRowId={(product) => product.id}
        isPending={products.isPending}
        isFetching={products.isFetching}
        error={products.error}
        onRetry={() => void products.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(product) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1">
              <TextLink href={`/estoque/produtos/${product.id}`} className="self-start">
                {product.name}
              </TextLink>
              <span className="text-sm text-muted-foreground">
                {productCategoryText(product.category, product.subcategory)}
              </span>
              <span className="text-sm">
                <UnitText unit={product.unit} />
              </span>
            </div>
            <RowActions name={product.name} actions={actionsFor(product, () => askRemove(product))} />
          </div>
        )}
      />
      <RemoveProductDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => {
          setConfirming(false);
          void products.refetch();
        }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function ProductsPage() {
  const canRead = useCan("product:read");
  return canRead ? <ProductsList /> : <ForbiddenState />;
}
