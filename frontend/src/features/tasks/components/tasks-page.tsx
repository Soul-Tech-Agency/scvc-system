"use client";

import { useQuery } from "@tanstack/react-query";
import { CircleCheck, ListTodo } from "lucide-react";
import { parseAsString, useQueryStates } from "nuqs";
import { useState } from "react";

import { AttentionButton, AttentionStrip, type AttentionLine } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { SectionNav } from "@/components/shared/section-nav";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCount } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { periodDateParams, todayInBrasilia, usePeriodParams } from "@/lib/period";

import {
  taskListQueryOptions,
  useTaskSummary,
  useTasks,
  type Task,
} from "../api/tasks";
import {
  NEW_TASK_PATH,
  NO_AREA_LABEL,
  SUMMARY_PATH,
  TASKS_PATH,
  auditHref,
  editTaskHref,
  taskCountText,
  taskHref,
} from "../lib/labels";
import type { Responsible } from "../api/people";
import { personLabel } from "../lib/person-label";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { CreateLink, FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";
import { PriorityBadge, TaskSituationBadge, TaskStatusBadge } from "./task-badges";
import {
  STATUS_ACTION_LABELS,
  TaskStatusDialogs,
  statusAnnouncement,
  useStatusActions,
  type RenderPurchaseNotice,
  type StatusAction,
} from "./task-status-dialogs";
import { TasksFilters, statusParams, taskFilters, taskListParams, type TaskFilterValues } from "./tasks-filters";
import { TextLink } from "@/components/shared/text-link";

export const TASK_PAGES = [
  { href: TASKS_PATH, label: "Lista" },
  { href: SUMMARY_PATH, label: "Resumo do mês" },
] as const;
export const TASK_PAGES_LABEL = "Páginas de tarefas";
export const TASK_GONE = "Essa tarefa não existe mais.";
export const FILTERED_EMPTY_TEXT =
  "Nenhuma tarefa corresponde à busca ou aos filtros. Confira o que você escolheu ou limpe os filtros.";

const ROW_ACTIONS: readonly StatusAction[] = ["start", "conclude"];
const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

export function overdueLine(count: number): string {
  return count === 1 ? "1 tarefa atrasada" : `${formatCount(count)} tarefas atrasadas`;
}

export function dueTodayLine(count: number): string {
  return count === 1 ? "1 tarefa vence hoje" : `${formatCount(count)} tarefas vencem hoje`;
}

function Responsibles({ people }: { people: readonly Responsible[] }) {
  const names = people.map(personLabel);
  const extra = names.length - 2;
  return (
    <span title={names.join(", ")}>
      {names.slice(0, 2).join(", ")}
      {extra > 0 ? ` +${extra}` : null}
    </span>
  );
}

function Deadline({ value }: { value: string | null }) {
  if (value === null) {
    return (
      <span>
        <span aria-hidden="true">—</span>
        <span className="sr-only">sem prazo</span>
      </span>
    );
  }
  return <DateTime value={value} format="date" />;
}

function useTaskEntries() {
  const canUpdate = useCan("task:update");
  const canSeeHistory = useCan("change_record:read");
  const actionsOf = useStatusActions();
  return (task: Task, open: (action: StatusAction) => void): MenuEntry[] => {
    const actions = actionsOf(task);
    const action = (name: StatusAction): MenuEntry[] =>
      actions.includes(name)
        ? [{ kind: name === "cancel" ? "destructive" : "action", label: STATUS_ACTION_LABELS[name], onSelect: () => open(name) }]
        : [];
    return [
      { kind: "link", label: "Ver", href: taskHref(task.id) },
      ...(canUpdate ? [{ kind: "link" as const, label: "Editar", href: editTaskHref(task.id) }] : []),
      ...ROW_ACTIONS.flatMap(action),
      { kind: "link", label: "Registrar observação", href: `/tarefas/observacoes/nova?tarefa=${task.id}` },
      ...action("reopen"),
      ...action("cancel"),
      ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("task", task.id) }] : []),
    ];
  };
}

