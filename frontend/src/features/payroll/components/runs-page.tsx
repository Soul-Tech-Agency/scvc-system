"use client";

import { FileSpreadsheet, TriangleAlert, Upload } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { LoadingState } from "@/components/shared/loading-state";
import { MonthRangeFilter } from "@/components/shared/month-range-filter";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatMoney } from "@/lib/formatters";
import { currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { monthRange, useMonthPeriodParams, type MonthPeriodValue } from "@/lib/month-period";
import { usePaginationParams } from "@/lib/list-params";
import { useMediaQuery } from "@/lib/use-media-query";

import { useRuns, type RunSummary } from "../api/runs";
import type { RunListQuery, RunType } from "../api/types";
import { competenceDate, formatCompetence, monthOf } from "../lib/competence";
import { RUN_TYPES, RUN_TYPE_LABELS, payrollRunCountText } from "../lib/labels";
import {
  PAYROLL_IMPORT_PATH,
  PAYROLL_NEW_RUN_PATH,
  chargesPath,
  correctRunPath,
  newRunPath,
  reconciliationPath,
  runPath,
} from "../lib/paths";
import { PAYROLL_CREATE, PAYROLL_READ } from "../lib/permissions";
import { ReversedBadge, RunTypeBadge, TotalsBadge } from "./payroll-badges";
import { ReverseRunDialog, type ReverseTarget } from "./reverse-run-dialog";

const TABLET_QUERY = "(min-width: 768px) and (max-width: 1023px)";

export const RUNS_TEXTS = {
  title: "Folhas",
  description: "A folha que o contador calculou, registrada mês a mês. O sistema não recalcula.",
  caption: "Lista de folhas de pagamento",
  newRun: "Nova folha",
  importRun: "Importar",
  stripTitle: "Folhas que precisam de você",
  missing: (month: string) => `Falta a folha mensal de ${month}.`,
  record: "Registrar",
  differs: (count: number) =>
    count === 1 ? "1 folha com totais que não conferem." : `${count} folhas com totais que não conferem.`,
  emptyTitle: "Nenhuma folha registrada",
  emptyDescription:
    "Registre aqui a folha que o contador calculou, mês a mês, à mão ou importando uma planilha. O sistema guarda os números do contador; não recalcula.",
  filteredDescription:
    "Nenhuma folha corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  menu: (month: string) => `Ações da folha de ${month}`,
  view: "Ver folha",
  correct: "Corrigir (nova versão)",
  reconciliation: "Ver conciliação",
  charges: "Ver encargos",
  reverse: "Estornar folha",
  difference: (value: string) => `Dif. ${value}`,
  version: (number: number) => `v${number}`,
  employeeCount: (count: number) => (count === 1 ? "1 funcionário" : `${count} funcionários`),
};

const PAGE_SIZE = 20;
const PAGE_SIZES = [PAGE_SIZE] as const;
const DEFAULT_PRESET = "todos";

const runFilters = {
  tipo: parseAsStringLiteral(RUN_TYPES),
  competencia: parseAsString,
};

const TYPE_OPTIONS = RUN_TYPES.map((value) => ({ value, label: RUN_TYPE_LABELS[value] }));

type FilterValues = { months: MonthPeriodValue; tipo: RunType | null };

function competenceText(run: RunSummary): string {
  const month = formatCompetence(run.competence);
  return run.label ? `${month} · ${run.label}` : month;
}

function Difference({ run }: { run: RunSummary }) {
  if (run.totals_status !== "differs" || !run.reported) return null;
  const difference = Math.abs(run.totals.net - run.reported.net);
  return <span className="text-sm text-muted-foreground">{RUNS_TEXTS.difference(formatMoney(difference))}</span>;
}

function Situation({ run }: { run: RunSummary }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <TotalsBadge status={run.totals_status} />
      <Difference run={run} />
    </span>
  );
}

