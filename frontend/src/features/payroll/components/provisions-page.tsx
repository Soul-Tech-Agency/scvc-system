"use client";

import { useQuery } from "@tanstack/react-query";
import Link from "next/link";
import { Info, PiggyBank } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useId, useRef } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorState } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { CreateLink, FilteredEmpty } from "@/components/shared/list-parts";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { addMonths, currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import { useChargeProfiles, type ChargeProfile } from "../api/charge-profiles";
import { runKeys } from "../api/keys";
import { useProvisions, type ProvisionBalance } from "../api/provisions";
import { fetchRuns } from "../api/runs";
import type { RunListQuery, RunSummaryData } from "../api/types";
import { competenceDate, formatCompetence, monthOf } from "../lib/competence";
import { newRunPath } from "../lib/paths";
import { PAYROLL_CREATE, PAYROLL_READ } from "../lib/permissions";
import { CompetenceSelect } from "./competence-select";
import { ProfileBadge } from "./payroll-badges";
import { BalanceMoney, NegativeBadge, SignedMoney, thirteenthOf, vacationOf } from "./provision-parts";
import { ProvisionStatementSheet } from "./provision-statement-sheet";
import { ScrollTable } from "./scroll-table";

export const PROVISIONS_TEXTS = {
  title: "Provisões",
  balanceAt: (month: string) => `Saldo no fim de ${month}`,
  profileOf: (month: string) => `perfil de encargos de ${month}`,
  figuresTitle: (month: string) => `Totais das provisões em ${month}`,
  vacation: "Férias",
  thirteenth: "13º",
  total: "Total",
  provisionedInMonth: "Provisionado no mês",
  caption: (month: string) => `Saldo das provisões em ${month}`,
  search: "Buscar funcionário",
  searchPlaceholder: "Buscar funcionário",
  show: "Mostrar",
  showOptions: { com_saldo: "Com saldo", todos: "Todos", negativo: "Saldo negativo" },
  columns: {
    employee: "Funcionário",
    vacation: "Férias (c/ encargos)",
    thirteenth: "13º (c/ encargos)",
    total: "Total",
    month: "No mês",
    status: "Situação",
  },
  removed: "Funcionário removido",
  removedHint: "Este funcionário foi removido do cadastro.",
  terminated: "Desligado",
  noMonthlyRun: (month: string) =>
    `Ainda não há folha mensal de ${month}. Os saldos são os do fim do último mês com folha; nada foi provisionado em ${month}.`,
  open: (name: string) => `Ver extrato de ${name}`,
  viewStatement: "Ver extrato",
  emptyTitle: (month: string) => `Nenhuma provisão até ${month}`,
  emptyDescription: "As provisões nascem da folha mensal. Registre a folha para ver os saldos.",
  record: "Registrar folha",
  filteredDescription: "Nenhum funcionário corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
};

const SHOW_VALUES = ["com_saldo", "todos", "negativo"] as const;
type Show = (typeof SHOW_VALUES)[number];

const provisionParams = {
  competencia: parseAsString,
  busca: parseAsString,
  mostrar: parseAsStringLiteral(SHOW_VALUES),
  funcionario: parseAsString,
};

const LATEST_MONTHLY: RunListQuery = { page: 1, per_page: 1, run_type: "monthly" };

export function accruesProvisions(runs: readonly RunSummaryData[]): boolean {
  return runs.some((run) => run.run_type === "monthly" && !run.void);
}

function monthRunsQuery(competence: string): RunListQuery {
  const date = competenceDate(competence);
  return { from: date, to: date, page: 1, per_page: 100 };
}

function useMissingMonthlyRun(competence: string | null): boolean {
  const query = monthRunsQuery(competence ?? "");
  const runs = useQuery({
    queryKey: runKeys.list(query),
    queryFn: ({ signal }) => fetchRuns(query, signal),
    enabled: competence !== null,
  });
  return runs.isSuccess && !accruesProvisions(runs.data.data);
}

export function isNegative(row: ProvisionBalance): boolean {
  return vacationOf(row.balance) < 0 || thirteenthOf(row.balance) < 0;
}

function isRemoved(row: ProvisionBalance): boolean {
  return row.employee_purged || row.employee_name === null;
}

export function provisionNameOf(row: ProvisionBalance): string {
  return row.employee_purged || row.employee_name === null ? PROVISIONS_TEXTS.removed : row.employee_name;
}

export function isTerminatedBy(row: ProvisionBalance, competence: string): boolean {
  return row.terminated_on !== null && monthOf(row.terminated_on) <= competence;
}

function sortRows(rows: readonly ProvisionBalance[]): ProvisionBalance[] {
  const present = rows
    .filter((row) => !isRemoved(row))
    .sort((a, b) => (a.employee_name ?? "").localeCompare(b.employee_name ?? "", "pt-BR"));
  return [...present, ...rows.filter(isRemoved)];
}

function normalized(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
}

function matches(row: ProvisionBalance, show: Show, search: string): boolean {
  if (show === "com_saldo" && vacationOf(row.balance) === 0 && thirteenthOf(row.balance) === 0) return false;
  if (show === "negativo" && !isNegative(row)) return false;
  if (search === "") return true;
  return normalized(provisionNameOf(row)).includes(normalized(search));
}

function sum(rows: readonly ProvisionBalance[], pick: (row: ProvisionBalance) => number): number {
  return rows.reduce((total, row) => total + pick(row), 0);
}

function profileFor(profiles: readonly ChargeProfile[] | undefined, month: string): ChargeProfile | null {
  return (
    profiles?.find((profile) => {
      if (profile.superseded) return false;
      const to = profile.valid_to ? monthOf(profile.valid_to) : null;
      return monthOf(profile.valid_from) <= month && (to === null || month <= to);
    }) ?? null
  );
}

function useLatestMonthlyCompetence(enabled: boolean): { month: string | null; settled: boolean } {
  const latest = useQuery({
    queryKey: runKeys.list(LATEST_MONTHLY),
    queryFn: ({ signal }) => fetchRuns(LATEST_MONTHLY, signal),
    enabled,
  });
  const first = latest.data?.data[0];
  return { month: first ? monthOf(first.competence) : null, settled: latest.isSuccess || latest.isError };
}

function Figures({ rows, month }: { rows: readonly ProvisionBalance[]; month: string }) {
  const headingId = useId();
  const figures = [
    { label: PROVISIONS_TEXTS.vacation, value: sum(rows, (row) => vacationOf(row.balance)) },
    { label: PROVISIONS_TEXTS.thirteenth, value: sum(rows, (row) => thirteenthOf(row.balance)) },
    { label: PROVISIONS_TEXTS.total, value: sum(rows, (row) => row.balance.total) },
    { label: PROVISIONS_TEXTS.provisionedInMonth, value: sum(rows, (row) => row.month.total) },
  ];
  return (
    <section aria-labelledby={headingId} className="mb-6">
      <h2 id={headingId} className="sr-only">
        {PROVISIONS_TEXTS.figuresTitle(month)}
      </h2>
      <dl className="flex flex-col gap-4 sm:flex-row sm:flex-wrap sm:gap-8">
        {figures.map((figure) => (
          <div key={figure.label} className="flex flex-col gap-1">
            <dt className="text-sm text-muted-foreground">{figure.label}</dt>
            <dd className="text-lg font-semibold">
              <BalanceMoney value={figure.value} />
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function Name({ row, competence }: { row: ProvisionBalance; competence: string }) {
  if (isRemoved(row)) {
    return (
      <span className="text-muted-foreground" title={PROVISIONS_TEXTS.removedHint}>
        {PROVISIONS_TEXTS.removed}
        <span className="sr-only"> {PROVISIONS_TEXTS.removedHint}</span>
      </span>
    );
  }
  return (
    <>
      {row.employee_name}
      {isTerminatedBy(row, competence) ? (
        <span className="font-normal text-muted-foreground max-md:block md:ms-2">
          <span className="sr-only">, </span>
          {PROVISIONS_TEXTS.terminated}
        </span>
      ) : null}
    </>
  );
}

function ProvisionsTable({
  rows,
  month,
  competence,
  onOpen,
}: {
  rows: readonly ProvisionBalance[];
  month: string;
  competence: string;
  onOpen: (row: ProvisionBalance, trigger: HTMLElement) => void;
}) {
  return (
    <ScrollTable label={PROVISIONS_TEXTS.caption(month)}>
      <TableCaption className="sr-only">{PROVISIONS_TEXTS.caption(month)}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">{PROVISIONS_TEXTS.columns.employee}</TableHead>
          <TableHead scope="col" className="text-right">
            {PROVISIONS_TEXTS.columns.vacation}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {PROVISIONS_TEXTS.columns.thirteenth}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {PROVISIONS_TEXTS.columns.total}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {PROVISIONS_TEXTS.columns.month}
          </TableHead>
          <TableHead scope="col">{PROVISIONS_TEXTS.columns.status}</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row) => (
          <TableRow
            key={row.employee_id}
            className="cursor-pointer"
            onClick={(event) => onOpen(row, event.currentTarget)}
          >
            <TableCell>
              <button
                type="button"
                className="text-left font-medium underline-offset-4 hover:underline focus-visible:underline"
                aria-label={PROVISIONS_TEXTS.open(provisionNameOf(row))}
                onClick={(event) => {
                  event.stopPropagation();
                  onOpen(row, event.currentTarget);
                }}
              >
                <Name row={row} competence={competence} />
              </button>
            </TableCell>
            <TableCell className="text-right">
              <BalanceMoney value={vacationOf(row.balance)} />
            </TableCell>
            <TableCell className="text-right">
              <BalanceMoney value={thirteenthOf(row.balance)} />
            </TableCell>
            <TableCell className="text-right">
              <BalanceMoney value={row.balance.total} />
            </TableCell>
            <TableCell className="text-right">
              <SignedMoney value={row.month.total} />
            </TableCell>
            <TableCell>{isNegative(row) ? <NegativeBadge /> : null}</TableCell>
          </TableRow>
        ))}
      </TableBody>
      <TableFooter>
        <TableRow>
          <TableHead scope="row">{PROVISIONS_TEXTS.total}</TableHead>
          <TableCell className="text-right">
            <BalanceMoney value={sum(rows, (row) => vacationOf(row.balance))} />
          </TableCell>
          <TableCell className="text-right">
            <BalanceMoney value={sum(rows, (row) => thirteenthOf(row.balance))} />
          </TableCell>
          <TableCell className="text-right">
            <BalanceMoney value={sum(rows, (row) => row.balance.total)} />
          </TableCell>
          <TableCell className="text-right">
            <SignedMoney value={sum(rows, (row) => row.month.total)} />
          </TableCell>
          <TableCell />
        </TableRow>
      </TableFooter>
    </ScrollTable>
  );
}

function ProvisionBlocks({
  rows,
  month,
  competence,
  onOpen,
}: {
  rows: readonly ProvisionBalance[];
  month: string;
  competence: string;
  onOpen: (row: ProvisionBalance, trigger: HTMLElement) => void;
}) {
  return (
    <ul aria-label={PROVISIONS_TEXTS.caption(month)} className="flex flex-col gap-3">
      {rows.map((row) => (
        <li key={row.employee_id} className="relative flex flex-col gap-2 rounded-lg border p-4">
          <span className="flex flex-wrap items-center justify-between gap-2 font-medium">
            <Name row={row} competence={competence} />
            {isNegative(row) ? <NegativeBadge /> : null}
          </span>
          <dl className="grid grid-cols-[1fr_auto] gap-x-4 gap-y-1 text-sm">
            <dt className="text-muted-foreground">{PROVISIONS_TEXTS.vacation}</dt>
            <dd className="text-right">
              <BalanceMoney value={vacationOf(row.balance)} />
            </dd>
            <dt className="text-muted-foreground">{PROVISIONS_TEXTS.thirteenth}</dt>
            <dd className="text-right">
              <BalanceMoney value={thirteenthOf(row.balance)} />
            </dd>
            <dt className="text-muted-foreground">{PROVISIONS_TEXTS.total}</dt>
            <dd className="text-right font-medium">
              <BalanceMoney value={row.balance.total} />
            </dd>
            <dt className="text-muted-foreground">{PROVISIONS_TEXTS.provisionedInMonth}</dt>
            <dd className="text-right">
              <SignedMoney value={row.month.total} />
            </dd>
          </dl>
          <button
            type="button"
            className="self-start text-sm text-primary underline-offset-4 after:absolute after:inset-0 hover:underline focus-visible:underline"
            aria-label={PROVISIONS_TEXTS.open(provisionNameOf(row))}
            onClick={(event) => onOpen(row, event.currentTarget)}
          >
            {PROVISIONS_TEXTS.viewStatement}
          </button>
        </li>
      ))}
    </ul>
  );
}

function ShowSelect({ value, onChange }: { value: Show; onChange: (value: Show) => void }) {
  const id = useId();
  return (
    <div className="flex items-center gap-2">
      <Label htmlFor={id} className="shrink-0">
        {PROVISIONS_TEXTS.show}
      </Label>
      <Select
        value={value}
        onValueChange={(next) => onChange(SHOW_VALUES.find((option) => option === next) ?? "com_saldo")}
      >
        <SelectTrigger id={id} className="w-44 max-md:h-11">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {SHOW_VALUES.map((option) => (
            <SelectItem key={option} value={option}>
              {PROVISIONS_TEXTS.showOptions[option]}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}

function ProvisionsView() {
  const canCreate = useCan(PAYROLL_CREATE);
  const wide = useMediaQuery("(min-width: 768px)", true);
  const [params, setParams] = useQueryStates(provisionParams);
  const explicit = isYearMonth(params.competencia) ? params.competencia : null;
  const latest = useLatestMonthlyCompetence(explicit === null);
  const competence = explicit ?? (latest.settled ? (latest.month ?? addMonths(currentMonthInBrasilia(), -1)) : null);
  const provisions = useProvisions(competence ? competenceDate(competence) : null);
  const missingMonthlyRun = useMissingMonthlyRun(competence);
  const profiles = useChargeProfiles();
  const trigger = useRef<HTMLElement | null>(null);
  const show: Show = params.mostrar ?? "com_saldo";
  const search = params.busca ?? "";

  if (isApiError(provisions.error) && provisions.error.status === 403) return <ForbiddenState />;

  const month = competence ? formatCompetence(competenceDate(competence)) : "";
  const all = sortRows(provisions.data ?? []);
  const shown = all.filter((row) => matches(row, show, search));
  const profile = competence ? profileFor(profiles.data, competence) : null;
  const opened = params.funcionario;
  const stale = provisions.isPlaceholderData;
  const openedRow = all.find((row) => row.employee_id === opened);

  const open = (row: ProvisionBalance, element: HTMLElement) => {
    trigger.current = element;
    void setParams({ funcionario: row.employee_id });
  };

  const clearFilters = () => void setParams({ busca: null, mostrar: null });

  const header = (
    <PageHeader
      title={PROVISIONS_TEXTS.title}
      actions={
        competence ? (
          <CompetenceSelect
            value={competence}
            onChange={(next) => void setParams({ competencia: next, funcionario: null })}
          />
        ) : null
      }
    />
  );

  if (!competence || (provisions.isPending && !provisions.data)) {
    return (
      <div className="flex flex-col">
        {header}
        <LoadingState rows={6} mobileRows={4} />
      </div>
    );
  }

  if (provisions.isError) {
    return (
      <div className="flex flex-col">
        {header}
        <ErrorState headingLevel={2} onRetry={() => void provisions.refetch()} />
      </div>
    );
  }

  return (
    <div className="flex flex-col">
      {header}
      <div className={cn("flex flex-col", stale && "opacity-60")} aria-busy={stale || undefined}>
        <p className="mb-4 flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
          <span>
            {[
              PROVISIONS_TEXTS.balanceAt(month),
              profile ? PROVISIONS_TEXTS.profileOf(formatCompetence(profile.valid_from)) : null,
            ]
              .filter(Boolean)
              .join(" · ")}
          </span>
          {profile && !profile.confirmed ? <ProfileBadge confirmed={false} /> : null}
        </p>
        {all.length === 0 ? (
          <EmptyState
            icon={PiggyBank}
            title={PROVISIONS_TEXTS.emptyTitle(month)}
            description={PROVISIONS_TEXTS.emptyDescription}
            action={canCreate ? <CreateLink href={newRunPath(competence)}>{PROVISIONS_TEXTS.record}</CreateLink> : null}
          />
        ) : (
          <>
            {missingMonthlyRun ? (
              <Alert variant="info" role="status" className="mb-4">
                <Info aria-hidden="true" />
                <AlertDescription className="flex flex-col items-start gap-2">
                  <p>{PROVISIONS_TEXTS.noMonthlyRun(month)}</p>
                  {canCreate ? (
                    <Link href={newRunPath(competence)} className="font-medium text-foreground underline underline-offset-4">
                      {PROVISIONS_TEXTS.record}
                    </Link>
                  ) : null}
                </AlertDescription>
              </Alert>
            ) : null}
            <Figures rows={all} month={month} />
            <div className="mb-4 flex flex-col gap-3 md:flex-row md:items-center">
              <SearchInput
                value={search}
                onSearch={(next) => void setParams({ busca: next === "" ? null : next })}
                label={PROVISIONS_TEXTS.search}
                placeholder={PROVISIONS_TEXTS.searchPlaceholder}
                className="md:w-72"
              />
              <ShowSelect value={show} onChange={(next) => void setParams({ mostrar: next === "com_saldo" ? null : next })} />
            </div>
            {shown.length === 0 ? (
              <FilteredEmpty description={PROVISIONS_TEXTS.filteredDescription} onClear={clearFilters} />
            ) : wide ? (
              <ProvisionsTable rows={shown} month={month} competence={competence} onOpen={open} />
            ) : (
              <ProvisionBlocks rows={shown} month={month} competence={competence} onOpen={open} />
            )}
          </>
        )}
      </div>
      <ProvisionStatementSheet
        employeeId={opened}
        name={openedRow && !isRemoved(openedRow) ? openedRow.employee_name : null}
        removed={openedRow ? isRemoved(openedRow) : false}
        competence={competence}
        onClose={() => void setParams({ funcionario: null })}
        returnFocus={trigger}
      />
    </div>
  );
}

export function ProvisionsPage() {
  const canRead = useCan(PAYROLL_READ);
  return canRead ? <ProvisionsView /> : <ForbiddenState />;
}
