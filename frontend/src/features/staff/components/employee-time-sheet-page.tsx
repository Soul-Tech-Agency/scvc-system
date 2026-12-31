"use client";

import { CheckCircle2, ChevronDown, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { parseAsString, useQueryState } from "nuqs";
import { useState } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Duration, EmptyValue } from "@/components/shared/formatted-values";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCaption, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatDateTimeText, formatDuration } from "@/lib/formatters";
import { currentMonthInBrasilia, isYearMonth, monthEnd, monthTitle, spokenMonth } from "@/lib/month";
import { usePageError } from "@/lib/page-hold";
import { cn } from "@/lib/utils";

import { useTimeSheet, type Absence, type SheetDay, type TimeSheet } from "../api/time-clock";
import { explanationOf, hasExpectedHours, periodText, spokenTotals } from "../lib/expected-hours";
import { EMPLOYEES_PATH, dayCountText, employeeHref, printHref } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { dayLabel, daysOfMonth, isClosed, marksOf, monthEnded, pairText, todayIn, type Mark } from "../lib/time";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { AbsenceDialog, RemoveAbsenceDialog } from "./absence-dialog";
import { DayPunchesSheet } from "./day-punches-sheet";
import { DayFigures, DaySituationBadge, Difference, Expected, MonthTotals, Worked } from "./expected-hours";
import { MonthNav } from "./month-nav";
import { PunchDialog } from "./punch-dialogs";
import { KindBadge, MarkBadges } from "./staff-badges";
import { CloseTimeSheetDialog, ReopenTimeSheetDialog } from "./time-sheet-closing-dialogs";
import { WorkScheduleDialog } from "./work-schedule-dialog";

const CLOSED_LINE = "Mês fechado. Para ajustar, o dono precisa reabrir o mês.";

export function sheetName(sheet: Pick<TimeSheet, "employee_name">): string {
  return sheet.employee_name ?? "uma pessoa removida";
}

function emptyDay(date: string): SheetDay {
  return {
    date,
    pairs: [],
    disregarded: [],
    minutes: 0,
    incomplete: false,
    expected_minutes: null,
    difference_minutes: null,
    situation: null,
    absence_id: null,
  };
}

export function daysOf(sheet: TimeSheet): SheetDay[] {
  const byDate = new Map(sheet.days.map((day) => [day.date, day]));
  return daysOfMonth(sheet.month).map((date) => byDate.get(date) ?? emptyDay(date));
}

const CHECK_REASONS: Partial<Record<Mark, string>> = {
  long: "jornada com mais de 12 horas",
  incomplete: "marcação incompleta",
  to_check: "escolha do funcionário para conferir",
};

export function daysToCheck(days: readonly SheetDay[]): { date: string; reason: string }[] {
  return days
    .map((day) => ({ date: day.date, reason: marksOf(day).flatMap((mark) => CHECK_REASONS[mark] ?? []).join(", ") }))
    .filter((item) => item.reason !== "")
    .reverse();
}

export function daysWithPunchesText(sheet: TimeSheet): string {
  const base = `${dayCountText(sheet.days_with_punches)} com marcação`;
  if (sheet.employee_kind !== "day_laborer") return base;
  return `${base} ${sheet.days_with_punches === 1 ? "(dia trabalhado)" : "(dias trabalhados)"}`;
}

