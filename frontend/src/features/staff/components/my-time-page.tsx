"use client";

import { ChevronLeft, Clock } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";
import { useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { Duration } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetFooter,
  SheetHeader,
  SheetTitle,
} from "@/components/ui/sheet";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatDuration, formatTime } from "@/lib/formatters";
import { addMonths, currentMonthInBrasilia, isYearMonth, monthEnd, monthTitle, spokenMonth } from "@/lib/month";

import { useOwnEmployee } from "../api/employees";
import { useOwnDayPunches, useOwnTimeSheet, type Absence, type SheetDay, type TimeSheet } from "../api/time-clock";
import { disregardOf, employeeLines } from "../lib/adjustments";
import { SITUATION_LABELS, absenceText, comingAbsences, shortDate, spokenDifference, spokenTotals } from "../lib/expected-hours";
import { HOME_PATH, dayCountText } from "../lib/labels";
import {
  dayLabel,
  dayPunchIds,
  daysOfMonth,
  hasPunches,
  longDate,
  marksOf,
  pairText,
  punchRoles,
  spokenDay,
  todayIn,
} from "../lib/time";
import { NotAdmittedYet, NotEmployee, isNotAdmittedYet, isNotEmployee } from "./employee-home";
import { DayFigures, DaySituationBadge, Difference, MonthTotals } from "./expected-hours";
import { MonthNav } from "./month-nav";
import { ClosedMonthBadge, MARKS, MarkBadge, MarkBadges } from "./staff-badges";

const LONG_LINE = "A jornada passou de 12 horas. Se você esqueceu de bater a saída, avise seu gestor.";

export function visibleDays(month: string, today: string): string[] {
  return daysOfMonth(month)
    .filter((day) => day <= today)
    .reverse();
}

function DayDetail({ day, open, onOpenChange }: { day: SheetDay | null; open: boolean; onOpenChange: (open: boolean) => void }) {
  const punches = useOwnDayPunches(day?.date ?? "", { enabled: open && day !== null });
  const roles = punchRoles(day?.pairs ?? []);
  const ids = day ? dayPunchIds(day) : new Set<string>();
  const list = (punches.data?.data ?? [])
    .filter((punch) => ids.has(punch.id))
    .sort((a, b) => a.punched_at.localeCompare(b.punched_at));
  const counted = list.filter((punch) => !punch.disregarded);
  const disregarded = list.filter((punch) => punch.disregarded);
  return (
    <Sheet open={open && day !== null} onOpenChange={onOpenChange}>
      <SheetContent side="bottom" className="max-h-[85dvh] md:mx-auto md:max-w-lg">
        <SheetHeader>
          <SheetTitle>{day ? longDate(day.date) : ""}</SheetTitle>
          <SheetDescription className="sr-only">Marcações do dia, com os ajustes do gestor.</SheetDescription>
        </SheetHeader>
        {day ? (
          <div className="flex flex-col gap-4 px-4">
            <p>{`Trabalhado: ${formatDuration(day.minutes)}`}</p>
            {day.expected_minutes != null ? (
              <p>
                {`Previsto: ${formatDuration(day.expected_minutes)} · Diferença: `}
                <Difference minutes={day.difference_minutes} />
              </p>
            ) : null}
            {day.pairs.some((pair) => pair.long) ? <p>{LONG_LINE}</p> : null}
            {punches.isPending ? (
              <div role="status" aria-busy="true" className="flex flex-col gap-2">
                <span className="sr-only">Carregando…</span>
                {Array.from({ length: 3 }, (_, index) => (
                  <Skeleton key={index} className="h-6" />
                ))}
              </div>
            ) : punches.error ? (
              <ErrorAlert message={errorMessage(punches.error)} onRetry={() => void punches.refetch()} />
            ) : (
              <>
                <ul className="flex flex-col gap-3">
                  {counted.map((punch) => {
                    const lines = employeeLines(punch);
                    return (
                      <li key={punch.id} className="flex flex-col gap-1">
                        <span className="flex items-center justify-between text-base">
                          <span>{roles.get(punch.id) === "saida" ? "Saída" : "Entrada"}</span>
                          <span className="tabular-nums">{formatTime(punch.punched_at)}</span>
                        </span>
                        {punch.adjusted ? <MarkBadge mark="adjusted" /> : null}
                        {lines.map((line) => (
                          <p key={line} className="text-sm wrap-anywhere">
                            {line}
                          </p>
                        ))}
                      </li>
                    );
                  })}
                </ul>
                {disregarded.length > 0 ? (
                  <section aria-labelledby="disregarded" className="flex flex-col gap-2">
                    <h3 id="disregarded" className="font-medium">
                      Desconsiderada
                    </h3>
                    {disregarded.map((punch) => (
                      <p key={punch.id} className="text-sm wrap-anywhere">
                        <s className="tabular-nums">{formatTime(punch.punched_at)}</s>{" "}
                        {`Motivo: ${disregardOf(punch)?.reason ?? ""}`}
                      </p>
                    ))}
                  </section>
                ) : null}
              </>
            )}
          </div>
        ) : null}
        <SheetFooter>
          <Button type="button" variant="outline" className="h-12" onClick={() => onOpenChange(false)}>
            Fechar
          </Button>
        </SheetFooter>
      </SheetContent>
    </Sheet>
  );
}

