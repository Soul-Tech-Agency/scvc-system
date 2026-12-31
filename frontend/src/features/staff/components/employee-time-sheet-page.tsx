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

import { useTimeSheet, type SheetDay, type TimeSheet } from "../api/time-clock";
import { EMPLOYEES_PATH, employeeHref, printHref } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { dayLabel, daysOfMonth, isClosed, marksOf, monthEnded, pairText, type Mark } from "../lib/time";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { DayPunchesSheet } from "./day-punches-sheet";
import { MonthNav } from "./month-nav";
import { PunchDialog } from "./punch-dialogs";
import { KindBadge, MarkBadges } from "./staff-badges";
import { CloseTimeSheetDialog, ReopenTimeSheetDialog } from "./time-sheet-closing-dialogs";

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

function daysWithPunchesText(sheet: TimeSheet): string {
  const base = `${sheet.days_with_punches} dias com marcação`;
  return sheet.employee_kind === "day_laborer" ? `${base} (dias trabalhados)` : base;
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
          text: `Imprima a folha, peça para ${sheet.employee_name ?? "o funcionário"} assinar e feche o mês com a data da assinatura. Depois de fechado, as marcações não mudam.`,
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
          title: `Folha de ${monthWord}: o mês ainda não terminou`,
          text: `A folha só pode ser assinada e fechada depois de ${formatCalendarDate(monthEnd(sheet.month))}. Você já pode ver como ela está.`,
          actions: print("outline", "Ver a folha"),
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
        <div className="flex w-full flex-col gap-2 sm:flex-row">{state.actions}</div>
      </AlertDescription>
    </Alert>
  );
}

function SheetView({ id }: { id: string }) {
  const canUpdate = useCan("time_punch:update");
  const canReopen = useIsOwner();
  const canReadEmployees = useCan("employee:read");
  const [param, setParam] = useQueryState("mes", parseAsString);
  const [current] = useState(() => currentMonthInBrasilia());
  const month = isYearMonth(param) && param <= current ? param : current;
  const sheet = useTimeSheet(id, month);
  const sheetError = usePageError(sheet);
  const [selectedDate, setSelectedDate] = useState<string | null>(null);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [addDate, setAddDate] = useState<string | null>(null);
  const [closingDialog, setClosingDialog] = useState<"close" | "reopen" | null>(null);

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
  const selectedDay = selectedDate ? (days.find((day) => day.date === selectedDate) ?? emptyDay(selectedDate)) : null;
  const openDay = (date: string) => {
    setSelectedDate(date);
    setSheetOpen(true);
  };
  const entriesFor = (date: string): MenuEntry[] => [
    { kind: "action", label: "Ver as marcações", onSelect: () => openDay(date) },
    ...(canUpdate
      ? [{ kind: "action" as const, label: "Incluir marcação", onSelect: () => setAddDate(date), disabledReason: closed ? CLOSED_LINE : null }]
      : []),
  ];

  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col gap-4">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={trail} current="Ponto" />}
        badges={data ? <KindBadge kind={data.employee_kind} /> : null}
        actions={
          canReadEmployees ? (
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button type="button" variant="outline" className="max-sm:w-full">
                  Mais ações
                  <ChevronDown aria-hidden="true" data-icon="inline-end" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem asChild className="max-md:min-h-11">
                  <Link href={employeeHref(id)}>Ver funcionário</Link>
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          ) : null
        }
      />
      <MonthNav
        month={month}
        min={data?.admitted_on.slice(0, 7) ?? null}
        max={current}
        onChange={(next) => void setParam(next === current ? null : next)}
      />
      <p aria-live="polite" className="sr-only">
        {data ? `${monthTitle(month)}: ${daysWithPunchesText(data)}, ${formatDuration(data.total_minutes)}.${closed ? " Mês fechado." : ""}` : ""}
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
          <div className="hidden md:block">
            <Table>
              <TableCaption className="sr-only">{`Ponto de ${spokenMonth(month)}`}</TableCaption>
              <TableHeader>
                <TableRow>
                  <TableHead>Dia</TableHead>
                  <TableHead>Marcações</TableHead>
                  <TableHead className="text-right">Horas</TableHead>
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
                      ) : (
                        <span className="text-muted-foreground">Sem marcação</span>
                      )}
                    </TableCell>
                    <TableCell className="text-right tabular-nums">
                      {day.pairs.length > 0 ? <Duration minutes={day.minutes} /> : <EmptyValue />}
                    </TableCell>
                    <TableCell className="whitespace-normal">
                      <MarkBadges marks={marksOf(day)} />
                    </TableCell>
                    <TableCell className="text-right">
                      <ActionsMenu label={`Ações do dia ${formatCalendarDate(day.date)}`} entries={entriesFor(day.date)} />
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
              <TableFooter>
                <TableRow>
                  <TableCell colSpan={2}>Total do mês</TableCell>
                  <TableCell className="text-right tabular-nums">
                    <Duration minutes={data.total_minutes} />
                  </TableCell>
                  <TableCell colSpan={2}>{daysWithPunchesText(data)}</TableCell>
                </TableRow>
              </TableFooter>
            </Table>
          </div>
          <ul className="flex flex-col md:hidden">
            {days.map((day) => (
              <li key={day.date} className="flex min-h-16 items-start gap-2 border-b py-3">
                <button
                  type="button"
                  className="flex min-w-0 flex-1 flex-col gap-1 text-left focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
                  onClick={() => openDay(day.date)}
                >
                  <span className="flex justify-between gap-2">
                    <span className="font-medium">{dayLabel(day.date)}</span>
                    {day.pairs.length > 0 ? <Duration minutes={day.minutes} className="tabular-nums" /> : null}
                  </span>
                  {day.pairs.length > 0 ? (
                    day.pairs.map((pair) => (
                      <span key={pair.entrada.punch_id} className="tabular-nums">
                        {pairText(pair)}
                      </span>
                    ))
                  ) : (
                    <span className="text-muted-foreground">Sem marcação</span>
                  )}
                  <MarkBadges marks={marksOf(day)} />
                </button>
                <ActionsMenu label={`Ações do dia ${formatCalendarDate(day.date)}`} entries={entriesFor(day.date)} />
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