function MonthBlock({
  sheet,
  serverTime,
  employeeId,
  canUpdate,
  canReopen,
  onClose,
  onReopen,
}: {
  sheet: TimeSheet;
  serverTime: string;
  employeeId: string;
  canUpdate: boolean;
  canReopen: boolean;
  onClose: () => void;
  onReopen: () => void;
}) {
  const monthWord = spokenMonth(sheet.month).split(" de ")[0];
  const spoken = spokenMonth(sheet.month);
  const button = "max-sm:w-full";
  const print = (variant: "default" | "outline", label: string) => (
    <Button asChild variant={variant} className={button}>
      <Link href={printHref(employeeId, sheet.month)} aria-label={`${label} de ${spoken}`}>
        {label}
      </Link>
    </Button>
  );
  const closing = isClosed(sheet.closing) ? sheet.closing : null;
  const started = `${sheet.month}-01` <= todayIn(serverTime);
  const lastStep = canUpdate ? "feche o mês com a data da assinatura" : "entregue a quem ajusta o ponto, para fechar o mês";
  const state = closing
    ? {
        variant: "success" as const,
        icon: CheckCircle2,
        title: `Folha de ${monthWord}: mês fechado`,
        text: `Assinada em ${formatCalendarDate(closing.signed_on)}. Fechado por ${closing.closed_by_name ?? "Gestor removido"} em ${formatDateTimeText(closing.created_at)}.`,
        actions: (
          <>
            {print("outline", "Imprimir folha")}
            {canReopen ? (
              <Button type="button" variant="outline" className={button} aria-label={`Reabrir o mês de ${spoken}`} onClick={onReopen}>
                Reabrir mês
              </Button>
            ) : null}
          </>
        ),
      }
    : monthEnded(sheet.month, serverTime)
      ? {
          variant: "info" as const,
          icon: Info,
          title: `Folha de ${monthWord}: aberta`,
          text: `Imprima a folha, peça para ${sheet.employee_name ?? "o funcionário"} assinar e ${lastStep}. Depois de fechado, as marcações não mudam.`,
          actions: (
            <>
              {print("default", "Imprimir folha")}
              {canUpdate ? (
                <Button type="button" variant="outline" className={button} aria-label={`Fechar o mês de ${spoken}`} onClick={onClose}>
                  Fechar mês
                </Button>
              ) : null}
            </>
          ),
        }
      : {
          variant: "info" as const,
          icon: Info,
          title: `Folha de ${monthWord}: o mês ainda não ${started ? "terminou" : "começou"}`,
          text: started
            ? `A folha só pode ser assinada e fechada depois de ${formatCalendarDate(monthEnd(sheet.month))}. Você já pode ver como ela está.`
            : "Você já pode ver aqui as ausências registradas para este mês.",
          actions: started ? print("outline", "Ver a folha") : null,
        };
  const Icon = state.icon;
  return (
    <Alert variant={state.variant} role="status">
      <Icon aria-hidden="true" />
      <AlertTitle>
        <h2 id="month-block" tabIndex={-1} className="outline-none">
          <span className="sr-only">Situação: </span>
          {state.title}
        </h2>
      </AlertTitle>
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{state.text}</p>
        <div className="flex w-full flex-col gap-2 empty:hidden sm:flex-row">{state.actions}</div>
      </AlertDescription>
    </Alert>
  );
}

type ExpectedDialog = { kind: "schedule" } | { kind: "absence"; date: string } | { kind: "remove"; absence: Absence };

function MenuAction({ label, closed, onSelect }: { label: string; closed: boolean; onSelect: () => void }) {
  return (
    <DropdownMenuItem disabled={closed} className="max-md:min-h-11" onSelect={onSelect}>
      <span className="flex flex-col">
        {label}
        {closed ? <span className="text-xs text-muted-foreground">{CLOSED_LINE}</span> : null}
      </span>
    </DropdownMenuItem>
  );
}

