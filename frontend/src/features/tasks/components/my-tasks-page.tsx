"use client";

import { ListChecks } from "lucide-react";
import Link from "next/link";
import { useId, useRef, useState } from "react";

import { AttentionStrip } from "@/components/shared/attention-strip";
import { DataTablePagination } from "@/components/shared/data-table-pagination";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount } from "@/lib/formatters";
import { usePaginationParams } from "@/lib/list-params";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { taskNoticeLines, useTaskNoticeQuery } from "@/lib/records/task-notice";
import { cn } from "@/lib/utils";

import { MY_TASKS_PAGE_SIZE, useMyTasks, type Task } from "../api/tasks";
import { NEW_TASK_PATH, NO_AREA_LABEL, taskHref } from "../lib/labels";
import { NewTaskBadge, PriorityBadge, TaskSituationBadge, TaskStatusBadge } from "./task-badges";
import { TaskStatusDialogs, type RenderPurchaseNotice, type StatusAction } from "./task-status-dialogs";
import { WorkItemCard } from "./work-item-card";

export const MY_TASKS_TEXTS = {
  title: "Minhas tarefas",
  register: "Registrar tarefa",
  emptyTitle: "Você não tem tarefas abertas",
  emptyText: "Quando alguém der uma tarefa para você, ela aparece aqui.",
  noDeadline: "Sem prazo",
  notice: "Tarefas que precisam de você",
};

type GroupId = "overdue" | "due_today" | "on_schedule" | "no_deadline";

const GROUP_TITLES: Record<GroupId, string> = {
  overdue: "Atrasadas",
  due_today: "Vencem hoje",
  on_schedule: "Em dia",
  no_deadline: "Sem prazo",
};

const GROUP_ORDER: readonly GroupId[] = ["overdue", "due_today", "on_schedule", "no_deadline"];

export function openTasksText(count: number): string {
  return count === 1 ? "1 tarefa aberta" : `${formatCount(count)} tarefas abertas`;
}

function groupOf(task: Task): GroupId {
  if (task.deadline === null) return "no_deadline";
  if (task.situation === "overdue" || task.situation === "due_today") return task.situation;
  return "on_schedule";
}

export function groupTasks(tasks: readonly Task[]): { id: GroupId; title: string; tasks: Task[] }[] {
  return GROUP_ORDER.map((id) => ({ id, title: GROUP_TITLES[id], tasks: tasks.filter((task) => groupOf(task) === id) })).filter(
    (group) => group.tasks.length > 0,
  );
}

function contextLine(task: Task): string {
  return [`nº ${task.number}`, task.area?.name ?? NO_AREA_LABEL, task.sector?.name].filter(Boolean).join(" · ");
}

function nextStep(task: Task): "start" | "conclude" | null {
  if (task.status === "to_do") return "start";
  if (task.status === "in_progress") return "conclude";
  return null;
}

function CardsSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-3">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: 3 }, (_, index) => (
        <Skeleton key={index} className="h-36 rounded-lg" />
      ))}
    </div>
  );
}

