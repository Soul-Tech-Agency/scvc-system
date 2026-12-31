"use client";

import { CalendarCheck, CheckCircle2, ChevronRight, Footprints, Info, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { useQueryStates } from "nuqs";
import { useEffect, useId, useRef } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { CreateLink } from "@/components/shared/list-parts";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate, formatCount } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import { cn } from "@/lib/utils";

import { useEverySector, type Sector } from "../api/areas";
import { useDailyReport, type DailyReport } from "../api/daily-report";
import { ROUND_VIEWS, roundParams, roundUrl, type RoundView } from "../lib/inspection-round";
import {
  DAILY_REPORT_PATH,
  NEW_OBSERVATION_PATH,
  NEW_SECTOR_PATH,
  NO_CARETAKER,
  frequencyText,
  observationCountText,
  scoreText,
} from "../lib/labels";
import { longDay } from "../lib/routines";
import { ResponsibleNames } from "./responsible-names";
import { CardsSkeleton } from "./work-item-card";

type Visit = { kind: "missing" | "visited" | "not_due"; line: string | null };
type Row = { sector: Sector; visit: Visit | null };

const TEXTS = {
  title: "Vistoria de hoje",
  report: "Ver o relatório do dia",
  allVisited: "Todos os setores que pedem visita hoje já foram visitados.",
  unseen: "Você não vê o que já foi registrado hoje. Registre em cada setor por onde passar.",
  unread: "Não foi possível ver o que já foi visitado hoje.",
  lookAt: "O que olhar",
  record: "Registrar observação",
  recordAgain: "Registrar outra observação",
  emptyTitle: "Nenhum setor cadastrado",
  emptyText: "A vistoria passa por cada setor da companhia.",
  registerFirst: "Cadastre os setores para começar.",
  askAnOwner: "Peça a um dono para cadastrar os setores.",
  registerSector: "Cadastrar setor",
};

const BADGES: Record<Visit["kind"], { variant: StatusBadgeVariant; icon: LucideIcon; label: string }> = {
  missing: { variant: "warning", icon: Footprints, label: "Falta visitar" },
  visited: { variant: "success", icon: CheckCircle2, label: "Visitado hoje" },
  not_due: { variant: "outline", icon: CalendarCheck, label: "Não precisa hoje" },
};

function missingText(count: number): string {
  if (count === 0) return "Nenhum setor falta";
  return count === 1 ? "Falta 1 setor" : `Faltam ${formatCount(count)} setores`;
}

function visitedText(count: number): string {
  if (count === 0) return "nenhum visitado";
  return count === 1 ? "1 visitado" : `${formatCount(count)} visitados`;
}

function visitOf(sectorId: string, { areas, not_visited: missing }: DailyReport): Visit {
  const due = missing.find(({ sector }) => sector.id === sectorId);
  if (due) {
    const last = due.last_observed_on;
    return { kind: "missing", line: last ? `Última visita ${formatCalendarDate(last)}` : "Nunca visitado" };
  }
  const seen = areas.flatMap(({ sectors }) => sectors).find(({ id }) => id === sectorId);
  if (!seen) return { kind: "not_due", line: null };
  const count = seen.points.reduce((total, { observations }) => total + observations.length, 0);
  return { kind: "visited", line: `${observationCountText(count)} · ${scoreText(seen.score)}` };
}

function rowToFocus(rows: Row[], shown: Row[], back: Row): string | undefined {
  return [...rows.slice(rows.indexOf(back)), ...rows].find((row) => shown.includes(row))?.sector.id;
}

