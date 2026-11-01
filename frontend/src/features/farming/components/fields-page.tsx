"use client";

import { LandPlot, SearchX } from "lucide-react";
import Link from "next/link";
import { parseAsString } from "nuqs";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Area } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { SectionNav } from "@/components/shared/section-nav";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCount } from "@/lib/formatters";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { useRef, useState } from "react";

import { useFields, usePropertyOptions, useRemoveField, type Field, type FieldListParams } from "../api/fields";
import {
  FIELD_PAGES,
  FIELD_PAGES_LABEL,
  fieldApplicationsPath,
  fieldPath,
  historyPath,
  newFieldPath,
} from "../lib/paths";

export const FIELDS_TEXTS = {
  title: "Talhões",
  description: "As áreas da fazenda. Cada aplicação, colheita e despesa é ligada a um talhão numa safra.",
  create: "Novo talhão",
  caption: "Lista de talhões",
  noProperty: "Sem propriedade",
  emptyTitle: "Nenhum talhão cadastrado",
  emptyText:
    "Cadastre os talhões da fazenda com a área de cada um. Depois, cada aplicação e cada colheita é ligada a um talhão, e você vê quanto cada um gastou e produziu.",
  emptyCreate: "Cadastrar talhão",
  filteredText:
    "Nenhum talhão corresponde à busca ou à propriedade escolhida. Confira o que você escolheu ou limpe os filtros.",
  removeText:
    "Ele sai da lista de talhões e não aceita mais plantio, aplicação nem colheita. O que já foi registrado nele continua no histórico e nos custos. Esta ação não pode ser desfeita.",
  removed: "Talhão removido.",
};

const WITHOUT_PROPERTY = "sem";

export function fieldCountText(total: number): string {
  return total === 1 ? "1 talhão" : `${formatCount(total)} talhões`;
}

const filters = { busca: searchParser, propriedade: parseAsString };