export function MyTasksPage({ renderPurchaseNotice }: { renderPurchaseNotice?: RenderPurchaseNotice } = {}) {
  const canCreate = useCan("task:create");
  const pagination = usePaginationParams();
  const tasks = useMyTasks(pagination.page);
  const notice = useTaskNoticeQuery();
  const headingId = useId();
  const [target, setTarget] = useState<Task | null>(null);
  const [dialog, setDialog] = useState<StatusAction | null>(null);
  const [status, setStatus] = useState("");
  const focusAfter = useRef<string | null | undefined>(undefined);

  const rows = tasks.data?.data ?? [];
  const total = tasks.data?.meta.total ?? rows.length;
  const groups = groupTasks(rows);

  const open = (task: Task, action: StatusAction) => {
    focusAfter.current = undefined;
    setTarget(task);
    setDialog(action);
  };

  const changed = (task: Task, action: StatusAction) => {
    if (action === "conclude") {
      const left = Math.max(total - 1, 0);
      setStatus(`Tarefa ${task.number} concluída. ${left === 1 ? "Resta 1 tarefa aberta." : `Restam ${formatCount(left)} tarefas abertas.`}`);
      const ordered = groups.flatMap((group) => group.tasks);
      const index = ordered.findIndex((item) => item.id === task.id);
      focusAfter.current = (ordered[index + 1] ?? ordered[index - 1])?.id ?? null;
    } else {
      setStatus(`Tarefa ${task.number} iniciada.`);
      focusAfter.current = task.id;
    }
  };

  const register = canCreate ? (
    <Button asChild variant="outline">
      <Link href={NEW_TASK_PATH}>{MY_TASKS_TEXTS.register}</Link>
    </Button>
  ) : null;

  return (
    <div className="mx-auto flex w-full max-w-2xl flex-col">
      <PageHeader
        title={MY_TASKS_TEXTS.title}
        count={tasks.data ? openTasksText(total) : undefined}
        actions={register}
      />
      <p role="status" aria-live="polite" className="sr-only">
        {status}
      </p>
      <AttentionStrip
        title={MY_TASKS_TEXTS.notice}
        lines={taskNoticeLines(notice.data).map((line) => ({ ...line, actions: null }))}
        className="mb-4"
      />
      {tasks.isPending ? (
        <CardsSkeleton />
      ) : tasks.isError && !tasks.data ? (
        <ErrorAlert message={errorMessage(tasks.error)} onRetry={() => void tasks.refetch()} />
      ) : groups.length === 0 ? (
        <EmptyState
          icon={ListChecks}
          title={MY_TASKS_TEXTS.emptyTitle}
          description={MY_TASKS_TEXTS.emptyText}
          action={register}
        />
      ) : (
        <div
          aria-busy={tasks.isFetching || undefined}
          className={cn("flex flex-col gap-6", tasks.isFetching && "opacity-60")}
        >
          {groups.map((group) => (
            <section key={group.id} aria-labelledby={`${headingId}-${group.id}`} className="flex flex-col gap-3">
              <h2 id={`${headingId}-${group.id}`} tabIndex={-1} className="text-lg font-semibold">
                {`${group.title} (${formatCount(group.tasks.length)})`}
              </h2>
              <ul aria-labelledby={`${headingId}-${group.id}`} className="flex flex-col gap-3">
                {group.tasks.map((task) => {
                  const step = nextStep(task);
                  const verb = step === "start" ? "Iniciar" : "Concluir";
                  return (
                    <WorkItemCard
                      key={task.id}
                      id={task.id}
                      title={task.title}
                      href={taskHref(task.id)}
                      context={contextLine(task)}
                      badges={
                        <>
                          {task.is_new ? <NewTaskBadge /> : null}
                          <TaskSituationBadge situation={task.situation} daysLate={task.days_late} />
                          {task.priority === "high" ? <PriorityBadge priority="high" /> : null}
                          {task.status === "in_progress" ? <TaskStatusBadge status="in_progress" /> : null}
                        </>
                      }
                      dateLine={task.deadline ? `Prazo ${formatCalendarDate(task.deadline)}` : MY_TASKS_TEXTS.noDeadline}
                      action={
                        step
                          ? { label: verb, name: `${verb} a tarefa nº ${task.number}: ${task.title}`, onClick: () => open(task, step) }
                          : undefined
                      }
                    />
                  );
                })}
              </ul>
            </section>
          ))}
        </div>
      )}
      {total > MY_TASKS_PAGE_SIZE ? (
        <div className="mt-6">
          <DataTablePagination
            page={pagination.page}
            perPage={MY_TASKS_PAGE_SIZE}
            total={total}
            pageSizes={[MY_TASKS_PAGE_SIZE]}
            onPageChange={pagination.setPage}
            onPerPageChange={() => undefined}
          />
        </div>
      ) : null}
      <TaskStatusDialogs
        task={target}
        purchaseNotice={target ? renderPurchaseNotice?.(target) : null}
        dialog={dialog}
        onClose={() => setDialog(null)}
        onChanged={changed}
        onGone={() => void tasks.refetch()}
        onRefresh={() => void tasks.refetch()}
        onCloseAutoFocus={(event) => {
          const next = focusAfter.current;
          if (next === undefined) return;
          event.preventDefault();
          focusAfter.current = undefined;
          const link = next ? document.querySelector<HTMLElement>(`[data-work-item="${next}"]`) : null;
          if (link) link.focus();
          else focusPageHeading();
        }}
      />
    </div>
  );
}
