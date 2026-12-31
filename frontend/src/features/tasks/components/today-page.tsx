"use client";

import { useQuery, type UseQueryResult } from "@tanstack/react-query";
import { Sun } from "lucide-react";
import Link from "next/link";
import { useId, type ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage } from "@/lib/api/api-error";
import { formatCount } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import { useToday } from "@/lib/use-now";

import { sectorListQueryOptions } from "../api/areas";
import { useDailyReport } from "../api/daily-report";
import { useMyRoutineRuns, type RoutineRun } from "../api/routine-runs";
import { useMyTasks } from "../api/tasks";
import { ALL_VISITED, ROUND_TITLE } from "../lib/inspection-round";
import {
  INSPECTION_PATH,
  MY_TASKS_PATH,
  NETWORK_TEXT,
  itemCountText,
  routineRunHref,
  taskContext,
  taskHref,
} from "../lib/labels";
import { longDay } from "../lib/routines";
import { RunStatusBadge, TaskSituationBadge } from "./task-badges";
import { CardsSkeleton, WorkItemCard } from "./work-item-card";

export const TODAY_TEXTS = {
  title: "Hoje",
  routines: "Rotinas de hoje",
  tasks: "Tarefas para hoje",
  noneDue: "Nenhuma tarefa atrasada nem para hoje.",
  recordEach: "Registre o que viu em cada setor.",
  doRound: "Fazer a vistoria",
  seeRound: "Ver a vistoria",
  emptyTitle: "Nada para você hoje",
  emptyText: "Quando houver uma rotina ou uma tarefa para você, ela aparece aqui.",
};

const TASKS_SHOWN = 5;

function doneText(done: number, total: number): string {
  return `${formatCount(done)} de ${formatCount(total)} ${total === 1 ? "feita" : "feitas"}`;
}

function runContext({ area, sector, items }: RoutineRun): string {
  return `${sector?.name ?? area.name} · ${items.length === 0 ? "sem itens" : itemCountText(items.length)}`;
}

function roundText(missing: number | undefined): string {
  if (missing === undefined) return TODAY_TEXTS.recordEach;
  if (missing === 0) return ALL_VISITED;
  return missing === 1 ? "1 setor falta visitar." : `${formatCount(missing)} setores faltam visitar.`;
}

function readOn<T>(day: string, { data, dataUpdatedAt, error, isFetching, refetch }: UseQueryResult<T>) {
  const isOfDay = todayInBrasilia(new Date(dataUpdatedAt)) === day;
  return { data: isOfDay ? data : undefined, error, isLoading: isFetching && !isOfDay, refetch };
}

function useRound(today: string) {
  const canRecord = useCan("observation:create");
  const canRead = useCan("observation:read");
  const report = useDailyReport(today, { enabled: canRecord && canRead });
  const canSee = canRead && !isForbidden(report.error);
  const day = canSee ? report.data : undefined;
  const namesSectors = day !== undefined && day.areas.length + day.not_visited.length > 0;
  const sectors = useQuery({
    ...sectorListQueryOptions({ per_page: 1 }),
    enabled: canRecord && !namesSectors && !report.isLoading,
  });
  return {
    isShown: canRecord && (namesSectors || (sectors.data?.meta.total ?? 0) > 0),
    isLoading: report.isLoading || sectors.isLoading,
    missing: day?.not_visited.length,
    query: canSee ? report : sectors,
  };
}

function Block({
  title,
  count,
  query,
  action,
  children,
}: {
  title: string;
  count?: string;
  query: { data: unknown; error: unknown; isLoading: boolean; refetch: () => unknown };
  action?: ReactNode;
  children: ReactNode;
}) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <div className="flex flex-wrap items-baseline justify-between gap-x-3">
        <h2 id={headingId} className="text-lg font-semibold">
          {title}
        </h2>
        {count ? <p className="text-sm text-muted-foreground tabular-nums">{count}</p> : null}
      </div>
      {query.isLoading ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-3">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-28 rounded-lg" />
          <Skeleton className="h-28 rounded-lg" />
        </div>
      ) : (
        <>
          {query.data === undefined ? (
            <ErrorAlert
              message={query.error ? errorMessage(query.error) : NETWORK_TEXT}
              onRetry={() => void query.refetch()}
            />
          ) : (
            children
          )}
          {action}
        </>
      )}
    </section>
  );
}

function Today({ today }: { today: string }) {
  const runs = readOn(today, useMyRoutineRuns());
  const tasks = readOn(today, useMyTasks());
  const round = useRound(today);
  const myRuns = runs.data?.data ?? [];
  const pending = myRuns.filter((run) => run.status === "pending");
  const done = myRuns.filter((run) => run.status === "done");
  const total = tasks.data?.meta.total ?? 0;
  const due = (tasks.data?.data ?? []).filter(({ situation }) => situation === "overdue" || situation === "due_today");
  const noRuns = runs.data !== undefined && myRuns.length === 0;
  const noTasks = tasks.data !== undefined && total === 0;
  const isEmpty = noRuns && noTasks && !round.isShown;

  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col">
      <PageHeader title={TODAY_TEXTS.title} description={longDay(today)} />
      <div className="flex flex-col gap-8">
        {isEmpty && round.isLoading ? <CardsSkeleton /> : null}
        {isEmpty && !round.isLoading ? (
          <EmptyState icon={Sun} title={TODAY_TEXTS.emptyTitle} description={TODAY_TEXTS.emptyText} />
        ) : null}
        {noRuns ? null : (
          <Block title={TODAY_TEXTS.routines} count={runs.data ? doneText(done.length, myRuns.length) : undefined} query={runs}>
            <ul className="flex flex-col gap-3">
              {[...pending, ...done].map((run) => (
                <WorkItemCard
                  key={run.id}
                  id={run.id}
                  title={run.title}
                  href={routineRunHref(run.id)}
                  context={runContext(run)}
                  badges={<RunStatusBadge run={run} />}
                />
              ))}
            </ul>
          </Block>
        )}
        {noTasks ? null : (
          <Block title={due.length > 0 ? `${TODAY_TEXTS.tasks} (${formatCount(due.length)})` : TODAY_TEXTS.tasks} query={tasks}>
            {due.length > 0 ? (
              <ul className="flex flex-col gap-3">
                {due.slice(0, TASKS_SHOWN).map((task) => (
                  <WorkItemCard
                    key={task.id}
                    id={task.id}
                    title={task.title}
                    href={taskHref(task.id)}
                    context={taskContext(task)}
                    badges={<TaskSituationBadge situation={task.situation} daysLate={task.days_late} />}
                  />
                ))}
              </ul>
            ) : (
              <p>{TODAY_TEXTS.noneDue}</p>
            )}
            <TextLink href={MY_TASKS_PATH} className="self-start py-2.5">
              {`Ver todas as minhas tarefas (${formatCount(total)})`}
            </TextLink>
          </Block>
        )}
        {round.isShown ? (
          <Block
            title={ROUND_TITLE}
            query={round.query}
            action={
              <Button asChild variant={round.missing === 0 ? "outline" : "default"} className="md:self-start">
                <Link href={INSPECTION_PATH}>
                  {round.missing === 0 ? TODAY_TEXTS.seeRound : TODAY_TEXTS.doRound}
                </Link>
              </Button>
            }
          >
            <p>{roundText(round.missing)}</p>
          </Block>
        ) : null}
      </div>
    </div>
  );
}

export function TodayPage() {
  const today = useToday();
  return <Today key={today} today={today} />;
}
