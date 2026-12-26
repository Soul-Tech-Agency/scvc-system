"use client";

import { ListChecks } from "lucide-react";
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
import { CreateButton, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { phoneChips } from "@/lib/filter-chip-sources";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";

import { useRubrics, useSetRubricActive, type Rubric } from "../api/rubrics";
import type { ManagementCategory, RubricNature } from "../api/types";
import {
  MANAGEMENT_CATEGORIES,
  MANAGEMENT_CATEGORY_LABELS,
  RUBRIC_NATURES,
  RUBRIC_NATURE_LABELS,
  rubricCountText,
  runCountText,
} from "../lib/labels";
import { PAYROLL_READ, PAYROLL_UPDATE, PAYROLL_CREATE } from "../lib/permissions";
import { REFRESH_LABEL } from "../lib/conflict";
import { NatureBadge, RubricStateBadge } from "./payroll-badges";
import { RubricDialog } from "./rubric-dialog";
import { SettingsNav } from "./settings-nav";

export const RUBRICS_TEXTS = {
  title: "Folha",
  caption: "Rubricas da folha",
  create: "Nova rubrica",
  searchLabel: "Buscar rubricas",
  searchPlaceholder: "Buscar por código ou descrição",
  emptyTitle: "Nenhuma rubrica cadastrada",
  emptyDescription:
    "Cadastre os códigos que o contador usa na folha. Cada linha de uma folha aponta para uma rubrica.",
  filteredDescription: "Nenhuma rubrica corresponde aos filtros escolhidos.",
  menu: (code: string) => `Ações da rubrica ${code}`,
  edit: "Editar",
  deactivate: "Inativar",
  reactivate: "Reativar",
  deactivateTitle: (code: string) => `Inativar a rubrica ${code}?`,
  deactivateBody: "Ela deixa de aparecer nas novas folhas. As folhas já lançadas continuam como estão.",
  back: "Voltar",
  deactivated: "Rubrica inativada.",
  reactivated: "Rubrica reativada.",
  basesLabel: (bases: string[]) => (bases.length ? `Entra nas bases: ${bases.join(", ")}` : "Não entra em nenhuma base"),
};

const PAGE_SIZE = 20;
const PAGE_SIZES = [PAGE_SIZE] as const;
const STATUSES = ["ativas", "inativas", "todas"] as const;
type Status = (typeof STATUSES)[number];
const STATUS_LABELS: Record<Status, string> = { ativas: "Ativas", inativas: "Inativas", todas: "Todas" };

const rubricFilters = {
  busca: searchParser,
  natureza: parseAsStringLiteral(RUBRIC_NATURES),
  categoria: parseAsStringLiteral(MANAGEMENT_CATEGORIES),
  situacao: parseAsStringLiteral(STATUSES).withDefault("ativas"),
};

type FilterValues = { natureza: RubricNature | null; categoria: ManagementCategory | null; situacao: Status };

const NATURE_OPTIONS = RUBRIC_NATURES.map((value) => ({ value, label: RUBRIC_NATURE_LABELS[value] }));
const CATEGORY_OPTIONS = MANAGEMENT_CATEGORIES.map((value) => ({ value, label: MANAGEMENT_CATEGORY_LABELS[value] }));
const STATUS_OPTIONS = STATUSES.map((value) => ({ value, label: STATUS_LABELS[value] }));

function basesOf(rubric: Rubric): string[] {
  return [
    rubric.in_inss_base ? "INSS" : null,
    rubric.in_fgts_base ? "FGTS" : null,
    rubric.in_irrf_base ? "IRRF" : null,
  ].filter((base): base is string => base !== null);
}

function compareCodes(a: Rubric, b: Rubric): number {
  const numeric = /^\d+$/;
  if (numeric.test(a.code) && numeric.test(b.code)) return Number(a.code) - Number(b.code);
  return a.code.localeCompare(b.code, "pt-BR", { numeric: true });
}

function normalize(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLocaleLowerCase("pt-BR");
}

function Bases({ rubric }: { rubric: Rubric }) {
  const bases = basesOf(rubric);
  return (
    <span className="flex flex-wrap gap-1" aria-label={RUBRICS_TEXTS.basesLabel(bases)} role="group">
      {bases.length ? (
        bases.map((base) => (
          <Badge key={base} variant="outline" aria-hidden="true">
            {base}
          </Badge>
        ))
      ) : (
        <span aria-hidden="true">—</span>
      )}
    </span>
  );
}

function Description({ rubric }: { rubric: Rubric }) {
  return (
    <span className="flex flex-wrap items-center gap-2">
      <span className={rubric.active ? "wrap-anywhere" : "text-muted-foreground wrap-anywhere"}>{rubric.description}</span>
      {rubric.active ? null : <RubricStateBadge active={false} />}
    </span>
  );
}

function RubricsList() {
  const canCreate = useCan(PAYROLL_CREATE);
  const canUpdate = useCan(PAYROLL_UPDATE);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, isFiltered, activeKeys } = useListFilters(rubricFilters);
  const rubrics = useRubrics();
  const rubricsError = usePageError(rubrics);
  const setActive = useSetRubricActive();
  const [dialog, setDialog] = useState<{ open: boolean; rubric: Rubric | null }>({ open: false, rubric: null });
  const [deactivating, setDeactivating] = useState<Rubric | null>(null);

  if (isApiError(rubricsError) && rubricsError.status === 403) return <ForbiddenState />;

  const search = normalize(filters.busca);
  const visible = (rubrics.data ?? [])
    .filter((rubric) => {
      if (filters.situacao === "ativas" && !rubric.active) return false;
      if (filters.situacao === "inativas" && rubric.active) return false;
      if (filters.natureza && rubric.nature !== filters.natureza) return false;
      if (filters.categoria && rubric.management_category !== filters.categoria) return false;
      if (search && !normalize(`${rubric.code} ${rubric.description}`).includes(search)) return false;
      return true;
    })
    .sort(compareCodes);
  const page = visible.slice((pagination.page - 1) * PAGE_SIZE, pagination.page * PAGE_SIZE);
  const hasAny = (rubrics.data ?? []).length > 0;

  const openCreate = () => setDialog({ open: true, rubric: null });
  const freshest = (rubric: Rubric) => rubrics.data?.find((each) => each.id === rubric.id) ?? rubric;

  const reactivate = async (rubric: Rubric) => {
    try {
      await setActive.mutateAsync({ rubric: freshest(rubric), active: true });
      notify.success(RUBRICS_TEXTS.reactivated);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const entries = (rubric: Rubric): MenuEntry[] =>
    canUpdate
      ? [
          { kind: "action", label: RUBRICS_TEXTS.edit, onSelect: () => setDialog({ open: true, rubric: freshest(rubric) }) },
          rubric.active
            ? { kind: "action", label: RUBRICS_TEXTS.deactivate, onSelect: () => setDeactivating(rubric) }
            : { kind: "action", label: RUBRICS_TEXTS.reactivate, onSelect: () => void reactivate(rubric) },
        ]
      : [];

  const helper = createDataTableColumnHelper<Rubric>();
  const columns = helper.columns([
    helper.display({
      id: "code",
      header: "Código",
      cell: (info) => <span className="font-mono tabular-nums">{info.row.original.code}</span>,
    }),
    helper.display({
      id: "description",
      header: "Descrição",
      meta: { className: "whitespace-normal" },
      cell: (info) => <Description rubric={info.row.original} />,
    }),
    helper.display({ id: "nature", header: "Natureza", cell: (info) => <NatureBadge nature={info.row.original.nature} /> }),
    helper.display({ id: "bases", header: "Entra em", cell: (info) => <Bases rubric={info.row.original} /> }),
    helper.display({
      id: "category",
      header: "Categoria",
      cell: (info) => MANAGEMENT_CATEGORY_LABELS[info.row.original.management_category],
    }),
    helper.display({
      id: "usage",
      header: "Uso",
      meta: { align: "right" },
      cell: (info) => <span className="tabular-nums">{runCountText(info.row.original.usage_count)}</span>,
    }),
    ...(canUpdate
      ? [
          helper.display({
            id: "actions",
            header: "Ações",
            meta: { align: "right", hiddenHeader: true },
            cell: (info) => (
              <ActionsMenu label={RUBRICS_TEXTS.menu(info.row.original.code)} entries={entries(info.row.original)} />
            ),
          }),
        ]
      : []),
  ]);

  const empty =
    isFiltered && hasAny ? (
      <FilteredEmpty description={RUBRICS_TEXTS.filteredDescription} onClear={clearFilters} />
    ) : (
      <EmptyState
        icon={ListChecks}
        title={RUBRICS_TEXTS.emptyTitle}
        description={RUBRICS_TEXTS.emptyDescription}
        action={canCreate ? <CreateButton onClick={openCreate}>{RUBRICS_TEXTS.create}</CreateButton> : null}
      />
    );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={RUBRICS_TEXTS.title}
        count={<ListCount text={rubrics.data ? rubricCountText(visible.length) : null} />}
        primaryAction={canCreate ? <CreateButton onClick={openCreate}>{RUBRICS_TEXTS.create}</CreateButton> : null}
      />
      <SettingsNav />
      <div className="mb-4">
        <FilterBar<FilterValues>
          search={
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label={RUBRICS_TEXTS.searchLabel}
              placeholder={RUBRICS_TEXTS.searchPlaceholder}
            />
          }
          values={{ natureza: filters.natureza, categoria: filters.categoria, situacao: filters.situacao }}
          onChange={(values) => setFilters(values)}
          renderFilters={(values, change) => (
            <>
              <FilterField kind="select">
                <FilterSelect
                  label="Natureza"
                  options={NATURE_OPTIONS}
                  value={values.natureza}
                  onChange={(next) => change({ natureza: NATURE_OPTIONS.find((option) => option.value === next)?.value ?? null })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Categoria"
                  options={CATEGORY_OPTIONS}
                  value={values.categoria}
                  onChange={(next) =>
                    change({ categoria: CATEGORY_OPTIONS.find((option) => option.value === next)?.value ?? null })
                  }
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Situação"
                  options={STATUS_OPTIONS}
                  value={values.situacao}
                  onChange={(next) =>
                    change({ situacao: STATUS_OPTIONS.find((option) => option.value === next)?.value ?? "ativas" })
                  }
                />
              </FilterField>
            </>
          )}
          chips={phoneChips([
            {
              key: "natureza",
              label: "Natureza",
              value: filters.natureza ? RUBRIC_NATURE_LABELS[filters.natureza] : null,
              onRemove: () => setFilters({ natureza: null }),
            },
            {
              key: "categoria",
              label: "Categoria",
              value: filters.categoria ? MANAGEMENT_CATEGORY_LABELS[filters.categoria] : null,
              onRemove: () => setFilters({ categoria: null }),
            },
            {
              key: "situacao",
              label: "Situação",
              value: filters.situacao === "ativas" ? null : STATUS_LABELS[filters.situacao],
              onRemove: () => setFilters({ situacao: null }),
            },
          ])}
          filterCount={3}
          activeCount={activeKeys.filter((key) => key !== "busca").length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      {rubrics.isPending ? (
        <LoadingState rows={8} mobileRows={6} />
      ) : (
        <DataTable<Rubric>
          caption={RUBRICS_TEXTS.caption}
          columns={columns}
          data={page}
          total={visible.length}
          getRowId={(rubric) => rubric.id}
          isPending={rubrics.isPending}
          isFetching={rubrics.isFetching}
          error={rubrics.error}
          onRetry={() => void rubrics.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: PAGE_SIZE,
            onPageChange: pagination.setPage,
            onPerPageChange: () => undefined,
            pageSizes: PAGE_SIZES,
          }}
          mobileRow={(rubric) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <span className="flex flex-wrap items-center gap-2 font-medium">
                  <span className="font-mono tabular-nums">{rubric.code}</span>
                  <Description rubric={rubric} />
                </span>
                <span className="text-sm text-muted-foreground">{RUBRICS_TEXTS.basesLabel(basesOf(rubric))}</span>
                <span className="text-sm text-muted-foreground">
                  {MANAGEMENT_CATEGORY_LABELS[rubric.management_category]} · {runCountText(rubric.usage_count)}
                </span>
              </div>
              <div className="flex flex-col items-end gap-2">
                <ActionsMenu label={RUBRICS_TEXTS.menu(rubric.code)} entries={entries(rubric)} />
                <NatureBadge nature={rubric.nature} />
              </div>
            </div>
          )}
        />
      )}
      <RubricDialog
        open={dialog.open}
        onOpenChange={(open) => setDialog((current) => ({ ...current, open }))}
        rubric={dialog.rubric}
      />
      <ConfirmDialog
        open={deactivating !== null}
        onOpenChange={(open) => {
          if (!open) setDeactivating(null);
        }}
        title={RUBRICS_TEXTS.deactivateTitle(deactivating?.code ?? "")}
        description={RUBRICS_TEXTS.deactivateBody}
        cancelLabel={RUBRICS_TEXTS.back}
        confirmLabel={RUBRICS_TEXTS.deactivate}
        pendingLabel="Inativando…"
        codes={["conflict", "rubric_inactive"]}
        codeHints={{
          conflict: (
            <Button type="button" variant="outline" className="mt-2 text-foreground" onClick={() => void rubrics.refetch()}>
              {REFRESH_LABEL}
            </Button>
          ),
        }}
        onConfirm={async () => {
          if (!deactivating) return;
          await setActive.mutateAsync({ rubric: freshest(deactivating), active: false });
          notify.success(RUBRICS_TEXTS.deactivated);
        }}
      />
    </div>
  );
}

export function RubricsPage() {
  const canRead = useCan(PAYROLL_READ);
  return canRead ? <RubricsList /> : <ForbiddenState />;
}