function TasksList({ renderPurchaseNotice }: { renderPurchaseNotice?: RenderPurchaseNotice }) {
  const canCreate = useCan("task:create");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(taskFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: "todos", allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const summary = useTaskSummary();
  const entriesFor = useTaskEntries();
  const [target, setTarget] = useState<{ task: Task; dialog: StatusAction | null } | null>(null);
  const [left, setLeft] = useState(false);
  const [announcement, setAnnouncement] = useState("");

  const params = { ...pagination.apiParams, ...taskListParams(filters, periodDateParams(period.value, today)) };
  const tasks = useTasks(params);
  const tasksError = usePageError(tasks);
  const isFiltered = activeKeys.length > 0 || period.value.preset !== "todos";
  const onlyStatus = activeKeys.every((key) => key === "status") && period.value.preset === "todos";
  const total = tasks.data?.meta.total;
  const askAny = filters.status === "open" && !isFiltered && total === 0;
  const anyTask = useQuery({ ...taskListQueryOptions({ per_page: 1 }), enabled: askAny });

  if (isForbidden(tasksError)) return <ForbiddenState />;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const showSituation = (situacao: "overdue" | "due_today") => {
    clearAll();
    setFilters({ situacao });
  };

  const figures = summary.data?.total;
  const lines: AttentionLine[] = [];
  if (figures && figures.overdue > 0 && filters.situacao !== "overdue") {
    lines.push({
      id: "overdue",
      text: overdueLine(figures.overdue),
      actions: <AttentionButton onClick={() => showSituation("overdue")}>Ver atrasadas</AttentionButton>,
    });
  }
  if (figures && figures.due_today > 0 && filters.situacao !== "due_today") {
    lines.push({
      id: "due_today",
      text: dueTodayLine(figures.due_today),
      actions: <AttentionButton onClick={() => showSituation("due_today")}>Ver as de hoje</AttentionButton>,
    });
  }

  const open = (task: Task) => (dialog: StatusAction) => {
    setLeft(false);
    setTarget({ task, dialog });
  };
  const actions = (task: Task) => (
    <ActionsMenu label={`Ações da tarefa nº ${task.number}`} entries={entriesFor(task, open(task))} />
  );

  const helper = createDataTableColumnHelper<Task>();
  const columns = helper.columns([
    helper.display({
      id: "number",
      header: "Nº",
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => <TextLink href={taskHref(info.row.original.id)}>{info.row.original.number}</TextLink>,
    }),
    helper.display({
      id: "title",
      header: "Tarefa",
      meta: { className: "whitespace-normal" },
      cell: (info) => {
        const task = info.row.original;
        return (
          <span className="flex flex-col items-start gap-1">
            <TextLink href={taskHref(task.id)}>{task.title}</TextLink>
            {task.sector ? <span className="text-sm text-muted-foreground">{task.sector.name}</span> : null}
            <span className="flex flex-wrap items-center gap-2 text-sm lg:hidden">
              {task.area?.name ?? NO_AREA_LABEL}
              <TaskStatusBadge status={task.status} />
            </span>
          </span>
        );
      },
    }),
    helper.display({
      id: "area",
      header: "Área",
      meta: { className: "whitespace-normal max-lg:hidden" },
      cell: (info) => info.row.original.area?.name ?? NO_AREA_LABEL,
    }),
    helper.display({
      id: "responsibles",
      header: "Responsáveis",
      meta: { className: "whitespace-normal" },
      cell: (info) => <Responsibles people={info.row.original.responsibles} />,
    }),
    helper.display({
      id: "priority",
      header: "Prioridade",
      cell: (info) => <PriorityBadge priority={info.row.original.priority} />,
    }),
    helper.display({
      id: "deadline",
      header: "Prazo",
      meta: { align: "right", className: "tabular-nums" },
      cell: (info) => <Deadline value={info.row.original.deadline} />,
    }),
    helper.display({
      id: "situation",
      header: "Situação",
      cell: (info) => (
        <TaskSituationBadge situation={info.row.original.situation} daysLate={info.row.original.days_late} />
      ),
    }),
    helper.display({
      id: "status",
      header: "Status",
      meta: { className: "max-lg:hidden" },
      cell: (info) => <TaskStatusBadge status={info.row.original.status} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => actions(info.row.original),
    }),
  ]);

  const noTaskAtAll = (filters.status === "all" && onlyStatus) || (askAny && anyTask.data?.meta.total === 0);
  const empty = noTaskAtAll ? (
    <EmptyState
      icon={ListTodo}
      title="Nenhuma tarefa cadastrada"
      description="Registre o que precisa ser feito, quem faz e até quando. Cada pessoa vê as suas tarefas no celular."
      action={canCreate ? <CreateLink href={NEW_TASK_PATH}>Registrar tarefa</CreateLink> : null}
    />
  ) : !isFiltered ? (
    <EmptyState
      icon={CircleCheck}
      title="Nenhuma tarefa aberta"
      description="Tudo o que foi pedido está concluído ou cancelado."
      action={
        <Button type="button" variant="outline" onClick={() => setFilters({ status: "all" })}>
          Ver todas
        </Button>
      }
    />
  ) : (
    <FilteredEmpty description={FILTERED_EMPTY_TEXT} onClear={clearAll} />
  );

  const values: TaskFilterValues = {
    status: filters.status,
    situacao: filters.situacao,
    area: filters.area,
    setor: filters.setor,
    responsavel: filters.responsavel,
    pediu: filters.pediu,
    prioridade: filters.prioridade,
  };
  const sheetActive = activeKeys.filter((key) => key !== "busca").length + (period.value.preset !== "todos" ? 1 : 0);

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Tarefas"
        count={total === undefined ? undefined : taskCountText(total)}
        primaryAction={canCreate ? <CreateLink href={NEW_TASK_PATH}>Nova tarefa</CreateLink> : null}
      />
      <SectionNav label={TASK_PAGES_LABEL} links={TASK_PAGES} />
      <FoundAnnouncement text={isFiltered && total !== undefined && !tasks.isFetching ? taskCountText(total) : ""} />
      <AttentionStrip title="Tarefas que precisam de você" lines={lines} className="mb-4" />
      <div className="mb-4">
        <TasksFilters
          busca={filters.busca}
          values={values}
          onSearch={(busca) => setFilters({ busca: busca || null })}
          onChange={(next) => setFilters(next)}
          period={period}
          isFiltered={isFiltered}
          activeCount={sheetActive}
          onClear={clearAll}
        />
      </div>
      <DataTable<Task>
        caption="Lista de tarefas"
        columns={columns}
        data={tasks.data?.data}
        total={total}
        getRowId={(task) => task.id}
        isPending={tasks.isPending}
        isFetching={tasks.isFetching}
        error={tasks.error}
        onRetry={() => void tasks.refetch()}
        empty={askAny && anyTask.isPending ? null : empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(task) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <span className="flex min-w-0 flex-col gap-1">
                <TextLink href={taskHref(task.id)} className="inline-flex min-h-11 items-center">
                  {task.title}
                </TextLink>
                <span className="text-sm text-muted-foreground">{`nº ${task.number} · ${task.area?.name ?? NO_AREA_LABEL}`}</span>
              </span>
              {actions(task)}
            </div>
            <span className="text-sm">
              <Responsibles people={task.responsibles} />
            </span>
            <span className="flex flex-wrap items-center gap-2">
              <TaskSituationBadge situation={task.situation} daysLate={task.days_late} />
              {task.priority === "high" ? <PriorityBadge priority="high" /> : null}
              <TaskStatusBadge status={task.status} />
            </span>
            <span className="text-sm text-muted-foreground">
              Prazo: <Deadline value={task.deadline} />
            </span>
          </div>
        )}
      />
      <FoundAnnouncement text={announcement} />
      <TaskStatusDialogs
        task={target?.task ?? null}
        purchaseNotice={target ? renderPurchaseNotice?.(target.task) : null}
        dialog={target?.dialog ?? null}
        onClose={() => setTarget((current) => (current ? { ...current, dialog: null } : null))}
        onChanged={(task, action) => {
          setAnnouncement(statusAnnouncement(task, action));
          const shown = statusParams(filters.status);
          setLeft(shown.length > 0 && !shown.includes(task.status));
        }}
        onRefresh={() => void tasks.refetch()}
        onGone={() => {
          notify.error(TASK_GONE);
          void tasks.refetch();
        }}
        onCloseAutoFocus={(event) => {
          if (!left) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function TasksPage({ renderPurchaseNotice }: { renderPurchaseNotice?: RenderPurchaseNotice } = {}) {
  const canRead = useCan("task:read");
  return canRead ? <TasksList renderPurchaseNotice={renderPurchaseNotice} /> : <ForbiddenState />;
}
