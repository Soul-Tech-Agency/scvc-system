"use client";

import { ChevronLeft, ChevronRight, Info, Star } from "lucide-react";
import { createParser, useQueryState } from "nuqs";
import { createContext, useContext, useEffect, useId, useState, type ReactNode } from "react";

import { DateInput } from "@/components/shared/date-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { LinkedText } from "@/components/shared/external-link";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { LoadingState } from "@/components/shared/loading-state";
import { MediaViewer } from "@/components/shared/media-viewer";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCaption, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount, formatDate, formatDateTimeText, formatTime } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";
import { addDays } from "@/lib/period";
import { useToday } from "@/lib/use-now";
import { cn } from "@/lib/utils";
import { isCalendarDate } from "@/lib/validators";

import { useDailyReport, type DailyReport } from "../api/daily-report";
import { numberOf, viewerItems } from "../lib/attachment-viewer";
import { ofKind } from "../lib/chosen-media";
import {
  NETWORK_TEXT,
  TASK_STATUS_LABELS,
  observationHref,
  personName,
  routineRunHref,
  scoreText,
  taskHref,
} from "../lib/labels";
import { longDay } from "../lib/routines";
import { canOpenTask } from "../lib/task-access";
import { OBSERVATION_MESSAGES } from "../schemas/observation-schema";
import { PreviewButton } from "./attachment-preview";
import { ResponsibleNames } from "./responsible-names";
import { ObservationSituationBadge, RunStatusBadge } from "./task-badges";

type Sector = DailyReport["areas"][number]["sectors"][number];
type Reported = Sector["points"][number]["observations"][number];
type Run = DailyReport["routines"][number];
type Place = { date: string; sector: string; point: string | null };

const TEXTS = {
  title: "Relatório do dia",
  day: "Dia do relatório",
  nobody: "Ninguém registrou vistoria neste dia.",
  visited: "Setores visitados",
  noneVisited: "Nenhuma vistoria registrada neste dia.",
  toVisit: "Falta visitar",
  noneToVisit: "Nenhum setor ficou sem visita.",
  never: "Nunca visitado",
  files: "Fotos e vídeos",
  routines: "Rotinas",
  noRoutine: "Nenhuma rotina ficou pendente.",
};

const ViewingContext = createContext<(isViewing: boolean) => void>(() => undefined);

const NAMES = new Intl.ListFormat("pt-BR", { type: "conjunction" });

const dayParser = createParser({
  parse: (value: string) => (isCalendarDate(value) ? value : null),
  serialize: (value: string) => value,
});

function amount(count: number, one: string, many: string, none: string): string {
  if (count === 0) return none;
  return count === 1 ? `1 ${one}` : `${formatCount(count)} ${many}`;
}

export function countsText({ areas, not_visited: toVisit, routines }: DailyReport): string {
  const visited = areas.reduce((total, { sectors }) => total + sectors.length, 0);
  const undone = routines.filter((run) => run.status === "pending");
  const isOver = undone.every((run) => run.not_done);
  const [one, many] = isOver ? ["rotina não feita", "rotinas não feitas"] : ["rotina pendente", "rotinas pendentes"];
  return [
    amount(visited, "setor visitado", "setores visitados", "Nenhum setor visitado"),
    amount(toVisit.length, "falta visitar", "faltam visitar", "nenhum setor falta"),
    amount(undone.length, one, many, "nenhuma rotina não feita"),
  ].join(" · ");
}

function counted(title: string, count: number): string {
  return count === 0 ? title : `${title} (${formatCount(count)})`;
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section aria-labelledby={id} className="flex flex-col gap-4">
      <h2 id={id} className="text-lg font-semibold">
        {title}
      </h2>
      {children}
    </section>
  );
}

function LinkFor({ canOpen, href, children }: { canOpen: boolean; href: string; children: ReactNode }) {
  if (!canOpen) return <span className="wrap-anywhere">{children}</span>;
  return (
    <TextLink href={href} className="wrap-anywhere max-md:inline-flex max-md:min-h-11 max-md:items-center">
      {children}
    </TextLink>
  );
}