function DayItem({ date, day, onOpen }: { date: string; day: SheetDay | undefined; onOpen: (day: SheetDay) => void }) {
  const marks = day ? marksOf(day) : [];
  const content = (
    <>
      <span className="flex items-start justify-between gap-3">
        <span className="flex flex-col gap-1">
          <span className="font-medium">{dayLabel(date)}</span>
          {day?.situation ? <DaySituationBadge situation={day.situation} /> : null}
          <MarkBadges marks={marks} />
        </span>
        {day && day.pairs.length > 0 && day.expected_minutes == null ? (
          <Duration minutes={day.minutes} className="text-lg tabular-nums" />
        ) : null}
      </span>
      {day && hasPunches(day) ? (
        <span className="flex flex-col text-base tabular-nums">
          {day.pairs.map((pair) => (
            <span key={pair.entrada.punch_id}>{pairText(pair)}</span>
          ))}
        </span>
      ) : day?.situation ? null : (
        <span className="text-muted-foreground">Sem marcação</span>
      )}
      {day && day.expected_minutes != null ? <DayFigures day={day} /> : null}
    </>
  );
  if (!day || !hasPunches(day)) return <div className="flex min-h-16 flex-col gap-1 border-b px-1 py-3">{content}</div>;
  const spoken = [
    spokenDay(date),
    `${formatDuration(day.minutes)} trabalhadas`,
    ...(day.expected_minutes != null ? [`previsto ${formatDuration(day.expected_minutes)}`] : []),
    ...(day.difference_minutes != null ? [`diferença: ${spokenDifference(day.difference_minutes)}`] : []),
    ...(day.situation ? [SITUATION_LABELS[day.situation].toLowerCase()] : []),
    ...marks.map((mark) => MARKS[mark].label.toLowerCase()),
  ].join(", ");
  return (
    <button
      type="button"
      aria-label={spoken}
      className="flex min-h-16 w-full flex-col gap-1 border-b px-1 py-3 text-left hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
      onClick={() => onOpen(day)}
    >
      {content}
    </button>
  );
}

function MonthSummary({ sheet }: { sheet: TimeSheet }) {
  return (
    <dl className="flex flex-col gap-1">
      <div className="flex justify-between">
        <dt>Total do mês</dt>
        <dd>
          <Duration minutes={sheet.total_minutes} className="tabular-nums" />
        </dd>
      </div>
      <div className="flex justify-between">
        <dt>
          Dias com marcação
          {sheet.employee_kind === "day_laborer" ? <span className="text-muted-foreground"> (dias trabalhados)</span> : null}
        </dt>
        <dd className="tabular-nums">{sheet.days_with_punches}</dd>
      </div>
    </dl>
  );
}

function ComingAbsences({
  absences,
  until,
  unread,
  onRetry,
}: {
  absences: readonly Absence[];
  until: string;
  unread: boolean;
  onRetry: () => void;
}) {
  if (absences.length === 0 && !unread) return null;
  return (
    <section aria-labelledby="coming" className="surface mt-4 flex flex-col gap-1 p-4">
      <h2 id="coming" className="font-medium">
        {`Ausências até ${shortDate(until)}`}
      </h2>
      {absences.map((absence) => (
        <p key={absence.id}>{absenceText(absence)}</p>
      ))}
      {unread ? <ErrorAlert message="Não foi possível ver as ausências do mês que vem." onRetry={onRetry} /> : null}
    </section>
  );
}

