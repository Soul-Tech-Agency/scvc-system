"use client";

import { Repeat } from "lucide-react";
import { parseAsString } from "nuqs";
import { useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { CreateLink, FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { SectionNav } from "@/components/shared/section-nav";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { phoneChips } from "@/lib/filter-chip-sources";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";

import { useRoutines, type Routine } from "../api/routines";
import {
  NEW_ROUTINE_PATH,
  ROUTINE_PAGES,
  ROUTINE_PAGES_LABEL,
  auditHref,
  itemCountText,
  placeText,
  routineCountText,
  routineHref,
  runsOfRoutineHref,
} from "../lib/labels";
import { recurrenceText } from "../lib/routines";
import { useAreaChips } from "./area-chips";
import { AreaSelect, SectorSelect } from "./area-select";
import { RemoveRoutineDialog } from "./remove-routine-dialog";
import { ResponsibleFilter, currentResponsibleParamsOf, useResponsibleFilterName } from "./responsible-filter";
import { FirstResponsibles } from "./responsible-names";

export const ROUTINES_TEXTS = {
  emptyTitle: "Nenhuma rotina cadastrada",
  empty:
    "Rotinas são o trabalho que se repete todo dia ou toda semana, com uma lista de itens para marcar. Cada pessoa vê as suas em Hoje.",
  filteredEmpty: "Nenhuma rotina corresponde aos filtros. Confira o que você escolheu ou limpe os filtros.",
};

const routineFilters = { area: parseAsString, setor: parseAsString, responsavel: parseAsString };

type FilterValues = { area: string | null; setor: string | null; responsavel: string | null };

function useRoutineEntries() {
  const canUpdate = useCan("routine:update");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("routine:delete");
  return (routine: Routine, onRemove: () => void): MenuEntry[] => [
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: routineHref(routine.id) },
    { kind: "link", label: "Ver execuções", href: runsOfRoutineHref(routine.id) },
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("routine", routine.id) }] : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: onRemove }] : []),
  ];
}

function RoutinesList() {
  const canCreate = useCan("routine:create");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys, isFiltered } = useListFilters(routineFilters);
  const entriesFor = useRoutineEntries();
  const areaChips = useAreaChips(filters, (patch) => setFilters(patch));
  const responsibleName = useResponsibleFilterName(filters.responsavel);
  const [target, setTarget] = useState<Routine | null>(null);
  const [removing, setRemoving] = useState(false);
  const [removed, setRemoved] = useState(false);
  const routines = useRoutines({
    ...pagination.apiParams,
    ...(filters.area ? { area_id: filters.area } : {}),
    ...(filters.setor ? { sector_id: filters.setor } : {}),
    ...currentResponsibleParamsOf(filters.responsavel),
  });
  const routinesError = usePageError(routines);

  if (isForbidden(routinesError)) return <ForbiddenState />;

  const total = routines.data?.meta.total;
  const values: FilterValues = { area: filters.area, setor: filters.setor, responsavel: filters.responsavel };
  const actions = (routine: Routine) => (
    <ActionsMenu
      label={`Ações da rotina ${routine.title}`}
      entries={entriesFor(routine, () => {
        setRemoved(false);
        setTarget(routine);
        setRemoving(true);
      })}
    />
  );

  const helper = createDataTableColumnHelper<Routine>();
  const columns = helper.columns([
    helper.display({
      id: "title",
      header: "Rotina",
      meta: { className: "whitespace-normal" },
      cell: (info) => <TextLink href={routineHref(info.row.original.id)}>{info.row.original.title}</TextLink>,
    }),
    helper.display({
      id: "place",
      header: "Área · Setor",
      meta: { className: "whitespace-normal" },
      cell: (info) => placeText(info.row.original),
    }),
    helper.display({
      id: "responsibles",
      header: "Responsáveis",
      meta: { className: "whitespace-normal" },
      cell: (info) => <FirstResponsibles people={info.row.original.responsibles} />,
    }),
    helper.display({
      id: "recurrence",
      header: "Quando",
      meta: { className: "whitespace-normal" },
      cell: (info) => recurrenceText(info.row.original.recurrence),
    }),
    helper.display({
      id: "items",
      header: "Itens",
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => info.row.original.items.length,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => actions(info.row.original),
    }),
  ]);

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Rotinas"
        count={total === undefined ? undefined : routineCountText(total)}
        primaryAction={canCreate ? <CreateLink href={NEW_ROUTINE_PATH}>Nova rotina</CreateLink> : null}
      />
      <SectionNav label={ROUTINE_PAGES_LABEL} links={ROUTINE_PAGES} />
      <FoundAnnouncement
        text={isFiltered && total !== undefined && !routines.isFetching ? routineCountText(total) : ""}
      />
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={values}
          onChange={(next) => setFilters(next)}
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="select">
                <AreaSelect variant="filter" value={draft.area} onChange={(area) => change({ area, setor: null })} />
              </FilterField>
              <FilterField kind="select">
                <SectorSelect
                  variant="filter"
                  areaId={draft.area}
                  value={draft.setor}
                  onChange={(setor) => change({ setor })}
                />
              </FilterField>
              <FilterField kind="combobox">
                <ResponsibleFilter
                  offersFormer={false}
                  value={draft.responsavel}
                  onChange={(responsavel) => change({ responsavel })}
                />
              </FilterField>
            </>
          )}
          chips={[
            ...areaChips.map((chip) => ({ ...chip, show: "phone" as const })),
            ...phoneChips([
              {
                key: "responsavel",
                label: "Responsável",
                value: responsibleName,
                onRemove: () => setFilters({ responsavel: null }),
              },
            ]),
          ]}
          filterCount={3}
          activeCount={activeKeys.length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<Routine>
        caption="Lista de rotinas"
        columns={columns}
        data={routines.data?.data}
        total={total}
        getRowId={(routine) => routine.id}
        isPending={routines.isPending}
        isFetching={routines.isFetching}
        error={routines.error}
        onRetry={() => void routines.refetch()}
        empty={
          isFiltered ? (
            <FilteredEmpty description={ROUTINES_TEXTS.filteredEmpty} onClear={clearFilters} />
          ) : (
            <EmptyState
              icon={Repeat}
              title={ROUTINES_TEXTS.emptyTitle}
              description={ROUTINES_TEXTS.empty}
              action={canCreate ? <CreateLink href={NEW_ROUTINE_PATH}>Cadastrar rotina</CreateLink> : null}
            />
          )
        }
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(routine) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1">
              <TextLink href={routineHref(routine.id)} className="inline-flex min-h-11 items-center">
                {routine.title}
              </TextLink>
              <span className="text-sm text-muted-foreground">{placeText(routine)}</span>
              <span className="text-sm text-muted-foreground">
                <FirstResponsibles people={routine.responsibles} />
                {` · ${recurrenceText(routine.recurrence)} · ${itemCountText(routine.items.length)}`}
              </span>
            </div>
            {actions(routine)}
          </div>
        )}
      />
      <RemoveRoutineDialog
        routine={target}
        open={removing}
        onOpenChange={setRemoving}
        onRemoved={() => setRemoved(true)}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function RoutinesPage() {
  const canRead = useCan("routine:read");
  return canRead ? <RoutinesList /> : <ForbiddenState />;
}