function RunsList() {
  const canCreate = useCan(PAYROLL_CREATE);
  const today = currentMonthInBrasilia();
  const pagination = usePaginationParams();
  const months = useMonthPeriodParams({ defaultPreset: DEFAULT_PRESET, allowAll: true });
  const [filters, setFilters] = useQueryStates(runFilters);
  const fixed = isYearMonth(filters.competencia) ? filters.competencia : null;
  const monthsValue: MonthPeriodValue = fixed ? { preset: "personalizado", from: fixed, to: fixed } : months.value;
  const range = monthRange(monthsValue, today);
  const query: RunListQuery = {
    page: pagination.page,
    per_page: PAGE_SIZE,
    ...(range.start ? { from: competenceDate(range.start) } : {}),
    ...(range.end ? { to: competenceDate(range.end) } : {}),
    ...(filters.tipo ? { run_type: filters.tipo } : {}),
  };
  const runs = useRuns(query);
  const isFiltered = filters.tipo !== null || monthsValue.preset !== DEFAULT_PRESET;
  const [reversing, setReversing] = useState<ReverseTarget | null>(null);
  const isTablet = useMediaQuery(TABLET_QUERY);

  if (isApiError(runs.error) && runs.error.status === 403) return <ForbiddenState />;

  const clearFilters = () => {
    void setFilters({ tipo: null, competencia: null });
    months.setValue({ preset: DEFAULT_PRESET, from: null, to: null });
    pagination.resetPage();
  };

  const entries = (run: RunSummary): MenuEntry[] => {
    const month = monthOf(run.competence);
    return [
      { kind: "link", label: RUNS_TEXTS.view, href: runPath(run.id) },
      ...(canCreate && !run.void ? [{ kind: "link" as const, label: RUNS_TEXTS.correct, href: correctRunPath(run.id) }] : []),
      ...(run.run_type === "monthly"
        ? [{ kind: "link" as const, label: RUNS_TEXTS.reconciliation, href: reconciliationPath(month) }]
        : []),
      { kind: "link", label: RUNS_TEXTS.charges, href: chargesPath(month) },
      ...(canCreate && !run.void
        ? [
            {
              kind: "destructive" as const,
              label: RUNS_TEXTS.reverse,
              onSelect: () => setReversing({ id: run.id, competence: run.competence, baseNumber: run.current_number }),
            },
          ]
        : []),
    ];
  };

  const helper = createDataTableColumnHelper<RunSummary>();
  const columns = helper.columns([
    helper.display({
      id: "competence",
      header: "Competência",
      cell: (info) => {
        const run = info.row.original;
        return (
          <span className="flex flex-col gap-1">
            <Link href={runPath(run.id)} className="font-medium tabular-nums underline-offset-4 hover:underline">
              {competenceText(run)}
            </Link>
            <span className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
              {RUNS_TEXTS.version(run.current_number)}
              {run.void ? <ReversedBadge /> : null}
            </span>
            <span className="text-sm text-muted-foreground tabular-nums lg:hidden">{RUNS_TEXTS.employeeCount(run.employees)}</span>
          </span>
        );
      },
    }),
    helper.display({ id: "type", header: "Tipo", cell: (info) => <RunTypeBadge runType={info.row.original.run_type} /> }),
    helper.display({
      id: "employees",
      header: "Funcionários",
      meta: { align: "right", className: "hidden lg:table-cell" },
      cell: (info) => <span className="tabular-nums">{info.row.original.employees}</span>,
    }),
    helper.display({
      id: "earnings",
      header: "Proventos",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.totals.earnings} />,
    }),
    helper.display({
      id: "deductions",
      header: "Descontos",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.totals.deductions} />,
    }),
    helper.display({
      id: "net",
      header: "Líquido",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.totals.net} />,
    }),
    helper.display({ id: "status", header: "Situação", cell: (info) => <Situation run={info.row.original} /> }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <ActionsMenu
          label={RUNS_TEXTS.menu(formatCompetence(info.row.original.competence))}
          entries={entries(info.row.original)}
        />
      ),
    }),
  ]);

  const createActions = canCreate ? (
    <div className="flex flex-col gap-2 sm:flex-row">
      <Button asChild variant="outline" className="max-sm:h-11 max-sm:w-full">
        <Link href={PAYROLL_IMPORT_PATH}>
          <Upload aria-hidden="true" />
          {RUNS_TEXTS.importRun}
        </Link>
      </Button>
      <CreateLink href={PAYROLL_NEW_RUN_PATH}>{RUNS_TEXTS.newRun}</CreateLink>
    </div>
  ) : null;

  const empty = isFiltered ? (
    <FilteredEmpty description={RUNS_TEXTS.filteredDescription} onClear={clearFilters} />
  ) : (
    <EmptyState
      icon={FileSpreadsheet}
      title={RUNS_TEXTS.emptyTitle}
      description={RUNS_TEXTS.emptyDescription}
      action={createActions}
    />
  );

  const meta = runs.data?.meta;
  const missing = canCreate ? (meta?.missing_competences ?? []) : [];
  const differs = meta?.counts.differs ?? 0;

  return (
    <div className="flex flex-col">
      <PageHeader
        title={RUNS_TEXTS.title}
        description={RUNS_TEXTS.description}
        count={<ListCount text={meta ? payrollRunCountText(meta.total) : null} />}
        primaryAction={createActions}
      />
      {missing.length > 0 || differs > 0 ? (
        <Alert variant="warning" role="status" className="mb-4">
          <TriangleAlert aria-hidden="true" />
          <AlertTitle>{RUNS_TEXTS.stripTitle}</AlertTitle>
          <AlertDescription>
            <ul className="flex flex-col gap-2">
              {missing.map((competence) => (
                <li key={competence} className="flex flex-wrap items-center gap-3">
                  <span>{RUNS_TEXTS.missing(formatCompetence(competence))}</span>
                  <Button asChild variant="outline" size="sm" className="text-foreground max-md:h-11">
                    <Link href={newRunPath(monthOf(competence))}>{RUNS_TEXTS.record}</Link>
                  </Button>
                </li>
              ))}
              {differs > 0 ? <li>{RUNS_TEXTS.differs(differs)}</li> : null}
            </ul>
          </AlertDescription>
        </Alert>
      ) : null}
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={{ months: monthsValue, tipo: filters.tipo }}
          onChange={(values) => {
            months.setValue(values.months);
            void setFilters({ tipo: values.tipo, competencia: null });
            pagination.resetPage();
          }}
          renderFilters={(values, change) => (
            <>
              <FilterField kind="period">
                <MonthRangeFilter
                  label="Competência"
                  allowAll
                  value={values.months}
                  onChange={(next) => change({ months: next })}
                />
              </FilterField>
              <FilterField kind="select">
                <FilterSelect
                  label="Tipo"
                  options={TYPE_OPTIONS}
                  value={values.tipo}
                  onChange={(next) => change({ tipo: TYPE_OPTIONS.find((option) => option.value === next)?.value ?? null })}
                />
              </FilterField>
            </>
          )}
          filterCount={2}
          activeCount={(filters.tipo ? 1 : 0) + (monthsValue.preset !== DEFAULT_PRESET ? 1 : 0)}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <ReverseRunDialog
        target={reversing}
        onOpenChange={(open) => {
          if (!open) setReversing(null);
        }}
        onRefresh={() => runs.refetch()}
      />
      {runs.isPending && !runs.data ? (
        <LoadingState rows={8} mobileRows={5} />
      ) : (
        // Only at 768-1023 px does the table scroll in its own region. A scroll container makes the DataTable's
        // sticky header stick inside it, over the first row (QA D5), so the header is static there and
        // no other width gets an overflow container at all. It is relative so the static header's sr-only
        // labels (position: absolute) stay inside its scroll instead of widening the page (QA D3b).
        <div
          role={isTablet ? "region" : undefined}
          aria-label={isTablet ? RUNS_TEXTS.caption : undefined}
          tabIndex={isTablet ? 0 : undefined}
          className={
            isTablet
              ? "relative min-w-0 overflow-x-auto rounded-lg focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring [&_th]:static"
              : undefined
          }
        >
          <DataTable<RunSummary>
            caption={RUNS_TEXTS.caption}
            columns={columns}
            data={runs.data?.data}
            total={meta?.total}
            getRowId={(run) => run.id}
            isPending={runs.isPending}
            isFetching={runs.isFetching}
            error={runs.error}
            onRetry={() => void runs.refetch()}
            empty={empty}
            pagination={{
              page: pagination.page,
              perPage: PAGE_SIZE,
              onPageChange: pagination.setPage,
              onPerPageChange: () => undefined,
              pageSizes: PAGE_SIZES,
            }}
            mobileRow={(run) => (
              <div className="flex items-start justify-between gap-3">
                <div className="flex min-w-0 flex-col gap-1">
                  <Link href={runPath(run.id)} className="font-medium tabular-nums underline-offset-4 hover:underline">
                    {competenceText(run)}
                  </Link>
                  <span className="text-sm text-muted-foreground">
                    {RUN_TYPE_LABELS[run.run_type]} · {RUNS_TEXTS.version(run.current_number)}
                  </span>
                  <span className="text-sm">
                    Líquido <Money value={run.totals.net} />
                  </span>
                  <Situation run={run} />
                </div>
                <ActionsMenu label={RUNS_TEXTS.menu(formatCompetence(run.competence))} entries={entries(run)} />
              </div>
            )}
          />
        </div>
      )}
    </div>
  );
}

export function RunsPage() {
  const canRead = useCan(PAYROLL_READ);
  return canRead ? <RunsList /> : <ForbiddenState />;
}
