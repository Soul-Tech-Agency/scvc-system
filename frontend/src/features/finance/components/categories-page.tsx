"use client";

import { Tags } from "lucide-react";
import { parseAsStringLiteral } from "nuqs";
import { useState } from "react";

import {
  DataTable,
  createDataTableColumnHelper,
} from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { FilterField } from "@/components/shared/filter-field";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";

import { CATEGORY_PAGE_SIZE, useCategories, type Category } from "../api/categories";
import {
  CATEGORY_KINDS,
  CATEGORY_KIND_PLURALS,
  categoryCountText,
  type CategoryKind,
} from "../lib/labels";
import { useHidesPay } from "../lib/hidden-pay";
import { isForbidden } from "../lib/page-errors";
import { categoryTitlesPath, historyPath } from "../lib/paths";
import { CategoryDialog } from "./category-dialog";
import { CategoryKindBadge, SystemCategoryBadge } from "./finance-badges";
import { CreateButton, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { RemoveCategoryDialog } from "./remove-category-dialog";
import { RowActions, type RowAction } from "./row-actions";

const PAGE_SIZES = [CATEGORY_PAGE_SIZE] as const;

export const CATEGORIES_TEXTS = {
  title: "Categorias",
  caption: "Lista de categorias",
  description:
    "Para que serve cada conta e cada lançamento.",
  filteredDescription: "Nenhuma categoria corresponde ao tipo escolhido.",
  emptyTitle: "Nenhuma categoria cadastrada",
  usedBySystem: "Usada pelo sistema.",
};

const categoryFilters = { tipo: parseAsStringLiteral(CATEGORY_KINDS) };

const KIND_OPTIONS = CATEGORY_KINDS.map((kind) => ({ value: kind, label: CATEGORY_KIND_PLURALS[kind] }));

type FilterValues = { tipo: CategoryKind | null };

function useCategoryActions() {
  const canUpdate = useCan("category:update");
  const canSeeTitles = useCan("title:read");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("category:delete");
  return (category: Category, onRename: () => void, onRemove: () => void): RowAction[] => [
    ...(canUpdate ? [{ kind: "select" as const, label: "Renomear", onSelect: onRename }] : []),
    ...(canSeeTitles
      ? [
          {
            kind: "link" as const,
            label: "Ver contas desta categoria",
            href: categoryTitlesPath(category.id, category.kind),
          },
        ]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("category", category.id) }]
      : []),
    ...(canDelete
      ? [
          {
            kind: "destructive" as const,
            label: "Remover",
            onSelect: onRemove,
            disabledHint: category.system_key ? CATEGORIES_TEXTS.usedBySystem : null,
          },
        ]
      : []),
  ];
}

function CategoriesList() {
  const canCreate = useCan("category:create");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, isFiltered, activeKeys } =
    useListFilters(categoryFilters);
  const categories = useCategories({
    page: pagination.page,
    per_page: CATEGORY_PAGE_SIZE,
    ...(filters.tipo ? { kind: filters.tipo } : {}),
  });
  const hidesPay = useHidesPay();
  const rows = categories.data?.data.filter((category) => !hidesPay || !category.is_payroll);
  const categoriesError = usePageError(categories);
  const actionsFor = useCategoryActions();
  const [dialogOpen, setDialogOpen] = useState(false);
  const [editing, setEditing] = useState<Category | null>(null);
  const [removing, setRemoving] = useState<Category | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(categoriesError)) return <ForbiddenState />;

  const openCreate = () => {
    setEditing(null);
    setDialogOpen(true);
  };

  const openRename = (category: Category) => {
    setEditing(category);
    setDialogOpen(true);
  };

  const askRemove = (category: Category) => {
    setRemoved(false);
    setRemoving(category);
    setConfirming(true);
  };

  const menuLabel = (category: Category) => `Ações da categoria ${category.name}`;
  const rowActions = (category: Category) =>
    actionsFor(
      category,
      () => openRename(category),
      () => askRemove(category),
    );

  const helper = createDataTableColumnHelper<Category>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => info.row.original.name,
    }),
    helper.display({
      id: "kind",
      header: "Tipo",
      cell: (info) => <CategoryKindBadge kind={info.row.original.kind} />,
    }),
    helper.display({
      id: "origin",
      header: "Origem",
      cell: (info) => (info.row.original.system_key ? <SystemCategoryBadge /> : null),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions label={menuLabel(info.row.original)} actions={rowActions(info.row.original)} />
      ),
    }),
  ]);

  const total =
    categories.data && rows ? categories.data.meta.total - (categories.data.data.length - rows.length) : undefined;
  const empty = isFiltered ? (
    <FilteredEmpty description={CATEGORIES_TEXTS.filteredDescription} onClear={clearFilters} />
  ) : (
    <EmptyState
      icon={Tags}
      title={CATEGORIES_TEXTS.emptyTitle}
      description={CATEGORIES_TEXTS.description}
      action={canCreate ? <CreateButton onClick={openCreate}>Nova categoria</CreateButton> : null}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={CATEGORIES_TEXTS.title}
        count={<ListCount text={total === undefined ? null : categoryCountText(total)} />}
        description={CATEGORIES_TEXTS.description}
        primaryAction={
          canCreate ? <CreateButton onClick={openCreate}>Nova categoria</CreateButton> : null
        }
      />
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={{ tipo: filters.tipo }}
          onChange={(values) => setFilters(values)}
          renderFilters={(values, change) => (
            <FilterField kind="select">
              <FilterSelect
                label="Tipo"
                options={KIND_OPTIONS}
                value={values.tipo}
                onChange={(next) =>
                  change({ tipo: KIND_OPTIONS.find((option) => option.value === next)?.value ?? null })
                }
              />
            </FilterField>
          )}
          filterCount={1}
          activeCount={activeKeys.length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      {categories.isPending && !categories.data ? (
        <LoadingState rows={6} mobileRows={5} />
      ) : (
        <DataTable<Category>
          caption={CATEGORIES_TEXTS.caption}
          columns={columns}
          data={rows}
          total={total}
          getRowId={(category) => category.id}
          isPending={categories.isPending}
          isFetching={categories.isFetching}
          error={categories.error}
          onRetry={() => void categories.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: CATEGORY_PAGE_SIZE,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: PAGE_SIZES,
          }}
          mobileRow={(category) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <span className="font-medium wrap-anywhere">{category.name}</span>
                <span className="flex flex-wrap items-center gap-2">
                  <CategoryKindBadge kind={category.kind} />
                  {category.system_key ? <SystemCategoryBadge /> : null}
                </span>
              </div>
              <RowActions label={menuLabel(category)} actions={rowActions(category)} />
            </div>
          )}
        />
      )}
      <CategoryDialog
        open={dialogOpen}
        onOpenChange={setDialogOpen}
        category={editing}
        defaultKind={filters.tipo}
      />
      <RemoveCategoryDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => {
          setConfirming(false);
          void categories.refetch();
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

export function CategoriesPage() {
  const canRead = useCan("category:read");
  return canRead ? <CategoriesList /> : <ForbiddenState />;
}
