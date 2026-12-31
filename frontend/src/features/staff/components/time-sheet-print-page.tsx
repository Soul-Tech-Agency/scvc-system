"use client";

import { CheckCircle2, Info, Printer, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { documentTypeLabel, formatCalendarDate, formatDate, formatDocument, formatDuration, formatTime } from "@/lib/formatters";
import { formatYearMonth, isYearMonth, monthTitle, spokenMonth } from "@/lib/month";
import { onlyWhileShown } from "@/lib/only-while-shown";

import { useTimeSheet, type SheetDay, type TimeSheet } from "../api/time-clock";
import { DIFFERENCE_NOTE, SITUATION_LABELS, countsText, hasExpectedHours, periodText } from "../lib/expected-hours";
import { EMPLOYEES_PATH, KIND_LABELS, employeeHref, employeeTimeHref, startLabel } from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { closingChecks, dayLabel, instantDate, isClosed, monthEnded, pairText } from "../lib/time";
import { daysOf, sheetName } from "./employee-time-sheet-page";
import { Difference } from "./expected-hours";

const PAPER_CLASS = "time-sheet-paper";
const PRINT_CSS = `@page { size: A4 portrait; margin: 10mm 15mm; }
@media print {
  body * { visibility: hidden; }
  body, [data-slot="sidebar-wrapper"] { min-height: 0; }
  .${PAPER_CLASS}, .${PAPER_CLASS} * { visibility: visible; }
  .${PAPER_CLASS} { position: absolute; inset: 0 auto auto 0; width: 100%; border: 0; padding: 0; font-size: 9pt; line-height: 1.2; color-scheme: light; }
  .${PAPER_CLASS} :is(th, td) { padding-block: 0.4mm; }
  .${PAPER_CLASS} tr { break-inside: avoid; }
  .${PAPER_CLASS} thead { display: table-header-group; }
}`;
const COMPARED_WIDTHS = ["w-[16mm]", "w-[78mm]", "w-[17mm]", "w-[16mm]", "w-[18mm]", "w-[35mm]"];
const DECLARATION = "Declaro que as marcações acima correspondem à minha jornada de trabalho neste mês.";

export type Note = "adjusted" | "incomplete" | "long" | "disregarded";

const NOTE_TEXT: Readonly<Record<Note, string>> = {
  adjusted: "Ajustada",
  incomplete: "Incompleta",
  long: "Jornada com mais de 12 horas",
  disregarded: "Desconsid.",
};

export function notesOf(day: SheetDay): Note[] {
  const notes: Note[] = [];
  if (day.pairs.some((pair) => pair.entrada.adjusted || pair.saida?.adjusted)) notes.push("adjusted");
  if (day.incomplete || day.pairs.some((pair) => pair.incomplete)) notes.push("incomplete");
  if (day.pairs.some((pair) => pair.long)) notes.push("long");
  if (day.disregarded.length > 0) notes.push("disregarded");
  return notes;
}

function observationOf(day: SheetDay): string {
  return [...(day.situation ? [SITUATION_LABELS[day.situation]] : []), ...notesOf(day).map((note) => NOTE_TEXT[note])].join(", ");
}

function legendOf(days: readonly SheetDay[]): string[] {
  const notes = new Set(days.flatMap(notesOf));
  const nextDay = days.some((day) =>
    day.pairs.some((pair) => pair.saida !== null && instantDate(pair.saida.at) !== instantDate(pair.entrada.at)),
  );
  return [
    ...(notes.has("adjusted") ? ["* Marcação incluída ou alterada pelo gestor."] : []),
    ...(nextDay ? ["(+1) Saída no dia seguinte."] : []),
    ...(notes.has("long") ? ["Jornada com mais de 12 horas: conta inteira nas horas."] : []),
    ...(notes.has("disregarded") ? ["Marcação desconsiderada: não conta nas horas."] : []),
  ];
}

function toCheckText(sheet: TimeSheet, ended: boolean): string | null {
  if (isClosed(sheet.closing)) return null;
  const { missing, roleDays } = closingChecks(sheet.days);
  const incomplete = ended ? missing : sheet.days.filter((day) => day.incomplete).map((day) => day.date);
  const datesText = (dates: readonly string[]) => dates.map((date) => formatCalendarDate(date)).join(", ");
  const lines = [
    ...(incomplete.length > 0 ? [`Falta marcação em: ${datesText(incomplete)}.`] : []),
    ...(roleDays.length > 0 ? [`Falta conferir a Entrada ou Saída escolhida pelo funcionário em: ${datesText(roleDays)}.`] : []),
  ];
  return lines.length > 0 ? `${lines.join(" ")} As horas ainda podem mudar.` : null;
}

export function TimeSheetPaper({ sheet, serverTime }: { sheet: TimeSheet; serverTime: string }) {
  const days = daysOf(sheet);
  const name = sheetName(sheet);
  const dayLaborer = sheet.employee_kind === "day_laborer";
  const closing = isClosed(sheet.closing) ? sheet.closing : null;
  const toCheck = toCheckText(sheet, monthEnded(sheet.month, serverTime));
  const compared = hasExpectedHours(days);
  const columns = compared ? 6 : 4;
  const hours = sheet.totals?.hours;
  const counts = countsText(sheet.totals?.situations ?? []);
  const total = `Total do mês: ${formatDuration(sheet.total_minutes)} em ${sheet.days_with_punches} dias com marcação${dayLaborer ? " (dias trabalhados)" : ""}`;
  return (
    <article className={`${PAPER_CLASS} mx-auto w-full max-w-[180mm] border bg-background p-6 text-sm text-foreground print:max-w-none`}>
      <header className="flex flex-col gap-1">
        <p className="font-semibold">{sheet.company_name ?? ""}</p>
        {sheet.company_document ? (
          <p>{`${documentTypeLabel(sheet.company_document)} ${formatDocument(sheet.company_document)}`}</p>
        ) : null}
        <div className="mt-3 flex justify-between gap-4 print:mt-[1.5mm]">
          <p className="text-[14pt] font-semibold">Folha de ponto</p>
          <p className="text-[14pt]">{monthTitle(sheet.month)}</p>
        </div>
        {!monthEnded(sheet.month, serverTime) ? (
          <p className="font-semibold">
            {`Folha parcial até ${formatDate(serverTime)} às ${formatTime(serverTime)}. O mês ainda não terminou.`}
          </p>
        ) : null}
        <dl className="mt-3 grid grid-cols-[auto_1fr_auto_1fr] gap-x-3 gap-y-1 print:mt-[1.5mm]">
          <dt>Funcionário</dt>
          <dd>{dayLaborer ? `${name} (${KIND_LABELS.day_laborer})` : name}</dd>
          <dt>CPF</dt>
          <dd className="tabular-nums">{sheet.employee_document ? formatDocument(sheet.employee_document) : "—"}</dd>
          <dt>Função</dt>
          <dd>{sheet.job_title || "—"}</dd>
          <dt>{startLabel(sheet.employee_kind)}</dt>
          <dd className="tabular-nums">{formatCalendarDate(sheet.admitted_on)}</dd>
        </dl>
      </header>
      <table className="mt-4 w-full border-collapse text-[9pt] print:mt-[2mm]">
        <caption className="sr-only">{`Marcações de ${name} em ${spokenMonth(sheet.month)}`}</caption>
        {compared ? (
          <colgroup>
            {COMPARED_WIDTHS.map((width, index) => (
              <col key={index} className={width} />
            ))}
          </colgroup>
        ) : null}
        <thead>
          <tr>
            <th scope="colgroup" colSpan={columns} className="border-b py-1 text-left font-normal">
              {`${name} · ${formatYearMonth(sheet.month)}`}
            </th>
          </tr>
          <tr className="border-b">
            <th scope="col" className="py-1 text-left">
              Dia
            </th>
            <th scope="col" className="py-1 text-left">
              Marcações
            </th>
            {compared ? (
              <th scope="col" className="py-1 pl-2 text-right">
                Previsto
              </th>
            ) : null}
            <th scope="col" className="py-1 pl-2 text-right">
              Horas
            </th>
            {compared ? (
              <th scope="col" className="py-1 pl-2 text-right">
                Diferença
              </th>
            ) : null}
            <th scope="col" className="py-1 pl-2 text-left">
              Observação
            </th>
          </tr>
        </thead>
        <tbody>
          {days.map((day) => (
            <tr key={day.date} className="border-b align-top">
              <td className="py-1 pr-2 whitespace-nowrap tabular-nums">{dayLabel(day.date)}</td>
              <td className="py-1 tabular-nums">
                {day.pairs.length > 0 ? day.pairs.map((pair) => pairText(pair, { open: "print", nextDay: "plus", star: true })).join(" · ") : "—"}
                {day.disregarded.map((punch) => (
                  <span key={punch.punch_id} className="block">{`Desconsiderada: ${formatTime(punch.at)}`}</span>
                ))}
              </td>
              {compared ? (
                <td className="py-1 pl-2 text-right tabular-nums">
                  {day.expected_minutes != null ? formatDuration(day.expected_minutes) : "—"}
                </td>
              ) : null}
              <td className="py-1 pl-2 text-right tabular-nums">{day.pairs.length > 0 ? formatDuration(day.minutes) : "—"}</td>
              {compared ? (
                <td className="py-1 pl-2 text-right">
                  <Difference minutes={day.difference_minutes} />
                </td>
              ) : null}
              <td className="py-1 pl-2">{observationOf(day)}</td>
            </tr>
          ))}
        </tbody>
        <tfoot>
          <tr>
            <td colSpan={columns} className="py-2 font-semibold">
              {total}
            </td>
          </tr>
        </tfoot>
      </table>
      <section className="mt-4 flex break-inside-avoid flex-col gap-3 print:mt-[2mm] print:gap-[1mm]">
        {sheet.totals && hours ? (
          <div className="flex flex-col gap-1">
            <p className="font-semibold">
              {`Total ${periodText(sheet.month, hours.from, sheet.totals.until)}: Previsto ${formatDuration(hours.expected_minutes)} · Horas ${formatDuration(hours.worked_minutes)} · Diferença `}
              <Difference minutes={hours.difference_minutes} />
            </p>
            {counts ? <p>{counts}</p> : null}
            <p>{DIFFERENCE_NOTE}</p>
          </div>
        ) : null}
        {legendOf(days).map((line) => (
          <p key={line}>{line}</p>
        ))}
        {closing ? (
          <p>{`Mês fechado em ${formatDate(closing.created_at)}. Folha assinada em ${formatCalendarDate(closing.signed_on)}.`}</p>
        ) : null}
        {toCheck ? <p className="font-semibold">{toCheck}</p> : null}
        <p>
          <span className="font-semibold">{`Folha de ${formatYearMonth(sheet.month)}.`}</span> {DECLARATION}
        </p>
        <div className="mt-10 grid grid-cols-2 gap-8">
          <div className="flex flex-col border-t pt-1">
            <span>Funcionário</span>
            <span>{name}</span>
          </div>
          <div className="flex flex-col border-t pt-1">
            <span>Empregador</span>
            <span>{sheet.company_name ?? ""}</span>
          </div>
        </div>
        <p>Data da assinatura: ____ / ____ / ________</p>
      </section>
    </article>
  );
}

function PrintView({ id, month }: { id: string; month: string }) {
  const sheet = useTimeSheet(id, month);
  const canUpdate = useCan("time_punch:update");
  const title = `Folha de ponto de ${spokenMonth(month)}`;
  if (isForbidden(sheet.error)) return <ForbiddenState />;
  if (isNotFound(sheet.error)) return <NotFoundState listName="funcionários" listHref={EMPLOYEES_PATH} />;
  const data = sheet.data?.data;
  const serverTime = sheet.data?.meta.server_time;
  const trail: [{ label: string; href: string }, ...{ label: string; href: string }[]] = [
    { label: "Funcionários", href: EMPLOYEES_PATH },
    ...(data?.employee_name ? [{ label: data.employee_name, href: employeeHref(id) }] : []),
    { label: "Ponto", href: employeeTimeHref(id, month) },
  ];
  const closing = data && isClosed(data.closing) ? data.closing : null;
  const ended = serverTime ? monthEnded(month, serverTime) : true;
  const toCheck = data ? toCheckText(data, ended) : null;

  return (
    <div className="flex flex-col gap-4">
      <style ref={onlyWhileShown}>{PRINT_CSS}</style>
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={<PageBreadcrumb trail={trail} current="Folha" />}
        description="Na janela de impressão, escolha papel A4 e desmarque «Cabeçalhos e rodapés»."
        actions={
          <div className="flex w-full flex-col gap-2 sm:w-auto sm:flex-row">
            {sheet.error ? null : (
              <Button type="button" disabled={!data} onClick={() => window.print()}>
                <Printer aria-hidden="true" data-icon="inline-start" />
                Imprimir
              </Button>
            )}
            <Button asChild variant="outline">
              <Link href={employeeTimeHref(id, month)}>Voltar ao ponto</Link>
            </Button>
          </div>
        }
      />
      {data ? (
        closing ? (
          <Alert variant="success">
            <CheckCircle2 aria-hidden="true" />
            <AlertDescription>{`Mês fechado: folha assinada em ${formatCalendarDate(closing.signed_on)}.`}</AlertDescription>
          </Alert>
        ) : ended && toCheck ? (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>
              {`${toCheck} ${canUpdate ? "Toque em “Voltar ao ponto” e confira" : "Peça a quem ajusta o ponto para conferir"} antes de imprimir.`}
            </AlertDescription>
          </Alert>
        ) : ended ? (
          <Alert variant="info">
            <Info aria-hidden="true" />
            <AlertDescription>
              {`Confira a folha antes de imprimir. Depois que ${data.employee_name ?? "o funcionário"} assinar, `}
              {canUpdate ? "feche o mês." : "peça a quem ajusta o ponto para fechar o mês."}
            </AlertDescription>
          </Alert>
        ) : (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>Este mês ainda não terminou. A folha sai marcada como parcial e não deve ser assinada.</AlertDescription>
          </Alert>
        )
      ) : null}
      {sheet.isPending ? (
        <div role="status" aria-busy="true" className="mx-auto flex w-full max-w-[180mm] flex-col gap-2 border p-6">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-5 w-48" />
          <Skeleton className="h-5 w-64" />
          {Array.from({ length: 12 }, (_, index) => (
            <Skeleton key={index} className="h-4" />
          ))}
          <Skeleton className="mt-6 h-10" />
        </div>
      ) : data && serverTime ? (
        <TimeSheetPaper sheet={data} serverTime={serverTime} />
      ) : (
        <ErrorAlert message={errorMessage(sheet.error)} onRetry={() => void sheet.refetch()} />
      )}
    </div>
  );
}

export function TimeSheetPrintPage({ id, month }: { id: string; month: string }) {
  const canRead = useCan("time_punch:read");
  if (!canRead) return <ForbiddenState />;
  if (!isYearMonth(month)) return <NotFoundState listName="funcionários" listHref={EMPLOYEES_PATH} />;
  return <PrintView id={id} month={month} />;
}
