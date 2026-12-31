"use client";

import { CalendarClock, ChevronDown, ChevronLeft, ChevronRight, TriangleAlert } from "lucide-react";
import { parseAsString, useQueryState } from "nuqs";
import { useState } from "react";

import { DateInput } from "@/components/shared/date-input";
import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Duration, EmptyValue } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";
import { isCalendarDate } from "@/lib/validators";

import { EMPLOYEES_PAGE_SIZE, useEmployees, type Employee } from "../api/employees";
import { useTimeSheetDay, type AbsenceKind, type DayEmployee, type DayToCheck } from "../api/time-clock";
import { ABSENCE_KINDS } from "../lib/expected-hours";
import { NEW_EMPLOYEE_PATH, REMOVED_PERSON, employeeCountText, employeeHref, employeeTimeHref, nameOf } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { TO_CHECK_MARKS, addDays, marksOf, pairText, spokenPair, todayIn, weekdayLong } from "../lib/time";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { DayPunchesSheet } from "./day-punches-sheet";
import { DaySituationBadge } from "./expected-hours";
import { CreateLink } from "@/components/shared/list-parts";
import { PunchDialog, type PunchAction } from "./punch-dialogs";
import { KindBadge, MarkBadges } from "./staff-badges";
import { TextLink } from "@/components/shared/text-link";

const STRIP_LIMIT = 5;

type Selected = { employeeId: string; employeeName: string };

function employeeName(row: { employee_name: string | null }): string {
  return row.employee_name ?? REMOVED_PERSON;
}

const CHECK_TEXTS: Readonly<Record<DayToCheck["reasons"][number], { reason: string; hint: string | null }>> = {
  long_pair: { reason: "jornada com mais de 12 horas", hint: "Confira se faltou uma Saída" },
  incomplete: { reason: "marcação incompleta", hint: null },
  chosen_role: { reason: "o funcionário escolheu Entrada ou Saída", hint: "Aceite a escolha ou volte à ordem do sistema" },
};

export function checkText(item: DayToCheck): { first: string; second: string | null } {
  const texts = item.reasons.flatMap((reason) => CHECK_TEXTS[reason] ?? []);
  return {
    first: [employeeName(item), formatCalendarDate(item.date), ...texts.map((text) => text.reason)].join(" · "),
    second: texts.flatMap((text) => text.hint ?? []).join(" · ") || null,
  };
}

function awayOf({ pairs, situation }: DayEmployee): AbsenceKind | undefined {
  return pairs.length === 0 ? ABSENCE_KINDS.find((kind) => kind === situation) : undefined;
}

function isMissing(row: DayEmployee): boolean {
  return row.pairs.length === 0 && row.disregarded.length === 0 && !awayOf(row);
}

export function summaryText(rows: readonly DayEmployee[], isToday: boolean): string {
  const parts = [employeeCountText(rows.length)];
  const empty = rows.filter(isMissing).length;
  if (isToday) {
    parts.push(`${rows.filter((row) => row.pairs.some((pair) => pair.in_progress)).length} em andamento`);
    parts.push(`${empty} sem marcação`);
  } else {
    parts.push(`${empty} sem marcação`);
    const toCheck = rows.filter((row) => marksOf(row).some((mark) => TO_CHECK_MARKS.has(mark))).length;
    if (toCheck > 0) parts.push(`${toCheck} para conferir`);
  }
  return parts.join(" · ");
}