function MyTime() {
  const employee = useOwnEmployee();
  const [param, setParam] = useQueryState("mes", parseAsString);
  const [current] = useState(() => currentMonthInBrasilia());
  const month = isYearMonth(param) && param <= current ? param : current;
  const sheet = useOwnTimeSheet(month, { enabled: employee.data !== undefined });
  const nextMonth = addMonths(current, 1);
  const ahead = useOwnTimeSheet(nextMonth, {
    enabled: month === current && employee.data?.kind === "registered",
  });
  const [selected, setSelected] = useState<SheetDay | null>(null);
  const [detailOpen, setDetailOpen] = useState(false);

  const header = (
    <>
      <DocumentTitle title="Meu ponto" />
      <Link href={HOME_PATH} className="inline-flex min-h-12 items-center gap-1 text-primary">
        <ChevronLeft aria-hidden="true" className="size-4" />
        Início
      </Link>
      <PageHeader title="Meu ponto" />
    </>
  );

  if (isNotEmployee(employee.error) || isNotEmployee(sheet.error)) {
    return (
      <div className="mx-auto w-full max-w-lg">
        {header}
        <NotEmployee />
      </div>
    );
  }
  if (isNotAdmittedYet(employee.error)) {
    return (
      <div className="mx-auto w-full max-w-lg">
        {header}
        <NotAdmittedYet error={employee.error} />
      </div>
    );
  }
  if (employee.error) {
    return (
      <div className="mx-auto w-full max-w-lg">
        {header}
        <ErrorAlert message={errorMessage(employee.error)} onRetry={() => void employee.refetch()} />
      </div>
    );
  }

  const minMonth = employee.data?.admitted_on.slice(0, 7) ?? null;
  const data = sheet.data?.data;
  const serverTime = sheet.data?.meta.server_time;
  const days = new Map((data?.days ?? []).map((day) => [day.date, day]));
  const dates = serverTime ? visibleDays(month, todayIn(serverTime)) : [];
  const empty = data !== undefined && dates.every((date) => !hasPunches(days.get(date)) && !days.get(date)?.situation);

  return (
    <div className="mx-auto flex w-full max-w-lg flex-col gap-4">
      {header}
      <MonthNav month={month} min={minMonth} max={current} onChange={(next) => void setParam(next === current ? null : next)} />
      <p aria-live="polite" className="sr-only">
        {data ? `${monthTitle(month)}: ${dayCountText(data.days_with_punches)}, ${formatDuration(data.total_minutes)}${spokenTotals(data)}.` : ""}
      </p>
      {sheet.isPending || employee.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-2">
          <span className="sr-only">Carregando…</span>
          {Array.from({ length: 6 }, (_, index) => (
            <Skeleton key={index} className="h-16" />
          ))}
        </div>
      ) : sheet.error || !data ? (
        <ErrorAlert message={errorMessage(sheet.error)} onRetry={() => void sheet.refetch()} />
      ) : (
        <div className={sheet.isFetching ? "opacity-60" : undefined} aria-busy={sheet.isFetching || undefined}>
          <MonthSummary sheet={data} />
          <MonthTotals sheet={data} className="mt-4" />
          {month === current ? (
            <ComingAbsences
              absences={comingAbsences([data, ahead.data?.data], todayIn(serverTime))}
              until={monthEnd(nextMonth)}
              unread={ahead.isLoadingError}
              onRetry={() => void ahead.refetch()}
            />
          ) : null}
          {data.closing && data.closing.reopened_at === null ? (
            <p className="mt-2 flex flex-wrap items-center gap-2">
              <ClosedMonthBadge />
              {`Folha assinada em ${formatCalendarDate(data.closing.signed_on)}.`}
            </p>
          ) : null}
          {empty ? (
            <EmptyState
              icon={Clock}
              title={`Nenhum ponto em ${spokenMonth(month)}`}
              description="Quando você registrar o ponto, ele aparece aqui."
              action={
                <Button asChild variant="outline">
                  <Link href={HOME_PATH}>Ir para o início</Link>
                </Button>
              }
            />
          ) : (
            <ul className="mt-4 flex flex-col">
              {dates.map((date) => (
                <li key={date}>
                  <DayItem
                    date={date}
                    day={days.get(date)}
                    onOpen={(day) => {
                      setSelected(day);
                      setDetailOpen(true);
                    }}
                  />
                </li>
              ))}
            </ul>
          )}
        </div>
      )}
      <DayDetail day={selected} open={detailOpen} onOpenChange={setDetailOpen} />
    </div>
  );
}

export function MyTimePage() {
  return <MyTime />;
}