function SectorCard({ sector, visit, view }: Row & { view: RoundView | null }) {
  const action = visit?.kind === "visited" ? TEXTS.recordAgain : TEXTS.record;
  return (
    <li className="surface flex flex-col gap-2 p-4">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <h3
          tabIndex={-1}
          data-work-item={sector.id}
          className="min-w-0 rounded-sm text-base font-medium wrap-anywhere outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {sector.name}
        </h3>
        {visit ? <StatusBadge {...BADGES[visit.kind]} /> : null}
      </div>
      <p className="text-sm text-muted-foreground">
        <ResponsibleNames people={sector.caretakers} empty={NO_CARETAKER} />
        {` · ${frequencyText(sector.frequency_days).toLowerCase()}`}
      </p>
      {visit?.line ? <p className="text-sm tabular-nums">{visit.line}</p> : null}
      {sector.what_to_look_at ? (
        <Collapsible>
          <CollapsibleTrigger asChild>
            <Button
              type="button"
              variant="ghost"
              aria-label={`${TEXTS.lookAt} em ${sector.name}`}
              className="group -ml-2 self-start"
            >
              <ChevronRight aria-hidden="true" className="transition-transform group-data-[state=open]:rotate-90" />
              {TEXTS.lookAt}
            </Button>
          </CollapsibleTrigger>
          <CollapsibleContent>
            <p className="pb-2 text-base whitespace-pre-line wrap-anywhere">{sector.what_to_look_at}</p>
          </CollapsibleContent>
        </Collapsible>
      ) : null}
      <Button asChild variant="outline" className="w-full">
        <Link
          href={roundUrl(NEW_OBSERVATION_PATH, { setor: sector.id, ver: view })}
          aria-label={`${action} em ${sector.name}`}
        >
          {action}
        </Link>
      </Button>
    </li>
  );
}

function SectorList({ rows, view }: { rows: Row[]; view: RoundView | null }) {
  const id = useId();
  const areas = [...new Map(rows.map(({ sector }) => [sector.area.id, sector.area])).values()];
  return (
    <div className="flex flex-col gap-6">
      {areas.map((area) => (
        <section key={area.id} aria-labelledby={`${id}-${area.id}`} className="flex flex-col gap-3">
          <h2 id={`${id}-${area.id}`} className="text-lg font-semibold wrap-anywhere">
            {area.name}
          </h2>
          <ul aria-labelledby={`${id}-${area.id}`} className="flex flex-col gap-3">
            {rows
              .filter(({ sector }) => sector.area.id === area.id)
              .map(({ sector, visit }) => (
                <SectorCard key={sector.id} sector={sector} visit={visit} view={view} />
              ))}
          </ul>
        </section>
      ))}
    </div>
  );
}

