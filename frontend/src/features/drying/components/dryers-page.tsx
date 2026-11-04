"use client";

import { Flame } from "lucide-react";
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

import { DRYERS_PAGE_SIZE, useDryers, useRemoveDryer, type Dryer } from "../api/dryers";
import { temperatureNames } from "../lib/labels";
import { auditHref, dryerShiftsHref } from "../lib/paths";
import { DRYER_TEXTS, DryerDialog } from "./dryer-dialog";
import { DryingNav } from "./drying-nav";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { CreateButton, FilteredEmpty, ListCount } from "@/components/shared/list-parts";

export const DRYERS_TEXTS = {
  title: "Secadores",
  description: "Os secadores da cerealista. Cada turno de secagem é feito num deles.",
  caption: "Lista de secadores",
  emptyTitle: "Nenhum secador cadastrado",
  emptyDescription: "Cadastre cada secador da cerealista. Os turnos de secagem e as leituras são feitos num secador.",
  filteredDescription: "Nenhum secador corresponde à busca. Confira o nome ou limpe a busca.",
  removeDescription:
    "Ele sai da lista e não aceita novos turnos. Os turnos e as leituras que já existem continuam, com o nome dele. Esta ação não pode ser desfeita.",
};

const PAGE_SIZES = [DRYERS_PAGE_SIZE] as const;
const filters = { busca: searchParser };

function dryerCountText(count: number): string {
  return count === 1 ? "1 secador" : `${formatCount(count)} secadores`;
}

function temperaturesText(dryer: Dryer): string {
  return temperatureNames(dryer.temperature_names).join(" · ");
}

function useDryerActions() {
  const canUpdate = useCan("dryer:update");
  const canSeeShifts = useCan("drying_shift:read");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("dryer:delete");
  return (dryer: Dryer, onEdit: () => void, onRemove: () => void): MenuEntry[] => [
    ...(canUpdate ? [{ kind: "action" as const, label: "Editar", onSelect: onEdit }] : []),
    ...(canSeeShifts ? [{ kind: "link" as const, label: "Ver turnos", href: dryerShiftsHref(dryer.id) }] : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("dryer", dryer.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: onRemove }] : []),
  ];
}

function DryersList() {
  const canCreate = useCan("dryer:create");
  const pagination = usePaginationParams();
  const { filters: values, setFilters, clearFilters, isFiltered } = useListFilters(filters);
  const dryers = useDryers({ page: pagination.page, ...(values.busca ? { search: values.busca } : {}) });
  const remove = useRemoveDryer();
  const actionsFor = useDryerActions();
  const [dialogOpen, setDialogOpen] = useState(false);
  const [editing, setEditing] = useState<Dryer | null>(null);
  const [removing, setRemoving] = useState<Dryer | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isApiError(dryers.error) && dryers.error.status === 403) return <ForbiddenState />;

  const openCreate = () => {
    setEditing(null);
    setDialogOpen(true);
  };
  const menuLabel = (dryer: Dryer) => `Ações do secador ${dryer.name}`;
  const rowActions = (dryer: Dryer) =>
    actionsFor(
      dryer,
      () => {
        setEditing(dryer);
        setDialogOpen(true);
      },
      () => {
        setRemoved(false);
        setRemoving(dryer);
        setConfirming(true);
      },
    );

  const helper = createDataTableColumnHelper<Dryer>();
  const columns = helper.columns([
    helper.display({ id: "name", header: "Nome", meta: { className: "whitespace-normal wrap-anywhere" }, cell: (info) => info.row.original.name }),
    helper.display({ id: "temperatures", header: "Temperaturas na ficha", meta: { className: "whitespace-normal" }, cell: (info) => temperaturesText(info.row.original) }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <ActionsMenu label={menuLabel(info.row.original)} entries={rowActions(info.row.original)} />,
    }),
  ]);

  const total = dryers.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty description={DRYERS_TEXTS.filteredDescription} onClear={clearFilters} />
  ) : (
    <EmptyState
      icon={Flame}
      title={DRYERS_TEXTS.emptyTitle}
      description={DRYERS_TEXTS.emptyDescription}
      action={canCreate ? <CreateButton onClick={openCreate} className="max-sm:h-11 max-sm:w-full">Cadastrar secador</CreateButton> : null}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={DRYERS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : dryerCountText(total)} />}
        description={DRYERS_TEXTS.description}
        primaryAction={canCreate ? <CreateButton onClick={openCreate} className="max-sm:h-11 max-sm:w-full">Novo secador</CreateButton> : null}
      />
      <DryingNav />
      <div className="mb-4">
        <FilterBar
          search={<SearchInput value={values.busca} onSearch={(busca) => setFilters({ busca: busca || null })} label="Buscar secadores" placeholder="Buscar pelo nome" />}
          values={{}}
          onChange={() => undefined}
          filterCount={0}
          activeCount={0}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      {dryers.isPending && !dryers.data ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : (
        <DataTable<Dryer>
          caption={DRYERS_TEXTS.caption}
          columns={columns}
          data={dryers.data?.data}
          total={total}
          getRowId={(dryer) => dryer.id}
          isPending={dryers.isPending}
          isFetching={dryers.isFetching}
          error={dryers.error}
          onRetry={() => void dryers.refetch()}
          empty={empty}
          pagination={{ page: pagination.page, perPage: DRYERS_PAGE_SIZE, onPageChange: pagination.setPage, onPerPageChange: () => undefined, pageSizes: PAGE_SIZES }}
          mobileRow={(dryer) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <span className="font-medium wrap-anywhere">{dryer.name}</span>
                <span className="text-sm text-muted-foreground">{temperaturesText(dryer)}</span>
              </div>
              <ActionsMenu label={menuLabel(dryer)} entries={rowActions(dryer)} />
            </div>
          )}
        />
      )}
      <DryerDialog open={dialogOpen} onOpenChange={setDialogOpen} dryer={editing} />
      <ConfirmDialog
        open={confirming && removing !== null}
        onOpenChange={setConfirming}
        title={`Remover o secador ${removing?.name ?? ""}?`}
        description={DRYERS_TEXTS.removeDescription}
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
            void dryers.refetch();
            return;
          }
          notify.success(DRYER_TEXTS.removed);
          setRemoved(true);
        }}
      />
    </div>
  );
}

export function DryersPage() {
  const canRead = useCan("dryer:read");
  return canRead ? <DryersList /> : <ForbiddenState />;
}