function DayControl({ day, today, onChange }: { day: string; today: string; onChange: (day: string) => void }) {
  const errorId = useId();
  const [text, setText] = useState(day);
  const [shown, setShown] = useState(day);
  if (shown !== day) {
    setShown(day);
    setText(day);
  }
  const isFuture = isCalendarDate(text) && text > today;
  return (
    <div className="flex flex-col gap-2 pb-6">
      <div className="flex flex-wrap items-center gap-2">
        <Button
          type="button"
          variant="outline"
          size="icon"
          className="size-11"
          aria-label="Dia anterior"
          onClick={() => onChange(addDays(day, -1))}
        >
          <ChevronLeft aria-hidden="true" />
        </Button>
        <DateInput
          aria-label={TEXTS.day}
          aria-invalid={isFuture || undefined}
          aria-describedby={isFuture ? errorId : undefined}
          value={text}
          onChange={(next) => {
            setText(next);
            if (isCalendarDate(next) && next <= today) onChange(next);
          }}
          className="h-11 w-40 max-md:flex-1"
        />
        <Button
          type="button"
          variant="outline"
          size="icon"
          className="size-11"
          aria-label="Próximo dia"
          disabled={day === today}
          onClick={() => onChange(addDays(day, 1))}
        >
          <ChevronRight aria-hidden="true" />
        </Button>
        <Button
          type="button"
          variant="outline"
          className="h-11 max-md:w-full"
          disabled={day === today}
          onClick={() => onChange(today)}
        >
          Hoje
        </Button>
      </div>
      {isFuture ? <FieldErrorMessage id={errorId} message={OBSERVATION_MESSAGES.future} /> : null}
    </div>
  );
}

function RecordedOn({ record }: { record: Reported["record_of"] }) {
  const canReadTasks = useCan("task:read");
  const canReadRuns = useCan("routine:read");
  const { id, task_number: number, routine_title: title } = record;
  if (id !== null && number !== null) {
    return <LinkFor canOpen={canReadTasks} href={taskHref(id)}>{`Na tarefa nº ${number}`}</LinkFor>;
  }
  if (id !== null && title !== null) {
    return <LinkFor canOpen={canReadRuns} href={routineRunHref(id)}>{`Na rotina ${title}`}</LinkFor>;
  }
  return null;
}

function OpenedTask({ task }: { task: NonNullable<Reported["opened_task"]> }) {
  const canReadTasks = useCan("task:read");
  return (
    <LinkFor canOpen={canOpenTask(canReadTasks, task)} href={taskHref(task.id)}>
      {`Abriu a tarefa nº ${task.number} · ${TASK_STATUS_LABELS[task.status]}`}
    </LinkFor>
  );
}

function ObservationPreviews({ observation, place }: { observation: Reported; place: Place }) {
  const [viewing, setViewing] = useState<number | null>(null);
  const onViewing = useContext(ViewingContext);
  const files = observation.attachments.filter(({ removed_at }) => removed_at === null);
  const isViewing = viewing !== null && viewing < files.length;

  useEffect(() => {
    if (!isViewing) return;
    onViewing(true);
    return () => onViewing(false);
  }, [isViewing, onViewing]);

  if (files.length === 0) return null;
  return (
    <>
      <ul aria-label={TEXTS.files} className="flex flex-wrap gap-2">
        {files.map((attachment, index) => (
          <li key={attachment.id} className="flex w-18 flex-col gap-1">
            <PreviewButton
              observationId={observation.id}
              attachment={attachment}
              number={numberOf(attachment, files)}
              total={ofKind(files, attachment.kind).length}
              onOpen={() => setViewing(index)}
              className="size-18"
            />
          </li>
        ))}
      </ul>
      <MediaViewer
        items={viewerItems({ id: observation.id, ...place }, files)}
        index={viewing}
        onIndexChange={setViewing}
        onClose={() => setViewing(null)}
      />
    </>
  );
}

