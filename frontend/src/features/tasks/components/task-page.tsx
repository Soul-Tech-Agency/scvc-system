"use client";

import { Camera, MoreHorizontal } from "lucide-react";
import Link from "next/link";
import { Fragment, useEffect, useId, useRef, useState, type ReactNode } from "react";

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
import { formatCalendarDate, formatDateTimeText } from "@/lib/formatters";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { ACCEPT_PHOTOS } from "@/lib/media";
import { usePageError } from "@/lib/page-hold";

import { useTaskFiles } from "../api/files";
import { useMarkTaskSeen, useTask, type Task } from "../api/tasks";
import {
  MY_TASKS_PATH,
  NEW_OBSERVATION_PATH,
  NO_AREA_LABEL,
  TASKS_PATH,
  auditHref,
  editTaskHref,
  observationHref,
  personName,
} from "../lib/labels";
import { PriorityBadge, TaskSituationBadge, TaskStatusBadge } from "./task-badges";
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
import { TASK_FILES_LIMIT, TaskFiles } from "./task-files";
import { TaskSteps } from "./task-steps";
import { TIMELINE_TEXTS, TaskTimeline } from "./task-timeline";
import { FILES_TEXTS, type AddFiles } from "@/components/shared/record-files";
import { TextLink } from "@/components/shared/text-link";

export const TASK_PAGE_TEXTS = {
  details: "Detalhes",
  record: "Registrar observação",
  more: "Mais ações",
  noDeadline: "Sem prazo",
  origin: "Aberta por uma observação da vistoria",
  actionsGroup: "Ações da tarefa",
};

export type TaskPurchases = { nextStep: boolean };
export type RenderPurchases = (task: Task, onChange: (purchases: TaskPurchases) => void) => ReactNode;

const NO_PURCHASES: TaskPurchases = { nextStep: false };

function newObservationHref(id: string): string {
  return `${NEW_OBSERVATION_PATH}?tarefa=${id}`;
}

