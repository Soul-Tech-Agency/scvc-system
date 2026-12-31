"use client";

import { Sun } from "lucide-react";
import { useId, type ReactNode } from "react";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Skeleton } from "@/components/ui/skeleton";
import { errorMessage } from "@/lib/api/api-error";
import { formatCount } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";

import { useMyRoutineRuns, type RoutineRun } from "../api/routine-runs";
import { useMyTasks } from "../api/tasks";
import { MY_TASKS_PATH, itemCountText, routineRunHref, taskContext, taskHref } from "../lib/labels";
import { longDay } from "../lib/routines";
import { RunStatusBadge, TaskSituationBadge } from "./task-badges";
import { WorkItemCard } from "./work-item-card";

export const TODAY_TEXTS = {
  title: "Hoje",
  routines: "Rotinas de hoje",
  tasks: "Tarefas para hoje",
  noneDue: "Nenhuma tarefa atrasada nem para hoje.",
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

function Block({
  title,
  count,
  query,
  children,
}: {
  title: string;
  count?: string;
  query: { data: unknown; error: unknown; isPending: boolean; refetch: () => unknown };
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
      {query.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-3">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-28 rounded-lg" />
          <Skeleton className="h-28 rounded-lg" />
        </div>
      ) : query.data === undefined ? (
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      ) : (
        children
      )}
    </section>
  );
}

export function TodayPage() {
  const runs = useMyRoutineRuns();
  const tasks = useMyTasks();
  const myRuns = runs.data?.data ?? [];
  const pending = myRuns.filter((run) => run.status === "pending");
  const done = myRuns.filter((run) => run.status === "done");
  const total = tasks.data?.meta.total ?? 0;
  const due = (tasks.data?.data ?? []).filter(({ situation }) => situation === "overdue" || situation === "due_today");
  const noRuns = runs.data !== undefined && myRuns.length === 0;
  const noTasks = tasks.data !== undefined && total === 0;

  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col">
      <PageHeader title={TODAY_TEXTS.title} description={longDay(todayInBrasilia())} />
      <div className="flex flex-col gap-8">
        {noRuns && noTasks ? (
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
      </div>
    </div>
  );
}
