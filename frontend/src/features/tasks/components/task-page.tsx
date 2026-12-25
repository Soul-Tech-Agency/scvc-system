"use client";

import { MoreHorizontal, Plus } from "lucide-react";
import Link from "next/link";
import { Fragment, useId, useState, type ReactNode } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { LinkedText } from "@/components/shared/external-link";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatDateTimeText, toCalendarDate } from "@/lib/formatters";
import { focusPageHeading } from "@/lib/focus-page-heading";

import { useObservations, type Observation } from "../api/observations";
import { useTask, type Task } from "../api/tasks";
import {
  MY_TASKS_PATH,
  NEW_OBSERVATION_PATH,
  OBSERVATIONS_PATH,
  OBSERVATION_SITUATION_LABELS,
  TASKS_PATH,
  TASK_STATUS_LABELS,
  auditHref,
  editTaskHref,
  observationHref,
  personName,
  taskHref,
} from "../lib/labels";
import { ObservationSituationBadge, PriorityBadge, TaskSituationBadge, TaskStatusBadge } from "./task-badges";
import { responsiblesText } from "../lib/person-label";
import {
  STATUS_ACTION_LABELS,
  TaskStatusDialogs,
  isResponsible,
  statusActionsFor,
  statusAnnouncement,
  type RenderPurchaseNotice,
  type StatusAction,
} from "./task-status-dialogs";
import { TaskSteps } from "./task-steps";
import { TextLink } from "@/components/shared/text-link";

export const TASK_PAGE_TEXTS = {
  observations: "Observações da tarefa",
  record: "Registrar observação",
  more: "Mais ações",
  noDeadline: "Sem prazo",
  origin: "Aberta por uma observação da vistoria",
  empty: "Nenhuma observação ainda. Registre o que foi visto ou feito, com fotos e vídeos.",
  seeAll: "Ver todas",
  see: "Ver",
  actionsGroup: "Ações da tarefa",
};

export type TaskPurchases = { nextStep: boolean };
export type RenderPurchases = (task: Task, onChange: (purchases: TaskPurchases) => void) => ReactNode;

const NO_PURCHASES: TaskPurchases = { nextStep: false };

const OBSERVATIONS_PAGE = 20;

function newObservationHref(id: string): string {
  return `${NEW_OBSERVATION_PATH}?tarefa=${id}`;
}

function when(observation: Observation): string {
  const created = toCalendarDate(new Date(observation.created_at));
  return created === observation.date
    ? formatDateTimeText(observation.created_at)
    : formatCalendarDate(observation.date);
}

function authorName(observation: Observation): string {
  return observation.author.name ?? personName(observation.author);
}

function primaryOf(actions: readonly StatusAction[], task: Task): StatusAction | null {
  if (task.status === "to_do" && actions.includes("start")) return "start";
  if (task.status === "in_progress" && actions.includes("conclude")) return "conclude";
  return null;
}

function ObservationRow({ observation }: { observation: Observation }) {
  const author = authorName(observation);
  const opened = observation.opened_task;
  return (
    <li
      aria-label={`Observação de ${author} em ${formatCalendarDate(observation.date)}, situação ${OBSERVATION_SITUATION_LABELS[observation.situation]}`}
      className="flex flex-col gap-2 py-4"
    >
      <div className="flex flex-wrap items-center gap-2">
        <ObservationSituationBadge situation={observation.situation} />
        <span className="text-sm text-muted-foreground tabular-nums">{`${when(observation)} · ${author}`}</span>
      </div>
      <p className="line-clamp-3">
        <LinkedText text={observation.text} />
      </p>
      {opened ? (
        <TextLink href={taskHref(opened.id)} className="self-start text-sm">
          {`Abriu a tarefa nº ${opened.number} · ${TASK_STATUS_LABELS[opened.status]}`}
        </TextLink>
      ) : null}
      <TextLink href={observationHref(observation.id)} className="self-start text-sm">
        {TASK_PAGE_TEXTS.see}
      </TextLink>
    </li>
  );
}

function TaskObservations({ task, canRecord }: { task: Task; canRecord: boolean }) {
  const headingId = useId();
  const canReadAll = useCan("observation:read");
  const observations = useObservations({ task_id: task.id, per_page: OBSERVATIONS_PAGE });
  const rows = observations.data?.data ?? [];
  const total = observations.data?.meta.total;
  const record = canRecord ? (
    <Button asChild variant="outline" className="max-md:hidden">
      <Link href={newObservationHref(task.id)}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {TASK_PAGE_TEXTS.record}
      </Link>
    </Button>
  ) : null;

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id={headingId} className="text-lg font-semibold">
          {total === undefined ? TASK_PAGE_TEXTS.observations : `${TASK_PAGE_TEXTS.observations} (${total})`}
        </h2>
        {record}
      </div>
      {observations.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-3">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-20" />
          <Skeleton className="h-20" />
        </div>
      ) : observations.isError ? (
        <ErrorAlert message={errorMessage(observations.error)} onRetry={() => void observations.refetch()} />
      ) : rows.length === 0 ? (
        <p className="text-muted-foreground">{TASK_PAGE_TEXTS.empty}</p>
      ) : (
        <>
          <ul className="flex flex-col divide-y">
            {rows.map((observation) => (
              <ObservationRow key={observation.id} observation={observation} />
            ))}
          </ul>
          {canReadAll && (total ?? 0) > OBSERVATIONS_PAGE ? (
            <Button asChild variant="link" className="self-start px-0">
              <Link href={`${OBSERVATIONS_PATH}?tarefa=${task.id}`}>{TASK_PAGE_TEXTS.seeAll}</Link>
            </Button>
          ) : null}
        </>
      )}
    </section>
  );
}