function ReportedObservation({ observation, place }: { observation: Reported; place: Place }) {
  const { id, author, created_at: createdAt, opened_task: opened, record_of: record } = observation;
  const isSameDay = formatDate(createdAt) === formatCalendarDate(place.date);
  const when = isSameDay ? formatTime(createdAt) : `registrada em ${formatDateTimeText(createdAt)}`;
  return (
    <li className="flex flex-col gap-2 py-3 first:pt-0 last:pb-0">
      <div className="flex flex-col md:flex-row md:items-start md:justify-between md:gap-4">
        <div className="flex min-w-0 flex-col gap-1 md:gap-2">
          <div className="flex flex-col items-start gap-1 md:flex-row md:gap-2">
            <ObservationSituationBadge situation={observation.situation} />
            <p className="min-w-0">
              <LinkedText text={observation.text} />
            </p>
          </div>
          {record.id !== null || opened ? (
            <p className="flex flex-wrap items-center gap-x-4 gap-y-1 text-sm">
              <RecordedOn record={record} />
              {opened ? <OpenedTask task={opened} /> : null}
            </p>
          ) : null}
        </div>
        <p className="flex flex-wrap items-center gap-x-3 text-sm text-muted-foreground tabular-nums md:max-w-2/5 md:shrink-0 md:justify-end">
          <span className="wrap-anywhere">{`${personName(author)} · ${when}`}</span>
          <TextLink
            href={observationHref(id)}
            aria-label={`Abrir a observação ${isSameDay ? `das ${when}` : when}`}
            className="max-md:inline-flex max-md:min-h-11 max-md:items-center"
          >
            Abrir
          </TextLink>
        </p>
      </div>
      <ObservationPreviews observation={observation} place={place} />
    </li>
  );
}

function PointObservations({ observations, place }: { observations: Reported[]; place: Place }) {
  const id = useId();
  return (
    <div className="flex flex-col gap-2">
      {place.point !== null ? (
        <p id={id} className="text-sm font-semibold wrap-anywhere">
          {place.point}
        </p>
      ) : null}
      <ul aria-labelledby={place.point !== null ? id : undefined} className="flex flex-col divide-y">
        {observations.map((observation) => (
          <ReportedObservation key={observation.id} observation={observation} place={place} />
        ))}
      </ul>
    </div>
  );
}

function VisitedSector({ sector, date }: { sector: Sector; date: string }) {
  return (
    <div className="surface flex flex-col gap-4 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h4 className="font-medium wrap-anywhere">{sector.name}</h4>
        <StatusBadge variant="outline" icon={Star} label={scoreText(sector.score)} />
      </div>
      {sector.points.map(({ point, observations }) => (
        <PointObservations key={point ?? ""} observations={observations} place={{ date, sector: sector.name, point }} />
      ))}
    </div>
  );
}