function SheetView({ id }: { id: string }) {
  const canUpdate = useCan("time_punch:update");
  const canReopen = useIsOwner();
  const canReadEmployees = useCan("employee:read");
  const [param, setParam] = useQueryState("mes", parseAsString);
  const [current] = useState(() => currentMonthInBrasilia());
  const month = isYearMonth(param) ? param : current;
  const sheet = useTimeSheet(id, month);
  const sheetError = usePageError(sheet);
  const [selectedDate, setSelectedDate] = useState<string | null>(null);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [addDate, setAddDate] = useState<string | null>(null);
  const [closingDialog, setClosingDialog] = useState<"close" | "reopen" | null>(null);
  const [expectedDialog, setExpectedDialog] = useState<ExpectedDialog | null>(null);

  if (isForbidden(sheetError)) return <ForbiddenState />;
  if (isNotFound(sheetError)) return <NotFoundState listName="funcionários" listHref={EMPLOYEES_PATH} />;

  const data = sheet.data?.data;
  const name = data ? sheetName(data) : "";
  const title = data ? `Ponto de ${name}` : "Ponto";
  const trail: [{ label: string; href: string }, ...{ label: string; href: string }[]] = [
    { label: "Funcionários", href: EMPLOYEES_PATH },
    ...(data?.employee_name && canReadEmployees ? [{ label: data.employee_name, href: employeeHref(id) }] : []),
  ];
  const days = data ? daysOf(data) : [];
  const toCheck = daysToCheck(days);
  const closed = isClosed(data?.closing);
  const compared = hasExpectedHours(days);
  const canRegister = canUpdate && data?.employee_kind === "registered";
  const selectedDay = selectedDate ? (days.find((day) => day.date === selectedDate) ?? emptyDay(selectedDate)) : null;
  const openDay = (date: string) => {
    setSelectedDate(date);
    setSheetOpen(true);
  };
  const disabledReason = closed ? CLOSED_LINE : null;
  const today = todayIn();
  const absenceEntry = ({ date }: SheetDay): MenuEntry => {
    const absence = data?.absences?.find(({ starts_on, ends_on }) => starts_on <= date && date <= ends_on);
    return absence
      ? {
          kind: "destructive",
          label: "Remover ausência",
          onSelect: () => setExpectedDialog({ kind: "remove", absence }),
          disabledReason,
        }
      : { kind: "action", label: "Registrar ausência", onSelect: () => setExpectedDialog({ kind: "absence", date }), disabledReason };
  };
  const entriesFor = (day: SheetDay): MenuEntry[] => [
    { kind: "action", label: "Ver as marcações", onSelect: () => openDay(day.date) },
    ...(canUpdate && day.date <= today
      ? [{ kind: "action" as const, label: "Incluir marcação", onSelect: () => setAddDate(day.date), disabledReason }]
      : []),
    ...(canRegister ? [absenceEntry(day)] : []),
  ];

  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-4">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={trail} current="Ponto" />}
        badges={data ? <KindBadge kind={data.employee_kind} /> : null}
        actions={
          canReadEmployees || canRegister ? (
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button type="button" variant="outline" className="max-sm:w-full">
                  Mais ações
                  <ChevronDown aria-hidden="true" data-icon="inline-end" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="w-auto min-w-52">
                {canReadEmployees ? (
                  <DropdownMenuItem asChild className="max-md:min-h-11">
                    <Link href={employeeHref(id)}>Ver funcionário</Link>
                  </DropdownMenuItem>
                ) : null}
                {canRegister ? (
                  <>
                    <MenuAction label="Horário previsto" closed={closed} onSelect={() => setExpectedDialog({ kind: "schedule" })} />
                    <MenuAction
                      label="Registrar ausência"
                      closed={closed}
                      onSelect={() => setExpectedDialog({ kind: "absence", date: month === current ? todayIn() : `${month}-01` })}
                    />
                  </>
                ) : null}
              </DropdownMenuContent>
            </DropdownMenu>
          ) : null
        }
      />
      <MonthNav
        month={month}
        min={data?.admitted_on.slice(0, 7) ?? null}
        max={data?.employee_kind === "registered" ? null : current}
        onChange={(next) => void setParam(next === current ? null : next)}
      />
      <p aria-live="polite" className="sr-only">
        {data
          ? `${monthTitle(month)}: ${daysWithPunchesText(data)}, ${formatDuration(data.total_minutes)}${spokenTotals(data)}.${closed ? " Mês fechado." : ""}`
          : ""}
      </p>
      {sheet.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-2">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-28" />
          {Array.from({ length: 8 }, (_, index) => (
            <Skeleton key={index} className="h-10" />
          ))}
        </div>
      ) : !data || !sheet.data ? (
        <ErrorAlert message={errorMessage(sheet.error)} onRetry={() => void sheet.refetch()} />
      ) : (
        <div className={sheet.isFetching ? "flex flex-col gap-4 opacity-60" : "flex flex-col gap-4"} aria-busy={sheet.isFetching || undefined}>
          <MonthBlock
            sheet={data}
            serverTime={sheet.data.meta.server_time}
            employeeId={id}
            canUpdate={canUpdate}
            canReopen={canReopen}
            onClose={() => setClosingDialog("close")}
            onReopen={() => setClosingDialog("reopen")}
          />
          {toCheck.length > 0 ? (
            <Alert variant="warning">
              <TriangleAlert aria-hidden="true" />
              <AlertDescription className="flex flex-col items-start gap-2">
                <p>{toCheck.length === 1 ? "1 dia para conferir:" : `${toCheck.length} dias para conferir:`}</p>
                <ul className="flex flex-col gap-1">
                  {toCheck.map((item) => (
                    <li key={item.date} className="flex flex-wrap items-center gap-2 wrap-anywhere">
                      {`${formatCalendarDate(item.date)} (${item.reason})`}
                      <Button
                        type="button"
                        variant="link"
                        className="h-auto p-0"
                        aria-label={`Ver o dia ${formatCalendarDate(item.date)}`}
                        onClick={() => openDay(item.date)}
                      >
                        Ver o dia
                      </Button>
                    </li>
                  ))}
                </ul>
              </AlertDescription>
            </Alert>
          ) : null}
          {data.days_with_punches === 0 ? <p>{`Nenhuma marcação em ${spokenMonth(month)}.`}</p> : null}
          <MonthTotals sheet={data} className="max-lg:order-last" />
          <div className={compared ? "hidden lg:block" : "hidden md:block"}>
            <Table>
              <TableCaption className="sr-only">{`Ponto de ${spokenMonth(month)}`}</TableCaption>
              <TableHeader>
                <TableRow>
                  <TableHead>Dia</TableHead>
                  <TableHead>Marcações</TableHead>
                  {compared ? (
                    <>
                      <TableHead className="text-right">Previsto</TableHead>
                      <TableHead className="text-right">Trabalhado</TableHead>
                      <TableHead className="text-right">Diferença</TableHead>
                    </>
                  ) : (
                    <TableHead className="text-right">Horas</TableHead>
                  )}
                  <TableHead>Situação</TableHead>
                  <TableHead className="text-right">
                    <span className="sr-only">Ações</span>
                  </TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {days.map((day) => (
                  <TableRow key={day.date}>
                    <TableCell className="tabular-nums">{dayLabel(day.date)}</TableCell>
                    <TableCell className="whitespace-normal tabular-nums">
                      {day.pairs.length > 0 ? (
                        day.pairs.map((pair) => pairText(pair)).join(" · ")
                      ) : explanationOf(day) ? (
                        <EmptyValue hiddenText="sem marcação" />
                      ) : (
                        <span className="text-muted-foreground">Sem marcação</span>
                      )}
                    </TableCell>
                    {compared ? (
                      <TableCell className="text-right">
                        <Expected day={day} />
                      </TableCell>
                    ) : null}
                    <TableCell className="text-right">
                      <Worked day={day} />
                    </TableCell>
                    {compared ? (
                      <TableCell className="text-right">
                        <Difference minutes={day.difference_minutes} />
                      </TableCell>
                    ) : null}
                    <TableCell className="whitespace-normal">
                      <span className="flex flex-wrap gap-1">
                        {day.situation ? <DaySituationBadge situation={day.situation} /> : null}
                        <MarkBadges marks={marksOf(day)} />
                      </span>
                    </TableCell>
                    <TableCell className="text-right">
                      <ActionsMenu label={`Ações do dia ${formatCalendarDate(day.date)}`} entries={entriesFor(day)} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
              <TableFooter>
                {data.totals?.hours ? (
                  <TableRow>
                    <TableCell colSpan={2}>{`Total ${periodText(month, data.totals.hours.from, data.totals.until)}`}</TableCell>
                    <TableCell className="text-right">
                      <Duration minutes={data.totals.hours.expected_minutes} />
                    </TableCell>
                    <TableCell className="text-right">
                      <Duration minutes={data.totals.hours.worked_minutes} />
                    </TableCell>
                    <TableCell className="text-right">
                      <Difference minutes={data.totals.hours.difference_minutes} />
                    </TableCell>
                    <TableCell colSpan={2} />
                  </TableRow>
                ) : null}
                <TableRow>
                  <TableCell colSpan={compared ? 3 : 2}>Total do mês</TableCell>
                  <TableCell className="text-right tabular-nums">
                    <Duration minutes={data.total_minutes} />
                  </TableCell>
                  <TableCell colSpan={compared ? 3 : 2}>{daysWithPunchesText(data)}</TableCell>
                </TableRow>
              </TableFooter>
            </Table>
          </div>
          <ul className={cn("flex flex-col", compared ? "lg:hidden" : "md:hidden")}>
            {days.map((day) => (
              <li key={day.date} className="flex min-h-16 items-start gap-2 border-b py-3">
                <button
                  type="button"
                  className="flex min-w-0 flex-1 flex-col gap-1 text-left focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
                  onClick={() => openDay(day.date)}
                >
                  <span className="flex justify-between gap-2">
                    <span className="font-medium">{dayLabel(day.date)}</span>
                    {day.pairs.length > 0 && day.expected_minutes == null ? <Duration minutes={day.minutes} /> : null}
                  </span>
                  {day.situation ? <DaySituationBadge situation={day.situation} /> : null}
                  {day.pairs.map((pair) => (
                    <span key={pair.entrada.punch_id} className="tabular-nums">
                      {pairText(pair)}
                    </span>
                  ))}
                  {day.pairs.length === 0 && !day.situation ? <span className="text-muted-foreground">Sem marcação</span> : null}
                  {day.expected_minutes != null ? <DayFigures day={day} /> : null}
                  <MarkBadges marks={marksOf(day)} />
                </button>
                <ActionsMenu label={`Ações do dia ${formatCalendarDate(day.date)}`} entries={entriesFor(day)} />
              </li>
            ))}
            <li className="flex justify-between py-3 font-medium">
              <span>Total do mês</span>
              <span className="flex flex-col items-end">
                <Duration minutes={data.total_minutes} className="tabular-nums" />
                <span className="text-sm font-normal">{daysWithPunchesText(data)}</span>
              </span>
            </li>
          </ul>
          <DayPunchesSheet
            target={selectedDay ? { employeeId: id, employeeName: name, day: selectedDay, closed } : null}
            open={sheetOpen}
            onOpenChange={setSheetOpen}
            onReload={() => void sheet.refetch()}
          />
          <PunchDialog
            action={addDate ? { kind: "add", date: addDate } : null}
            open={addDate !== null}
            onOpenChange={(open) => {
              if (!open) setAddDate(null);
            }}
            employeeName={name}
            employeeId={id}
            monthOpen={!closed}
            onReload={() => void sheet.refetch()}
          />
          {expectedDialog?.kind === "schedule" ? (
            <WorkScheduleDialog employeeId={id} employeeName={name} onClose={() => setExpectedDialog(null)} />
          ) : null}
          {expectedDialog?.kind === "absence" ? (
            <AbsenceDialog employeeId={id} employeeName={name} date={expectedDialog.date} onClose={() => setExpectedDialog(null)} />
          ) : null}
          {expectedDialog?.kind === "remove" ? (
            <RemoveAbsenceDialog absence={expectedDialog.absence} onClose={() => setExpectedDialog(null)} />
          ) : null}
          <CloseTimeSheetDialog
            employeeId={id}
            employeeName={data.employee_name ?? "o funcionário"}
            month={month}
            days={data.days}
            rolesToCheckRefuse={data.roles_to_check_refuse}
            open={closingDialog === "close"}
            onOpenChange={(open) => {
              if (!open) setClosingDialog(null);
            }}
            onReload={() => void sheet.refetch()}
          />
          <ReopenTimeSheetDialog
            employeeId={id}
            month={month}
            closing={closed ? data.closing : null}
            open={closingDialog === "reopen"}
            onOpenChange={(open) => {
              if (!open) setClosingDialog(null);
            }}
            onReload={() => void sheet.refetch()}
          />
        </div>
      )}
    </div>
  );
}

export function EmployeeTimeSheetPage({ id }: { id: string }) {
  const canRead = useCan("time_punch:read");
  return canRead ? <SheetView id={id} /> : <ForbiddenState />;
}