export function FieldRemoveDialog({
  field,
  onClose,
  onRemoved,
  onCloseAutoFocus,
}: {
  field: Pick<Field, "id" | "name"> | null;
  onClose: () => void;
  onRemoved: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveField();
  return (
    <ConfirmDialog
      open={field !== null}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
      title={field ? `Remover o talhão ${field.name}?` : ""}
      description={FIELDS_TEXTS.removeText}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      onConfirm={async () => {
        if (!field) return;
        try {
          await remove.mutateAsync(field.id);
        } catch (error) {
          if (isApiError(error) && error.status === 404) {
            onRemoved();
            return;
          }
          throw error;
        }
        notify.success(FIELDS_TEXTS.removed);
        onRemoved();
      }}
    />
  );
}

function FieldsList() {
  const canCreate = useCan("field:create");
  const canUpdate = useCan("field:update");
  const canDelete = useCan("field:delete");
  const canSeeApplications = useCan("field_application:read");
  const canSeeHistory = useCan("change_record:read");
  const pagination = usePaginationParams();
  const { filters: values, setFilters, clearFilters, activeKeys, isFiltered } = useListFilters(filters);
  const propertyOptions = usePropertyOptions(true);
  const [removing, setRemoving] = useState<Field | null>(null);
  const removed = useRef(false);
  const params: FieldListParams = {
    ...pagination.apiParams,
    ...(values.busca ? { search: values.busca } : {}),
    ...(values.propriedade === WITHOUT_PROPERTY
      ? { without_property: true }
      : values.propriedade
        ? { property_id: values.propriedade }
        : {}),
  };
  const fields = useFields(params);

  if (isApiError(fields.error) && fields.error.status === 403) return <ForbiddenState />;

  const properties = propertyOptions.data?.data ?? [];
  const entries = (field: Field): MenuEntry[] => [
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: fieldPath(field.id) },
    ...(canSeeApplications
      ? [{ kind: "link" as const, label: "Ver aplicações", href: fieldApplicationsPath(field.id) }]
      : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("field", field.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: () => setRemoving(field) }] : []),
  ];
  const menu = (field: Field) => <ActionsMenu label={`Ações do talhão ${field.name}`} entries={entries(field)} />;
  const propertyText = (field: Field) =>
    field.property_name ?? <span className="text-muted-foreground">{FIELDS_TEXTS.noProperty}</span>;

  const helper = createDataTableColumnHelper<Field>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Talhão",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => <TextLink href={fieldPath(info.row.original.id)}>{info.row.original.name}</TextLink>,
    }),
    helper.display({
      id: "property",
      header: "Propriedade",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => propertyText(info.row.original),
    }),
    helper.display({
      id: "area",
      header: "Área",
      meta: { align: "right" },
      cell: (info) => <Area m2={info.row.original.area_m2} variant="stacked" abbr />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => menu(info.row.original),
    }),
  ]);

  const createLink = (label: string) =>
    canCreate ? (
      <Button asChild className="max-sm:h-11 max-sm:w-full">
        <Link href={newFieldPath(values.propriedade && values.propriedade !== WITHOUT_PROPERTY ? values.propriedade : null)}>
          {label}
        </Link>
      </Button>
    ) : null;

  const total = fields.data?.meta.total;
  const empty = isFiltered ? (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado"
      description={FIELDS_TEXTS.filteredText}
      action={
        <Button type="button" variant="outline" onClick={clearFilters}>
          Limpar filtros
        </Button>
      }
    />
  ) : (
    <EmptyState
      icon={LandPlot}
      title={FIELDS_TEXTS.emptyTitle}
      description={FIELDS_TEXTS.emptyText}
      action={createLink(FIELDS_TEXTS.emptyCreate)}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={FIELDS_TEXTS.title}
        count={<span aria-live="polite">{total === undefined ? null : fieldCountText(total)}</span>}
        description={FIELDS_TEXTS.description}
        primaryAction={createLink(FIELDS_TEXTS.create)}
      />
      <div className="mb-4">
        <SectionNav label={FIELD_PAGES_LABEL} links={FIELD_PAGES} />
      </div>
      <div className="mb-4">
        <FilterBar<{ propriedade: string | null }>
          search={
            <SearchInput
              value={values.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar talhões"
              placeholder="Buscar pelo nome"
            />
          }
          values={{ propriedade: values.propriedade }}
          onChange={(next) => setFilters({ propriedade: next.propriedade })}
          renderFilters={(draft, change) =>
            properties.length > 0 ? (
              <FilterField kind="select">
                <FilterSelect
                  label="Propriedade"
                  allLabel="Todas"
                  allOptionLabel="Todas as propriedades"
                  options={[
                    { value: WITHOUT_PROPERTY, label: FIELDS_TEXTS.noProperty },
                    ...properties.map((property) => ({ value: property.id, label: property.name })),
                  ]}
                  value={draft.propriedade}
                  onChange={(propriedade) => change({ propriedade })}
                />
              </FilterField>
            ) : null
          }
          filterCount={properties.length > 0 ? 2 : 1}
          activeCount={activeKeys.length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<Field>
        caption={FIELDS_TEXTS.caption}
        columns={columns}
        data={fields.data?.data}
        total={total}
        getRowId={(field) => field.id}
        isPending={fields.isPending}
        isFetching={fields.isFetching}
        error={fields.error}
        onRetry={() => void fields.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(field) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <TextLink href={fieldPath(field.id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {field.name}
              </TextLink>
              {menu(field)}
            </div>
            <span className="text-sm text-muted-foreground">{field.property_name ?? FIELDS_TEXTS.noProperty}</span>
            <span className="text-sm">
              <Area m2={field.area_m2} variant="stacked" abbr />
            </span>
          </div>
        )}
      />
      <FieldRemoveDialog
        field={removing}
        onClose={() => setRemoving(null)}
        onRemoved={() => {
          removed.current = true;
          void fields.refetch();
        }}
        onCloseAutoFocus={(event) => {
          if (!removed.current) return;
          removed.current = false;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function FieldsPage() {
  const canRead = useCan("field:read");
  return canRead ? <FieldsList /> : <ForbiddenState />;
}
