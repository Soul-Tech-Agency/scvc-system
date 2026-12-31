"use client";

import { CircleCheck, CircleSlash, Plus, Tractor } from "lucide-react";
import { parseAsStringLiteral } from "nuqs";
import { useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatCount } from "@/lib/formatters";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";

import { useMachines, useUpdateMachine, type Machine } from "../api/machines";
import { MACHINE_KIND_LABELS } from "../lib/labels";
import { historyPath, machinePayablesPath } from "../lib/paths";
import { MachineDialog } from "./machine-dialog";

export const MACHINES_TEXTS = {
  title: "Máquinas",
  description: "Os tratores, colheitadeiras e outras máquinas da fazenda.",
  create: "Nova máquina",
  caption: "Lista de máquinas",
  emptyTitle: "Nenhuma máquina cadastrada",
  emptyText: "Cadastre as máquinas da fazenda com o nome que vocês usam no dia a dia.",
  emptyCreate: "Cadastrar máquina",
  filteredText: "Nenhuma máquina corresponde à busca e à situação escolhidas.",
  deactivateText: "Ela continua na lista como inativa, e o histórico dela não muda. Você pode ativar de novo quando quiser.",
  activateText: "Ela volta a aparecer entre as máquinas ativas.",
  deactivated: "Máquina desativada.",
  activated: "Máquina ativada.",
};

const STATUSES = ["true", "false"] as const;

const STATUS_OPTIONS = [
  { value: "true", label: "Ativas" },
  { value: "false", label: "Inativas" },
] as const;

const machineFilters = { busca: searchParser, ativa: parseAsStringLiteral(STATUSES) };

type FilterValues = { ativa: (typeof STATUSES)[number] | null };

export function machineCountText(total: number): string {
  return total === 1 ? "1 máquina" : `${formatCount(total)} máquinas`;
}

function MachineBadge({ active }: { active: boolean }) {
  return active ? (
    <StatusBadge variant="success" icon={CircleCheck} label="Ativa" />
  ) : (
    <StatusBadge variant="secondary" icon={CircleSlash} label="Inativa" />
  );
}

function MachinesList() {
  const canCreate = useCan("field:create");
  const canUpdate = useCan("field:update");
  const canSeeTitles = useCan("title:read");
  const canSeeHistory = useCan("change_record:read");
  const { filters, setFilters, clearFilters, isFiltered } = useListFilters(machineFilters);
  const pagination = usePaginationParams();
  const machines = useMachines({
    ...pagination.apiParams,
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.ativa ? { active: filters.ativa === "true" } : {}),
  });
  const machinesError = usePageError(machines);
  const update = useUpdateMachine();
  const [dialog, setDialog] = useState<{ machine: Machine | null } | null>(null);
  const [toggling, setToggling] = useState<Machine | null>(null);

  if (isApiError(machinesError) && machinesError.status === 403) return <ForbiddenState />;

  const entries = (machine: Machine): MenuEntry[] => [
    ...(canUpdate
      ? [
          { kind: "action" as const, label: "Editar", onSelect: () => setDialog({ machine }) },
          {
            kind: "action" as const,
            label: machine.active ? "Desativar" : "Ativar",
            onSelect: () => setToggling(machine),
          },
        ]
      : []),
    ...(canSeeTitles
      ? [{ kind: "link" as const, label: "Ver contas desta máquina", href: machinePayablesPath(machine.id) }]
      : []),
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("machine", machine.id) }]
      : []),
  ];
  const menu = (machine: Machine) => {
    const items = entries(machine);
    return items.length > 0 ? <ActionsMenu label={`Ações da máquina ${machine.name}`} entries={items} /> : null;
  };

  const helper = createDataTableColumnHelper<Machine>();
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
      cell: (info) => MACHINE_KIND_LABELS[info.row.original.kind],
    }),
    helper.display({
      id: "identification",
      header: "Placa ou número de série",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => info.row.original.identification ?? "—",
    }),
    helper.display({
      id: "active",
      header: "Situação",
      cell: (info) => <MachineBadge active={info.row.original.active} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => menu(info.row.original),
    }),
  ]);

  const total = machines.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty description={MACHINES_TEXTS.filteredText} onClear={clearFilters} />
  ) : (
    <EmptyState
      icon={Tractor}
      title={MACHINES_TEXTS.emptyTitle}
      description={MACHINES_TEXTS.emptyText}
      action={
        canCreate ? (
          <Button type="button" onClick={() => setDialog({ machine: null })}>
            {MACHINES_TEXTS.emptyCreate}
          </Button>
        ) : null
      }
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={MACHINES_TEXTS.title}
        count={<ListCount text={total === undefined ? null : machineCountText(total)} />}
        description={MACHINES_TEXTS.description}
        primaryAction={
          canCreate ? (
            <Button type="button" className="max-sm:w-full" onClick={() => setDialog({ machine: null })}>
              <Plus aria-hidden="true" data-icon="inline-start" />
              {MACHINES_TEXTS.create}
            </Button>
          ) : null
        }
      />
      <div className="mb-4">
        <FilterBar<FilterValues>
          search={
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar máquinas"
              placeholder="Buscar pelo nome ou pela placa"
            />
          }
          values={{ ativa: filters.ativa }}
          onChange={(values) => setFilters(values)}
          renderFilters={(values, change) => (
            <FilterField kind="select">
              <FilterSelect
                label="Situação"
                allLabel="Todas"
                options={STATUS_OPTIONS}
                value={values.ativa}
                onChange={(next) => change({ ativa: STATUSES.find((status) => status === next) ?? null })}
              />
            </FilterField>
          )}
          filterCount={1}
          activeCount={filters.ativa ? 1 : 0}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<Machine>
        caption={MACHINES_TEXTS.caption}
        columns={columns}
        data={machines.data?.data}
        total={total}
        getRowId={(machine) => machine.id}
        isPending={machines.isPending}
        isFetching={machines.isFetching}
        error={machines.error}
        onRetry={() => void machines.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(machine) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1">
              <span className="pt-2.5 font-medium wrap-anywhere">{machine.name}</span>
              <span className="text-sm wrap-anywhere">
                {[MACHINE_KIND_LABELS[machine.kind], machine.identification].filter(Boolean).join(" · ")}
              </span>
              <MachineBadge active={machine.active} />
            </div>
            {menu(machine)}
          </div>
        )}
      />
      <MachineDialog
        open={dialog !== null}
        machine={dialog?.machine ?? null}
        onOpenChange={(open) => {
          if (!open) setDialog(null);
        }}
      />
      <ConfirmDialog
        open={toggling !== null}
        onOpenChange={(open) => {
          if (!open) setToggling(null);
        }}
        variant="default"
        title={toggling ? `${toggling.active ? "Desativar" : "Ativar"} a máquina ${toggling.name}?` : ""}
        description={toggling?.active === false ? MACHINES_TEXTS.activateText : MACHINES_TEXTS.deactivateText}
        confirmLabel={toggling?.active === false ? "Ativar" : "Desativar"}
        pendingLabel={toggling?.active === false ? "Ativando…" : "Desativando…"}
        onConfirm={async () => {
          if (!toggling) return;
          await update.mutateAsync({ id: toggling.id, body: { active: !toggling.active } });
          notify.success(toggling.active ? MACHINES_TEXTS.deactivated : MACHINES_TEXTS.activated);
        }}
      />
    </div>
  );
}

export function MachinesPage() {
  const canRead = useCan("field:read");
  return canRead ? <MachinesList /> : <ForbiddenState />;
}