function CheckStrip({ items, onSee }: { items: readonly DayToCheck[]; onSee: (date: string) => void }) {
  const [all, setAll] = useState(false);
  if (items.length === 0) return null;
  const shown = all ? items : items.slice(0, STRIP_LIMIT);
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertTitle>{`Marcações para conferir (${items.length})`}</AlertTitle>
      <AlertDescription>
        <ul className="flex w-full flex-col gap-2">
          {shown.map((item) => {
            const text = checkText(item);
            return (
              <li key={`${item.employee_id}-${item.date}`} className="flex flex-wrap items-center justify-between gap-2">
                <span className="flex flex-col">
                  <span>{text.first}</span>
                  {text.second ? <span>{text.second}</span> : null}
                </span>
                <Button
                  type="button"
                  variant="outline"
                  size="sm"
                  className="text-foreground max-md:h-11"
                  aria-label={`Ver o dia ${formatCalendarDate(item.date)} de ${employeeName(item)}`}
                  onClick={() => onSee(item.date)}
                >
                  Ver o dia
                </Button>
              </li>
            );
          })}
        </ul>
        {items.length > STRIP_LIMIT ? (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="text-foreground max-md:h-11"
            aria-expanded={all}
            onClick={() => setAll(!all)}
          >
            {all ? "Ver menos" : `Ver todas (${items.length})`}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

function DayNav({ date, today, onChange }: { date: string; today: string; onChange: (date: string) => void }) {
  const [text, setText] = useState(date);
  const [shown, setShown] = useState(date);
  if (shown !== date) {
    setShown(date);
    setText(date);
  }
  return (
    <div className="flex flex-col gap-2 md:flex-row md:items-center md:gap-3">
      <div className="flex items-center gap-2">
        <Button type="button" variant="outline" size="icon" className="size-11" aria-label="Dia anterior" onClick={() => onChange(addDays(date, -1))}>
          <ChevronLeft aria-hidden="true" />
        </Button>
        <DateInput
          aria-label="Dia"
          value={text}
          onChange={(next) => {
            setText(next);
            if (isCalendarDate(next) && next <= today) onChange(next);
          }}
          className="h-11 w-40"
        />
        <Button
          type="button"
          variant="outline"
          size="icon"
          className="size-11"
          aria-label="Próximo dia"
          disabled={date >= today}
          onClick={() => onChange(addDays(date, 1))}
        >
          <ChevronRight aria-hidden="true" />
        </Button>
        <span className="text-muted-foreground">{weekdayLong(date)}</span>
      </div>
      <Button type="button" variant="outline" className="max-md:w-full" disabled={date === today} onClick={() => onChange(today)}>
        Hoje
      </Button>
    </div>
  );
}

function Situation({ row, isToday }: { row: DayEmployee; isToday: boolean }) {
  if (isMissing(row)) return <span className="text-muted-foreground">{isToday ? "Sem marcação ainda" : "Sem marcação"}</span>;
  const away = awayOf(row);
  return (
    <span className="flex flex-wrap gap-1">
      {away ? <DaySituationBadge situation={away} /> : null}
      <MarkBadges marks={marksOf(row)} />
    </span>
  );
}

function Pairs({ row }: { row: DayEmployee }) {
  if (awayOf(row)) return <EmptyValue hiddenText="sem marcação" />;
  if (row.pairs.length === 0) return <span className="text-muted-foreground">Sem marcação</span>;
  return (
    <span className="flex flex-col tabular-nums">
      {row.pairs.map((pair) => (
        <span key={pair.entrada.punch_id} aria-label={spokenPair(pair)}>
          {pairText(pair, { open: "ellipsis" })}
        </span>
      ))}
    </span>
  );
}

function DayView() {
  const canReadEmployees = useCan("employee:read");
  const canUpdate = useCan("time_punch:update");
  const canCreateEmployee = useCan("employee:create");
  const [param, setParam] = useQueryState("dia", parseAsString);
  const [clientToday] = useState(() => todayIn());
  const requested = param && isCalendarDate(param) && param <= clientToday ? param : clientToday;
  const day = useTimeSheetDay(requested);
  const dayError = usePageError(day);
  const today = day.data ? todayIn(day.data.meta.server_time) : clientToday;
  const date = requested > today ? today : requested;
  const isToday = date === today;
  const dayLaborers = useEmployees(
    { status: "all", kind: "day_laborer", per_page: EMPLOYEES_PAGE_SIZE },
    { enabled: canReadEmployees },
  );
  const [selected, setSelected] = useState<Selected | null>(null);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [action, setAction] = useState<{ selected: Selected; action: PunchAction } | null>(null);

  if (isForbidden(dayError)) return <ForbiddenState />;

  const changeDate = (next: string) => void setParam(next === today ? null : next);
  const rows = day.data?.data.employees ?? [];
  const listed = new Set(rows.map((row) => row.employee_id));
  const absent = (dayLaborers.data?.data ?? []).filter(
    (employee: Employee) =>
      !listed.has(employee.id) &&
      employee.deleted_at === null &&
      employee.admitted_on <= date &&
      (employee.terminated_on === null || employee.terminated_on >= date),
  );
  const openSheet = (row: Selected) => {
    setSelected(row);
    setSheetOpen(true);
  };
  const selectedRow = selected ? rows.find((row) => row.employee_id === selected.employeeId) : undefined;
  const target = selected
    ? {
        employeeId: selected.employeeId,
        employeeName: selected.employeeName,
        closed: null,
        day: { date, pairs: selectedRow?.pairs ?? [], disregarded: selectedRow?.disregarded ?? [], minutes: selectedRow?.minutes ?? 0 },
      }
    : null;

  const entriesFor = (row: Selected): MenuEntry[] => [
    { kind: "action", label: "Ver as marcações do dia", onSelect: () => openSheet(row) },
    ...(canUpdate
      ? [{ kind: "action" as const, label: "Incluir marcação", onSelect: () => setAction({ selected: row, action: { kind: "add", date } }) }]
      : []),
    { kind: "link", label: "Ver o mês", href: employeeTimeHref(row.employeeId, date.slice(0, 7)) },
    ...(canReadEmployees ? [{ kind: "link" as const, label: "Ver funcionário", href: employeeHref(row.employeeId) }] : []),
  ];
  const selectedOf = (row: DayEmployee): Selected => ({ employeeId: row.employee_id, employeeName: employeeName(row) });

  return (
    <div className="flex flex-col gap-4">
      <DocumentTitle title="Ponto" />
      <PageHeader title="Ponto" description="O que cada funcionário registrou no dia." />
      <CheckStrip items={day.data?.data.days_to_check ?? []} onSee={changeDate} />
      <DayNav date={date} today={today} onChange={changeDate} />
      <p aria-live="polite" className="sr-only">
        {day.data ? `Ponto de ${formatCalendarDate(date)}: ${employeeCountText(rows.length)}` : ""}
      </p>
      {day.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-2">
          <span className="sr-only">Carregando…</span>
          {Array.from({ length: 3 }, (_, index) => (
            <Skeleton key={index} className="h-16" />
          ))}
        </div>
      ) : day.error || !day.data ? (
        <ErrorAlert message={errorMessage(day.error)} onRetry={() => void day.refetch()} />
      ) : rows.length === 0 && absent.length === 0 ? (
        <EmptyState
          icon={CalendarClock}
          title="Nenhum funcionário neste dia"
          description={`Ninguém bateu o ponto nem precisava bater em ${formatCalendarDate(date)}.`}
          action={canCreateEmployee ? <CreateLink href={NEW_EMPLOYEE_PATH}>Cadastrar funcionário</CreateLink> : null}
        />
      ) : (
        <div className={day.isFetching ? "flex flex-col gap-4 opacity-60" : "flex flex-col gap-4"} aria-busy={day.isFetching || undefined}>
          {rows.length > 0 ? (
            <>
              <p>{summaryText(rows, isToday)}</p>
              <div className="hidden md:block">
                <Table>
                  <TableCaption className="sr-only">{`Ponto de ${formatCalendarDate(date)}`}</TableCaption>
                  <TableHeader>
                    <TableRow>
                      <TableHead>Funcionário</TableHead>
                      <TableHead>Marcações</TableHead>
                      <TableHead className="text-right">Horas</TableHead>
                      <TableHead>Situação</TableHead>
                      <TableHead className="text-right">
                        <span className="sr-only">Ações</span>
                      </TableHead>
                    </TableRow>
                  </TableHeader>
                  <TableBody>
                    {rows.map((row) => (
                      <TableRow key={row.employee_id}>
                        <TableCell className="whitespace-normal">
                          <span className="flex flex-col items-start gap-1">
                            <TextLink href={employeeTimeHref(row.employee_id, date.slice(0, 7))}>{employeeName(row)}</TextLink>
                            <KindBadge kind={row.kind} />
                          </span>
                        </TableCell>
                        <TableCell>
                          <Pairs row={row} />
                        </TableCell>
                        <TableCell className="text-right tabular-nums">
                          {row.pairs.length > 0 ? <Duration minutes={row.minutes} /> : <EmptyValue />}
                        </TableCell>
                        <TableCell className="whitespace-normal">
                          <Situation row={row} isToday={isToday} />
                        </TableCell>
                        <TableCell className="text-right">
                          <ActionsMenu label={`Ações de ${employeeName(row)}`} entries={entriesFor(selectedOf(row))} />
                        </TableCell>
                      </TableRow>
                    ))}
                  </TableBody>
                </Table>
              </div>
              <ul className="flex flex-col md:hidden">
                {rows.map((row) => (
                  <li key={row.employee_id} className="flex min-h-16 items-start gap-2 border-b py-3">
                    <button
                      type="button"
                      className="flex min-w-0 flex-1 flex-col gap-1 text-left focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
                      onClick={() => openSheet(selectedOf(row))}
                    >
                      <span className="flex flex-wrap items-center justify-between gap-2">
                        <span className="font-medium">{employeeName(row)}</span>
                        <Situation row={row} isToday={isToday} />
                      </span>
                      <KindBadge kind={row.kind} />
                      {awayOf(row) ? null : <Pairs row={row} />}
                      {row.pairs.length > 0 ? <Duration minutes={row.minutes} className="tabular-nums" /> : null}
                    </button>
                    <ActionsMenu label={`Ações de ${employeeName(row)}`} entries={entriesFor(selectedOf(row))} />
                  </li>
                ))}
              </ul>
            </>
          ) : (
            <p>Nenhum ponto registrado neste dia.</p>
          )}
          {absent.length > 0 ? (
            <Collapsible>
              <CollapsibleTrigger asChild>
                <Button
                  type="button"
                  variant="ghost"
                  className="group self-start"
                  aria-label={`Mostrar os diaristas sem marcação neste dia (${absent.length})`}
                >
                  <ChevronDown aria-hidden="true" className="transition-transform group-data-[state=open]:rotate-180" />
                  {`Diaristas sem marcação neste dia (${absent.length})`}
                </Button>
              </CollapsibleTrigger>
              <CollapsibleContent>
                <ul className="flex flex-col">
                  {absent.map((employee) => {
                    const row = { employeeId: employee.id, employeeName: nameOf(employee) };
                    return (
                      <li key={employee.id} className="flex min-h-11 items-center justify-between gap-2 border-b py-2">
                        <span>{nameOf(employee)}</span>
                        {canUpdate ? (
                          <ActionsMenu
                            label={`Ações de ${nameOf(employee)}`}
                            entries={[
                              {
                                kind: "action",
                                label: "Incluir marcação",
                                onSelect: () => setAction({ selected: row, action: { kind: "add", date } }),
                              },
                            ]}
                          />
                        ) : null}
                      </li>
                    );
                  })}
                </ul>
              </CollapsibleContent>
            </Collapsible>
          ) : null}
        </div>
      )}
      <DayPunchesSheet target={target} open={sheetOpen} onOpenChange={setSheetOpen} onReload={() => void day.refetch()} />
      <PunchDialog
        action={action?.action ?? null}
        open={action !== null}
        onOpenChange={(open) => {
          if (!open) setAction(null);
        }}
        employeeName={action?.selected.employeeName ?? ""}
        employeeId={action?.selected.employeeId ?? ""}
        monthOpen={false}
        onReload={() => void day.refetch()}
      />
    </div>
  );
}

export function TimeClockDayPage() {
  const canRead = useCan("time_punch:read");
  return canRead ? <DayView /> : <ForbiddenState />;
}