function Round() {
  const canRead = useCan("observation:read");
  const canRegisterSector = useCan("sector:create");
  const today = todayInBrasilia();
  const sectors = useEverySector();
  const report = useDailyReport(today, { enabled: canRead });
  const [{ setor: from, ver }, setUrl] = useQueryStates(roundParams);
  const list = useRef<HTMLDivElement>(null);
  const hasFocused = useRef(false);

  const canSee = canRead && !isForbidden(report.error);
  const day = canSee ? report.data : undefined;
  const rows = (sectors.data ?? []).map(
    (sector): Row => ({ sector, visit: day ? visitOf(sector.id, day) : null }),
  );
  const missing = rows.filter(({ visit }) => visit?.kind === "missing");
  const visited = rows.filter(({ visit }) => visit?.kind === "visited");
  const usualView = missing.length > 0 ? "faltam" : "todos";
  const view = day ? (ver ?? usualView) : "todos";
  const shown = view === "faltam" ? missing : rows;

  const isPending = sectors.isPending || (canRead && report.isPending);
  const isFetching = sectors.isFetching || report.isFetching;
  const isReadAgain = sectors.isFetchedAfterMount && (!canRead || report.isFetchedAfterMount);
  const back = rows.find(({ sector }) => sector.id === from);
  const isBack = back !== undefined && isReadAgain;
  const toFocus = back ? rowToFocus(rows, shown, back) : undefined;

  useEffect(() => {
    if (!isBack || hasFocused.current) return;
    hasFocused.current = true;
    const title = list.current?.querySelector<HTMLElement>(`[data-work-item="${toFocus}"]`);
    if (title) title.focus();
    else focusPageHeading();
  }, [isBack, toFocus]);

  let summary: string | undefined;
  if (!isPending && rows.length > 0) {
    summary = day
      ? `${missingText(missing.length)} · ${visitedText(visited.length)}`
      : `Setores: ${formatCount(rows.length)}`;
  }

  let status = "";
  if (back && isReadAgain && day) {
    const seen = back.visit?.kind === "visited" ? `${back.sector.name} visitado. ` : "";
    status = `${seen}${missingText(missing.length)}.`;
  }

  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col gap-4">
      <PageHeader title={TEXTS.title} count={summary} description={longDay(today)} className="pb-0" />
      {canSee ? (
        <TextLink href={DAILY_REPORT_PATH} className="self-start py-2.5">
          {TEXTS.report}
        </TextLink>
      ) : null}
      <p role="status" className="sr-only">
        {status}
      </p>
      {isPending ? <CardsSkeleton /> : null}
      {!isPending && sectors.error ? (
        <ErrorAlert message={errorMessage(sectors.error)} onRetry={() => void sectors.refetch()} />
      ) : null}
      {!isPending && sectors.data?.length === 0 ? (
        <EmptyState
          icon={Footprints}
          title={TEXTS.emptyTitle}
          description={`${TEXTS.emptyText} ${canRegisterSector ? TEXTS.registerFirst : TEXTS.askAnOwner}`}
          action={
            canRegisterSector ? <CreateLink href={NEW_SECTOR_PATH}>{TEXTS.registerSector}</CreateLink> : null
          }
        />
      ) : null}
      {!isPending && rows.length > 0 ? (
        <div
          ref={list}
          aria-busy={isFetching || undefined}
          className={cn("flex flex-col gap-4", isFetching && "opacity-60")}
        >
          {canSee && report.error ? (
            <ErrorAlert
              message={day ? errorMessage(report.error) : TEXTS.unread}
              onRetry={() => void report.refetch()}
            />
          ) : null}
          {canSee ? null : (
            <Alert variant="info" role="note">
              <Info aria-hidden="true" />
              <AlertDescription>{TEXTS.unseen}</AlertDescription>
            </Alert>
          )}
          {day ? (
            <Tabs
              value={view}
              onValueChange={(next) => {
                const chosen = ROUND_VIEWS.find((each) => each === next);
                void setUrl({ ver: chosen === usualView ? null : chosen });
              }}
            >
              <TabsList className="max-md:grid max-md:h-auto max-md:w-full max-md:grid-cols-2">
                <TabsTrigger
                  value="faltam"
                  className="max-md:h-11"
                  aria-label={`Faltam, ${formatCount(missing.length)}`}
                >
                  {`Faltam (${formatCount(missing.length)})`}
                </TabsTrigger>
                <TabsTrigger
                  value="todos"
                  className="max-md:h-11"
                  aria-label={`Todos, ${formatCount(rows.length)}`}
                >
                  {`Todos (${formatCount(rows.length)})`}
                </TabsTrigger>
              </TabsList>
              <TabsContent value={view} className="flex flex-col gap-4 pt-2">
                {missing.length === 0 ? (
                  <Alert variant="success" role="note">
                    <CheckCircle2 aria-hidden="true" />
                    <AlertDescription>{TEXTS.allVisited}</AlertDescription>
                  </Alert>
                ) : null}
                <SectorList rows={shown} view={ver} />
              </TabsContent>
            </Tabs>
          ) : (
            <SectorList rows={rows} view={ver} />
          )}
        </div>
      ) : null}
    </div>
  );
}

export function InspectionRoundPage() {
  const canRecord = useCan("observation:create");
  return canRecord ? <Round /> : <ForbiddenState />;
}