function SectorsToVisit({ date, sectors }: { date: string; sectors: DailyReport["not_visited"] }) {
  if (sectors.length === 0) return <p>{TEXTS.noneToVisit}</p>;
  return (
    <div className="surface">
      <Table>
        <TableCaption className="sr-only">{`Setores que não foram visitados em ${formatCalendarDate(date)}`}</TableCaption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col">Setor</TableHead>
            <TableHead scope="col" className="max-md:hidden">
              Área
            </TableHead>
            <TableHead scope="col">Última visita</TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {sectors.map(({ area, sector, last_observed_on: last }) => (
            <TableRow key={sector.id}>
              <TableHead scope="row" className="py-2 font-normal whitespace-normal">
                <span className="wrap-anywhere">{sector.name}</span>
                <span className="block text-muted-foreground wrap-anywhere md:hidden">{area.name}</span>
              </TableHead>
              <TableCell className="whitespace-normal wrap-anywhere max-md:hidden">{area.name}</TableCell>
              <TableCell className="tabular-nums">
                {last ? formatCalendarDate(last) : <span className="text-muted-foreground">{TEXTS.never}</span>}
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}

function RunGroup({ title, runs }: { title: string; runs: Run[] }) {
  const id = useId();
  const canReadRuns = useCan("routine:read");
  if (runs.length === 0) return null;
  return (
    <div className="flex flex-col gap-2">
      <h3 id={id} className="font-semibold">
        {counted(title, runs.length)}
      </h3>
      <ul aria-labelledby={id} className="divide-y surface">
        {runs.map((run) => {
          const unchecked = run.unchecked_items.join(", ");
          const showsPeople = run.status === "pending" || run.late;
          return (
            <li key={run.run_id} className="flex flex-col items-start gap-1 px-4 py-3">
              <p className="wrap-anywhere">
                <LinkFor canOpen={canReadRuns} href={routineRunHref(run.run_id)}>
                  {run.title}
                </LinkFor>
                {showsPeople ? " · " : `: ${unchecked}`}
                {showsPeople ? <ResponsibleNames people={run.responsibles} empty="" /> : null}
              </p>
              {run.late ? <RunStatusBadge run={run} /> : null}
              {run.late && unchecked ? (
                <p className="text-sm text-muted-foreground wrap-anywhere">{`Itens sem marcar: ${unchecked}`}</p>
              ) : null}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function ReportBody({ report }: { report: DailyReport }) {
  const { areas, date, inspected_by: people, not_visited: toVisit, routines } = report;
  return (
    <>
      <div className="flex flex-col gap-1">
        <p>{people.length === 0 ? TEXTS.nobody : `Vistoria feita por ${NAMES.format(people.map(personName))}.`}</p>
        <p className="text-sm text-muted-foreground tabular-nums">{countsText(report)}</p>
      </div>
      <Section title={TEXTS.visited}>
        {areas.length === 0 ? (
          <Alert variant="info" role="note">
            <Info aria-hidden="true" />
            <AlertDescription>{TEXTS.noneVisited}</AlertDescription>
          </Alert>
        ) : (
          areas.map((area) => (
            <div key={area.id} className="flex flex-col gap-3">
              <h3 className="font-semibold wrap-anywhere">{area.name}</h3>
              {area.sectors.map((sector) => (
                <VisitedSector key={sector.id} sector={sector} date={date} />
              ))}
            </div>
          ))
        )}
      </Section>
      <Section title={counted(TEXTS.toVisit, toVisit.length)}>
        <SectorsToVisit date={date} sectors={toVisit} />
      </Section>
      <Section title={TEXTS.routines}>
        {routines.length === 0 ? <p>{TEXTS.noRoutine}</p> : null}
        <RunGroup title="Pendentes" runs={routines.filter((run) => run.status === "pending" && !run.not_done)} />
        <RunGroup title="Não feitas" runs={routines.filter((run) => run.not_done)} />
        <RunGroup title="Feitas com atraso" runs={routines.filter((run) => run.late)} />
        <RunGroup title="Feitas com itens sem marcar" runs={routines.filter((run) => run.status === "done" && !run.late)} />
      </Section>
    </>
  );
}

function Report() {
  const now = useToday();
  const [today, setToday] = useState(now);
  const [isViewing, setIsViewing] = useState(false);
  if (!isViewing && today !== now) setToday(now);
  const [chosen, setChosen] = useQueryState("dia", dayParser);
  const day = chosen !== null && chosen < today ? chosen : today;
  const report = useDailyReport(day);
  const { data, error, isLoading, isPaused, isPlaceholderData } = report;
  const isUnread = isPaused && (data === undefined || isPlaceholderData);

  if (isForbidden(usePageError(report))) return <ForbiddenState />;

  return (
    <div className="mx-auto flex w-full max-w-4xl flex-col">
      <PageHeader title={TEXTS.title} description={longDay(day)} />
      <DayControl day={day} today={today} onChange={(next) => void setChosen(next === today ? null : next)} />
      <p role="status" className="sr-only">
        {data ? `Relatório de ${formatCalendarDate(data.date)}` : null}
      </p>
      {isLoading ? <LoadingState rows={6} mobileRows={6} /> : null}
      {error || isUnread ? (
        <ErrorAlert
          message={error ? errorMessage(error) : NETWORK_TEXT}
          onRetry={() => void report.refetch()}
          className="mb-6"
        />
      ) : null}
      {data ? (
        <div
          aria-busy={isPlaceholderData || undefined}
          className={cn("flex flex-col gap-8", isPlaceholderData && "opacity-60")}
        >
          <ViewingContext.Provider value={setIsViewing}>
            <ReportBody report={data} />
          </ViewingContext.Provider>
        </div>
      ) : null}
    </div>
  );
}

export function DailyReportPage() {
  const canRead = useCan("observation:read");
  return canRead ? <Report /> : <ForbiddenState />;
}
