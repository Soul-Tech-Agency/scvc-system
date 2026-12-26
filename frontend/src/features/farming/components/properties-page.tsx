"use client";

import { MapPinned, Plus, SearchX } from "lucide-react";
import { useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { SectionNav } from "@/components/shared/section-nav";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCount } from "@/lib/formatters";
import { searchParser, useListFilters } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";

import { FILTER_PAGE_SIZE, useProperties, useRemoveProperty, type Property } from "../api/fields";
import { FIELD_PAGES, FIELD_PAGES_LABEL, historyPath, propertyFieldsPath } from "../lib/paths";
import { PropertyDialog } from "./property-dialog";

export const PROPERTIES_TEXTS = {
  title: "Propriedades",
  description:
    "As fazendas da empresa. Use só se você tem mais de uma; cada talhão pode dizer a qual delas pertence.",
  create: "Nova propriedade",
  caption: "Lista de propriedades",
  emptyTitle: "Nenhuma propriedade cadastrada",
  emptyText:
    "Você só precisa disto se a empresa tem mais de uma fazenda. Cadastre cada uma e diga, em cada talhão, a qual pertence.",
  emptyCreate: "Cadastrar propriedade",
  filteredText: "Nenhuma propriedade corresponde à busca. Confira o nome ou limpe a busca.",
  removeText:
    "Ela sai da lista de propriedades. Os talhões dela continuam, com o nome dela. Esta ação não pode ser desfeita.",
  removed: "Propriedade removida.",
};

export function propertyCountText(total: number): string {
  return total === 1 ? "1 propriedade" : `${formatCount(total)} propriedades`;
}

const filters = { busca: searchParser };

function PropertiesList() {
  const canCreate = useCan("field:create");
  const canUpdate = useCan("field:update");
  const canDelete = useCan("field:delete");
  const canSeeHistory = useCan("change_record:read");
  const { filters: values, setFilters, clearFilters, isFiltered } = useListFilters(filters);
  const properties = useProperties({ page: 1, per_page: FILTER_PAGE_SIZE, ...(values.busca ? { search: values.busca } : {}) });
  const propertiesError = usePageError(properties);
  const remove = useRemoveProperty();
  const [dialog, setDialog] = useState<{ property: Property | null } | null>(null);
  const [removing, setRemoving] = useState<Property | null>(null);

  if (isApiError(propertiesError) && propertiesError.status === 403) return <ForbiddenState />;

  const entries = (property: Property): MenuEntry[] => [
    ...(canUpdate ? [{ kind: "action" as const, label: "Renomear", onSelect: () => setDialog({ property }) }] : []),
    { kind: "link", label: "Ver talhões", href: propertyFieldsPath(property.id) },
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("property", property.id) }]
      : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: () => setRemoving(property) }] : []),
  ];
  const menu = (property: Property) => (
    <ActionsMenu label={`Ações da propriedade ${property.name}`} entries={entries(property)} />
  );

  const helper = createDataTableColumnHelper<Property>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => info.row.original.name,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => menu(info.row.original),
    }),
  ]);

  const createButton = canCreate ? (
    <Button type="button" className="max-sm:w-full" onClick={() => setDialog({ property: null })}>
      <Plus aria-hidden="true" data-icon="inline-start" />
      {PROPERTIES_TEXTS.create}
    </Button>
  ) : null;

  const total = properties.data?.meta.total;
  const empty = isFiltered ? (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado"
      description={PROPERTIES_TEXTS.filteredText}
      action={
        <Button type="button" variant="outline" onClick={clearFilters}>
          Limpar filtros
        </Button>
      }
    />
  ) : (
    <EmptyState
      icon={MapPinned}
      title={PROPERTIES_TEXTS.emptyTitle}
      description={PROPERTIES_TEXTS.emptyText}
      action={
        canCreate ? (
          <Button type="button" onClick={() => setDialog({ property: null })}>
            {PROPERTIES_TEXTS.emptyCreate}
          </Button>
        ) : null
      }
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={PROPERTIES_TEXTS.title}
        count={<span aria-live="polite">{total === undefined ? null : propertyCountText(total)}</span>}
        description={PROPERTIES_TEXTS.description}
        primaryAction={createButton}
      />
      <div className="mb-4">
        <SectionNav label={FIELD_PAGES_LABEL} links={FIELD_PAGES} />
      </div>
      <div className="mb-4">
        <FilterBar
          search={
            <SearchInput
              value={values.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar propriedades"
              placeholder="Buscar pelo nome"
            />
          }
          values={{}}
          onChange={() => undefined}
          renderFilters={() => null}
          filterCount={0}
          activeCount={0}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<Property>
        caption={PROPERTIES_TEXTS.caption}
        columns={columns}
        data={properties.data?.data}
        total={total}
        getRowId={(property) => property.id}
        isPending={properties.isPending}
        isFetching={properties.isFetching}
        error={properties.error}
        onRetry={() => void properties.refetch()}
        empty={empty}
        mobileRow={(property) => (
          <div className="flex items-start justify-between gap-3">
            <span className="min-w-0 pt-2.5 wrap-anywhere">{property.name}</span>
            {menu(property)}
          </div>
        )}
      />
      <PropertyDialog
        open={dialog !== null}
        property={dialog?.property ?? null}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
      />
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => {
          if (!open) setRemoving(null);
        }}
        title={removing ? `Remover a propriedade ${removing.name}?` : ""}
        description={PROPERTIES_TEXTS.removeText}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onConfirm={async () => {
          if (!removing) return;
          try {
            await remove.mutateAsync(removing.id);
          } catch (error) {
            if (isApiError(error) && error.status === 404) {
              void properties.refetch();
              return;
            }
            throw error;
          }
          notify.success(PROPERTIES_TEXTS.removed);
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function PropertiesPage() {
  const canRead = useCan("field:read");
  return canRead ? <PropertiesList /> : <ForbiddenState />;
}
