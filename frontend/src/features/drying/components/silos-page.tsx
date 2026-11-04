"use client";

import { Cylinder } from "lucide-react";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCount } from "@/lib/formatters";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";

import { SILOS_PAGE_SIZE, useSilos, useRemoveSilo, type Silo } from "../api/dryers";
import { auditHref } from "../lib/paths";
import { SILO_TEXTS, SiloDialog } from "./silo-dialog";
import { DryingNav } from "./drying-nav";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { CreateButton, FilteredEmpty, ListCount } from "@/components/shared/list-parts";

export const SILOS_TEXTS = {
  title: "Silos",
  description: "Os silos para onde vai o grão seco. A leitura de secagem diz em qual deles.",
  caption: "Lista de silos",
  emptyTitle: "Nenhum silo cadastrado",
  emptyDescription: "Cadastre os silos da cerealista para dizer, em cada leitura, para onde vai o grão seco.",
  filteredDescription: "Nenhum silo corresponde à busca. Confira o nome ou limpe a busca.",
  removeDescription:
    "Ele sai da lista e não aceita novas leituras. As leituras que já existem continuam, com o nome dele. Esta ação não pode ser desfeita.",
};

const PAGE_SIZES = [SILOS_PAGE_SIZE] as const;
const filters = { busca: searchParser };

function siloCountText(count: number): string {
  return count === 1 ? "1 silo" : `${formatCount(count)} silos`;
}

function useSiloActions() {
  const canUpdate = useCan("dryer:update");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("dryer:delete");
  return (silo: Silo, onRename: () => void, onRemove: () => void): MenuEntry[] => [
    ...(canUpdate ? [{ kind: "action" as const, label: "Renomear", onSelect: onRename }] : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("silo", silo.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: onRemove }] : []),
  ];
}

function SilosList() {
  const canCreate = useCan("dryer:create");
  const pagination = usePaginationParams();
  const { filters: values, setFilters, clearFilters, isFiltered } = useListFilters(filters);
  const silos = useSilos({ page: pagination.page, ...(values.busca ? { search: values.busca } : {}) });
  const remove = useRemoveSilo();
  const actionsFor = useSiloActions();
  const [dialogOpen, setDialogOpen] = useState(false);
  const [editing, setEditing] = useState<Silo | null>(null);
  const [removing, setRemoving] = useState<Silo | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isApiError(silos.error) && silos.error.status === 403) return <ForbiddenState />;

  const openCreate = () => {
    setEditing(null);
    setDialogOpen(true);
  };
  const menuLabel = (silo: Silo) => `Ações do silo ${silo.name}`;
  const rowActions = (silo: Silo) =>
    actionsFor(
      silo,
      () => {
        setEditing(silo);
        setDialogOpen(true);
      },
      () => {
        setRemoved(false);
        setRemoving(silo);
        setConfirming(true);
      },
    );

  const helper = createDataTableColumnHelper<Silo>();
  const columns = helper.columns([
    helper.display({ id: "name", header: "Nome", meta: { className: "whitespace-normal wrap-anywhere" }, cell: (info) => info.row.original.name }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <ActionsMenu label={menuLabel(info.row.original)} entries={rowActions(info.row.original)} />,
    }),
  ]);

  const total = silos.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty description={SILOS_TEXTS.filteredDescription} onClear={clearFilters} />
  ) : (
    <EmptyState
      icon={Cylinder}
      title={SILOS_TEXTS.emptyTitle}
      description={SILOS_TEXTS.emptyDescription}
      action={canCreate ? <CreateButton onClick={openCreate} className="max-sm:h-11 max-sm:w-full">Cadastrar silo</CreateButton> : null}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={SILOS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : siloCountText(total)} />}
        description={SILOS_TEXTS.description}
        primaryAction={canCreate ? <CreateButton onClick={openCreate} className="max-sm:h-11 max-sm:w-full">Novo silo</CreateButton> : null}
      />
      <DryingNav />
      <div className="mb-4">
        <FilterBar
          search={<SearchInput value={values.busca} onSearch={(busca) => setFilters({ busca: busca || null })} label="Buscar silos" placeholder="Buscar pelo nome" />}
          values={{}}
          onChange={() => undefined}
          filterCount={0}
          activeCount={0}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      {silos.isPending && !silos.data ? (
        <LoadingState rows={4} mobileRows={4} />
      ) : (
        <DataTable<Silo>
          caption={SILOS_TEXTS.caption}
          columns={columns}
          data={silos.data?.data}
          total={total}
          getRowId={(silo) => silo.id}
          isPending={silos.isPending}
          isFetching={silos.isFetching}
          error={silos.error}
          onRetry={() => void silos.refetch()}
          empty={empty}
          pagination={{ page: pagination.page, perPage: SILOS_PAGE_SIZE, onPageChange: pagination.setPage, onPerPageChange: () => undefined, pageSizes: PAGE_SIZES }}
          mobileRow={(silo) => (
            <div className="flex items-start justify-between gap-3">
              <span className="min-w-0 font-medium wrap-anywhere">{silo.name}</span>
              <ActionsMenu label={menuLabel(silo)} entries={rowActions(silo)} />
            </div>
          )}
        />
      )}
      <SiloDialog open={dialogOpen} onOpenChange={setDialogOpen} silo={editing} />
      <ConfirmDialog
        open={confirming && removing !== null}
        onOpenChange={setConfirming}
        title={`Remover o silo ${removing?.name ?? ""}?`}
        description={SILOS_TEXTS.removeDescription}
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
        onConfirm={async () => {
          if (!removing) return;
          try {
            await remove.mutateAsync(removing.id);
          } catch (error) {
            if (!isApiError(error) || error.status !== 404) throw error;
            setConfirming(false);
            void silos.refetch();
            return;
          }
          notify.success(SILO_TEXTS.removed);
          setRemoved(true);
        }}
      />
    </div>
  );
}

export function SilosPage() {
  const canRead = useCan("dryer:read");
  return canRead ? <SilosList /> : <ForbiddenState />;
}