function primaryOf(actions: readonly StatusAction[], task: Task): StatusAction | null {
  if (task.status === "to_do" && actions.includes("start")) return "start";
  if (task.status === "in_progress" && actions.includes("conclude")) return "conclude";
  return null;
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

function TaskHeadline({ task }: { task: Task }) {
  return (
    <LabeledValueList>
      <LabeledValue label="Prazo" value={task.deadline ? formatCalendarDate(task.deadline) : TASK_PAGE_TEXTS.noDeadline} />
      {task.status === "done" ? <LabeledValue label="Concluída em" value={formatCalendarDate(task.concluded_on)} /> : null}
      {task.status === "canceled" ? (
        <LabeledValue label="Motivo do cancelamento" value={<span className="whitespace-pre-line wrap-anywhere">{task.cancel_reason}</span>} />
      ) : null}
      <LabeledValue label="Responsáveis" value={responsiblesText(task.responsibles)} />
      <LabeledValue label="Descrição" value={task.description ? <LinkedText text={task.description} /> : null} />
    </LabeledValueList>
  );
}

function TaskDetails({ task }: { task: Task }) {
  const headingId = useId();
  const canReadObservations = useCan("observation:read");
  const fromObservation = task.origin.kind === "observation" && task.origin.observation_id;
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold">
        {TASK_PAGE_TEXTS.details}
      </h2>
      <LabeledValueList>
        <LabeledValue label="Área" value={task.area?.name ?? NO_AREA_LABEL} />
        <LabeledValue label="Setor" value={task.sector?.name ?? null} />
        <LabeledValue label="Quem pediu" value={task.requester.name === null ? null : personName(task.requester)} />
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
        <LabeledValue label="Anotações" value={task.notes ? <LinkedText text={task.notes} /> : null} />
      </LabeledValueList>
    </section>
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
  const { mutate: markSeen } = useMarkTaskSeen();
  const marked = useRef<string | null>(null);
  useEffect(() => {
    if (!task.is_new) return;
    const markWhenVisible = () => {
      if (document.visibilityState !== "visible" || marked.current === task.id) return;
      marked.current = task.id;
      markSeen(task.id);
    };
    markWhenVisible();
    document.addEventListener("visibilitychange", markWhenVisible);
    return () => document.removeEventListener("visibilitychange", markWhenVisible);
  }, [markSeen, task.id, task.is_new]);
  const [dialog, setDialog] = useState<StatusAction | null>(null);
  const [changed, setChanged] = useState(false);
  const [status, setStatus] = useState("");
  const [purchases, setPurchases] = useState(NO_PURCHASES);
  const commentField = useRef<HTMLTextAreaElement>(null);
  const addFiles = useRef<AddFiles>(null);
  const camera = useRef<HTMLInputElement>(null);
  const filesFull = (useTaskFiles(task.id).data?.length ?? 0) >= TASK_FILES_LIMIT;

  const actions = statusActionsFor(task, { canUpdate });
  const primary = primaryOf(actions, task);
  const canWork = canUpdate || isResponsible(task);
  const canRecord = canCreateObservation || isResponsible(task);
  const open = (action: StatusAction) => {
    setChanged(false);
    setDialog(action);
  };

  const menu: MenuItem[] = [
    ...(actions.includes("conclude") && primary !== "conclude" ? [{ label: STATUS_ACTION_LABELS.conclude, onSelect: () => open("conclude") }] : []),
    ...(actions.includes("back_to_do") ? [{ label: STATUS_ACTION_LABELS.back_to_do, onSelect: () => open("back_to_do") }] : []),
    ...(canRecord ? [{ label: TASK_PAGE_TEXTS.record, href: newObservationHref(task.id) }] : []),
    ...(canUpdate ? [{ label: "Editar", href: editTaskHref(task.id) }] : []),
    ...(actions.includes("cancel") ? [{ label: STATUS_ACTION_LABELS.cancel, onSelect: () => open("cancel"), destructive: true }] : []),
    ...(actions.includes("reopen") ? [{ label: STATUS_ACTION_LABELS.reopen, onSelect: () => open("reopen") }] : []),
    ...(canSeeHistory ? [{ label: "Ver histórico", href: auditHref("task", task.id) }] : []),
  ];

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
  const hasBar = canWork || primary !== null;

  return (
    <div className={hasBar ? "mx-auto w-full max-w-5xl max-md:pb-24" : "mx-auto w-full max-w-5xl"}>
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
            {primaryButton("max-md:hidden")}
            <MoreActions items={menu} />
          </>
        }
      />
      <p role="status" aria-live="polite" className="sr-only">
        {status}
      </p>
      <div className="flex flex-col gap-8 scroll-mb-24">
        <TaskHeadline task={task} />
        {renderPurchases?.(task, setPurchases)}
        <div className="grid gap-8 xl:grid-cols-[minmax(0,1fr)_24rem] xl:grid-rows-[auto_auto_1fr]">
          <div className="min-w-0 empty:hidden xl:col-start-2">
            <TaskSteps
              taskId={task.id}
              canWork={canWork}
              canManage={canUpdate || me.data?.id === task.requester.user_id}
            />
          </div>
          <div className="min-w-0 empty:hidden xl:col-start-2">
            <TaskFiles taskId={task.id} canWork={canWork} addRef={addFiles} />
          </div>
          <div className="min-w-0 xl:col-start-1 xl:row-span-3 xl:row-start-1">
            <TaskTimeline taskId={task.id} canWork={canWork} fieldRef={commentField} />
          </div>
          <div className="min-w-0 xl:col-start-2">
            <TaskDetails task={task} />
          </div>
        </div>
      </div>
      {hasBar ? (
        <div
          role="group"
          aria-label={TASK_PAGE_TEXTS.actionsGroup}
          data-bottom-actions
          className="fixed inset-x-0 bottom-0 z-10 flex gap-2 border-t bg-background p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] md:hidden"
        >
          {canWork ? (
            <>
              <input
                ref={camera}
                type="file"
                accept={ACCEPT_PHOTOS}
                capture="environment"
                tabIndex={-1}
                aria-hidden="true"
                className="hidden"
                onChange={(event) => {
                  const chosen = Array.from(event.target.files ?? []);
                  event.target.value = "";
                  if (chosen.length > 0) addFiles.current?.(chosen);
                }}
              />
              <Button
                type="button"
                variant="outline"
                size="icon"
                aria-label={FILES_TEXTS.takePhoto}
                disabled={filesFull}
                className="size-12 shrink-0"
                onClick={() => camera.current?.click()}
              >
                <Camera aria-hidden="true" />
              </Button>
              <Button type="button" variant="outline" className="flex-1" onClick={() => commentField.current?.focus()}>
                {TIMELINE_TEXTS.comment}
              </Button>
            </>
          ) : null}
          {primaryButton("flex-1")}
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
    <div role="status" aria-busy="true" className="mx-auto flex w-full max-w-5xl flex-col gap-4">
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
  const taskError = usePageError(task);
  if (task.isPending) return <TaskSkeleton />;
  if (isApiError(taskError) && (taskError.status === 403 || taskError.status === 404)) return <ForbiddenState />;
  if (!task.data) {
    return (
      <div className="mx-auto w-full max-w-5xl">
        <ErrorAlert message={errorMessage(task.error)} onRetry={() => void task.refetch()} />
      </div>
    );
  }
  return <TaskView task={task.data} onRefresh={() => void task.refetch()} renderPurchases={renderPurchases} renderPurchaseNotice={renderPurchaseNotice} />;
}