type MenuItem = { label: string; href?: string; onSelect?: () => void; destructive?: boolean };

function MoreActions({ items }: { items: readonly MenuItem[] }) {
  if (items.length === 0) return null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button type="button" variant="ghost" size="icon" aria-label={TASK_PAGE_TEXTS.more} className="max-md:size-11">
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto min-w-52">
        {items.map((item, index) => (
          <Fragment key={item.label}>
            {item.destructive && index > 0 ? <DropdownMenuSeparator /> : null}
            {item.href ? (
              <DropdownMenuItem asChild className="max-md:min-h-11">
                <Link href={item.href}>{item.label}</Link>
              </DropdownMenuItem>
            ) : (
              <DropdownMenuItem
                variant={item.destructive ? "destructive" : "default"}
                className="max-md:min-h-11"
                onSelect={item.onSelect}
              >
                {item.label}
              </DropdownMenuItem>
            )}
          </Fragment>
        ))}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function TaskDetails({ task }: { task: Task }) {
  const canReadObservations = useCan("observation:read");
  const fromObservation = task.origin.kind === "observation" && task.origin.observation_id;
  return (
    <LabeledValueList className="md:grid md:grid-cols-2 md:gap-x-8">
      <LabeledValue label="Prazo" value={task.deadline ? formatCalendarDate(task.deadline) : TASK_PAGE_TEXTS.noDeadline} />
      {task.status === "done" ? <LabeledValue label="Concluída em" value={formatCalendarDate(task.concluded_on)} /> : null}
      {task.status === "canceled" ? (
        <LabeledValue label="Motivo do cancelamento" value={<span className="whitespace-pre-line">{task.cancel_reason}</span>} />
      ) : null}
      <LabeledValue label="Área" value={task.area.name} />
      <LabeledValue label="Setor" value={task.sector?.name ?? null} />
      <LabeledValue label="Quem pediu" value={task.requester.name === null ? null : personName(task.requester)} />
      <LabeledValue label="Responsáveis" value={responsiblesText(task.responsibles)} />
      <LabeledValue label="Criada em" value={formatDateTimeText(task.created_at)} />
      {fromObservation ? (
        <LabeledValue
          label="Origem"
          value={
            canReadObservations ? (
              <TextLink href={observationHref(fromObservation)}>{TASK_PAGE_TEXTS.origin}</TextLink>
            ) : (
              TASK_PAGE_TEXTS.origin
            )
          }
        />
      ) : null}
      <LabeledValue
        label="Descrição"
        className="md:col-span-2"
        value={task.description ? <LinkedText text={task.description} /> : null}
      />
      <LabeledValue
        label="Anotações"
        className="md:col-span-2"
        value={task.notes ? <LinkedText text={task.notes} /> : null}
      />
    </LabeledValueList>
  );
}

function TaskView({
  task,
  onRefresh,
  renderPurchases,
  renderPurchaseNotice,
}: {
  task: Task;
  onRefresh: () => void;
  renderPurchases?: RenderPurchases;
  renderPurchaseNotice?: RenderPurchaseNotice;
}) {
  const canRead = useCan("task:read");
  const canUpdate = useCan("task:update");
  const canCreateObservation = useCan("observation:create");
  const canSeeHistory = useCan("change_record:read");
  const me = useMe();
  const [dialog, setDialog] = useState<StatusAction | null>(null);
  const [changed, setChanged] = useState(false);
  const [status, setStatus] = useState("");
  const [purchases, setPurchases] = useState(NO_PURCHASES);

  const actions = statusActionsFor(task, { canUpdate });
  const primary = primaryOf(actions, task);
  const canRecord = canCreateObservation || isResponsible(task);
  const open = (action: StatusAction) => {
    setChanged(false);
    setDialog(action);
  };

  const menu: MenuItem[] = [
    ...(actions.includes("conclude") && primary !== "conclude" ? [{ label: STATUS_ACTION_LABELS.conclude, onSelect: () => open("conclude") }] : []),
    ...(actions.includes("back_to_do") ? [{ label: STATUS_ACTION_LABELS.back_to_do, onSelect: () => open("back_to_do") }] : []),
    ...(canUpdate ? [{ label: "Editar", href: editTaskHref(task.id) }] : []),
    ...(actions.includes("cancel") ? [{ label: STATUS_ACTION_LABELS.cancel, onSelect: () => open("cancel"), destructive: true }] : []),
    ...(actions.includes("reopen") ? [{ label: STATUS_ACTION_LABELS.reopen, onSelect: () => open("reopen") }] : []),
    ...(canSeeHistory ? [{ label: "Ver histórico", href: auditHref("task", task.id) }] : []),
  ];

  const recordButton = (className: string) =>
    canRecord ? (
      <Button asChild variant="outline" className={className}>
        <Link href={newObservationHref(task.id)}>{TASK_PAGE_TEXTS.record}</Link>
      </Button>
    ) : null;
  const primaryButton = (className: string) =>
    primary ? (
      <Button
        type="button"
        variant={purchases.nextStep ? "outline" : "default"}
        className={className}
        onClick={() => open(primary)}
      >
        {STATUS_ACTION_LABELS[primary]}
      </Button>
    ) : null;
  const trail = canRead
    ? ([{ label: "Tarefas", href: TASKS_PATH }] as const)
    : ([{ label: "Minhas tarefas", href: MY_TASKS_PATH }] as const);
  const hasBar = canRecord || primary !== null;

  return (
    <div className={hasBar ? "mx-auto w-full max-w-3xl max-md:pb-24" : "mx-auto w-full max-w-3xl"}>
      <DocumentTitle title={task.title} />
      <PageHeader
        title={task.title}
        breadcrumb={
          <>
            <PageBreadcrumb trail={trail} current={`Tarefa nº ${task.number}`} />
            <p className="text-sm text-muted-foreground">{`Tarefa nº ${task.number}`}</p>
          </>
        }
        badges={
          <>
            <TaskStatusBadge status={task.status} />
            <TaskSituationBadge situation={task.situation} daysLate={task.days_late} />
            <PriorityBadge priority={task.priority} />
          </>
        }
        actions={
          <>
            <div className="flex gap-2 max-md:hidden">
              {recordButton("")}
              {primaryButton("")}
            </div>
            <MoreActions items={menu} />
          </>
        }
      />
      <p role="status" aria-live="polite" className="sr-only">
        {status}
      </p>
      <div className="flex flex-col gap-8 scroll-mb-24">
        <TaskDetails task={task} />
        {renderPurchases?.(task, setPurchases)}
        <TaskSteps
          taskId={task.id}
          canWork={canUpdate || isResponsible(task)}
          canManage={canUpdate || me.data?.id === task.requester.user_id}
        />
        <TaskObservations task={task} canRecord={canRecord} />
      </div>
      {hasBar ? (
        <div
          role="group"
          aria-label={TASK_PAGE_TEXTS.actionsGroup}
          className="fixed inset-x-0 bottom-0 z-10 flex gap-2 border-t bg-background p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] md:hidden"
        >
          {recordButton("h-11 flex-1")}
          {primaryButton("h-11 flex-1")}
        </div>
      ) : null}
      <TaskStatusDialogs
        task={task}
        purchaseNotice={renderPurchaseNotice?.(task)}
        dialog={dialog}
        onClose={() => setDialog(null)}
        onChanged={(next, action) => {
          setChanged(true);
          setStatus(statusAnnouncement(next, action));
        }}
        onGone={onRefresh}
        onRefresh={onRefresh}
        onCloseAutoFocus={(event) => {
          if (!changed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

function TaskSkeleton() {
  return (
    <div role="status" aria-busy="true" className="mx-auto flex w-full max-w-3xl flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <PageBreadcrumb trail={[{ label: "Tarefas", href: TASKS_PATH }]} current="Tarefa" />
      <Skeleton className="h-8 w-2/3" />
      {Array.from({ length: 6 }, (_, index) => (
        <Skeleton key={index} className="h-6" />
      ))}
      <Skeleton className="h-20" />
      <Skeleton className="h-20" />
    </div>
  );
}

export function TaskPage({
  id,
  renderPurchases,
  renderPurchaseNotice,
}: {
  id: string;
  renderPurchases?: RenderPurchases;
  renderPurchaseNotice?: RenderPurchaseNotice;
}) {
  const task = useTask(id);
  if (task.isPending) return <TaskSkeleton />;
  if (isApiError(task.error) && (task.error.status === 403 || task.error.status === 404)) return <ForbiddenState />;
  if (!task.data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <ErrorAlert message={errorMessage(task.error)} onRetry={() => void task.refetch()} />
      </div>
    );
  }
  return <TaskView task={task.data} onRefresh={() => void task.refetch()} renderPurchases={renderPurchases} renderPurchaseNotice={renderPurchaseNotice} />;
}
