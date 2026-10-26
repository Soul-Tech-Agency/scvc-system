"use client";

import { useQuery } from "@tanstack/react-query";
import { Pencil, TriangleAlert } from "lucide-react";
import Link from "next/link";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";

import { useObservation, type Observation } from "../api/observations";
import { taskQueryOptions } from "../api/tasks";
import {
  MY_TASKS_PATH,
  OBSERVATIONS_PATH,
  auditHref,
  editObservationHref,
  personName,
  taskHref,
} from "../lib/labels";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { ObservationSituationBadge, TaskSituationBadge, TaskStatusBadge } from "./task-badges";
import { TextLink } from "@/components/shared/text-link";

export function observationTitle(observation: Pick<Observation, "date">): string {
  return `Observação de ${formatCalendarDate(observation.date)}`;
}

export function placeText(observation: Pick<Observation, "sector" | "point">): string {
  return [observation.sector?.area.name, observation.sector?.name, observation.point].filter(Boolean).join(" · ");
}

export const OPENED_TASK_NOTE = "Mudar a situação desta observação não muda a tarefa.";
export const SEVERE_WITHOUT_TASK = "Esta observação é grave e ainda não abriu uma tarefa.";

function RecordOf({ observation }: { observation: Observation }) {
  const taskId = observation.record_of.kind === "task" ? observation.record_of.id : null;
  const task = useQuery({ ...taskQueryOptions(taskId ?? ""), enabled: taskId !== null });
  if (taskId === null) return <>Vistoria</>;
  if (!task.data) return <>Tarefa</>;
  return <TextLink href={taskHref(taskId)}>{`Tarefa nº ${task.data.number}`}</TextLink>;
}

function OpenedTask({ observation }: { observation: Observation }) {
  const canReadTasks = useCan("task:read");
  const canUpdate = useCan("observation:update");
  const meId = useMe().data?.id;
  const task = observation.opened_task;
  if (!task) return null;
  const canSee = canReadTasks || task.responsibles.some((person) => person.user_id === meId);
  return (
    <section aria-labelledby="tarefa-aberta" className="flex flex-col gap-3">
      <h2 id="tarefa-aberta" className="text-lg font-semibold">
        Tarefa aberta
      </h2>
      <div className="flex flex-wrap items-center gap-2">
        <span className="font-medium">{`nº ${task.number} · ${task.title}`}</span>
        <TaskStatusBadge status={task.status} />
        <TaskSituationBadge situation={task.situation} daysLate={null} />
      </div>
      <LabeledValueList>
        <LabeledValue label="Responsáveis" value={task.responsibles.map(personName).join(", ")} />
        <LabeledValue label="Prazo" value={task.deadline ? formatCalendarDate(task.deadline) : null} />
      </LabeledValueList>
      {canSee ? (
        <TextLink href={taskHref(task.id)} className="self-start">
          Ver tarefa
        </TextLink>
      ) : null}
      {canUpdate ? <p className="text-sm text-muted-foreground">{OPENED_TASK_NOTE}</p> : null}
    </section>
  );
}

function ObservationView({ observation }: { observation: Observation }) {
  const canUpdate = useCan("observation:update");
  const canRead = useCan("observation:read");
  const canSeeHistory = useCan("change_record:read");
  const title = observationTitle(observation);
  const taskParent = observation.record_of.kind === "task" ? observation.record_of.id : null;
  const parentTask = useQuery({ ...taskQueryOptions(taskParent ?? ""), enabled: taskParent !== null && !canRead });
  const breadcrumb = canRead ? (
    <PageBreadcrumb trail={[{ label: "Observações", href: OBSERVATIONS_PATH }]} current={title} />
  ) : taskParent ? (
    <PageBreadcrumb trail={[{ label: parentTask.data ? `Tarefa nº ${parentTask.data.number}` : "Tarefa", href: taskHref(taskParent) }]} current={title} />
  ) : undefined;
  const place = placeText(observation);
  const entries: MenuEntry[] = [
    ...(canUpdate ? [{ kind: "link" as const, label: "Editar", href: editObservationHref(observation.id) }] : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("observation", observation.id) }] : []),
  ];
  return (
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-6">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        breadcrumb={breadcrumb}
        badges={
          <span className="flex flex-wrap items-center gap-2">
            <ObservationSituationBadge situation={observation.situation} />
            {place ? <span className="text-sm text-muted-foreground">{place}</span> : null}
          </span>
        }
        actions={
          <span className="flex items-center gap-2">
            {canUpdate ? (
              <Button asChild variant="outline" className="max-md:hidden">
                <Link href={editObservationHref(observation.id)}>
                  <Pencil aria-hidden="true" data-icon="inline-start" />
                  Editar
                </Link>
              </Button>
            ) : null}
            <ActionsMenu label="Mais ações" entries={entries} />
          </span>
        }
      />
      <LabeledValueList className="sm:grid sm:grid-cols-2 sm:gap-x-8">
        <LabeledValue label="Data" value={<span className="tabular-nums">{formatCalendarDate(observation.date)}</span>} />
        <LabeledValue label="Registrada por" value={personName(observation.author)} />
        <LabeledValue label="Feita em" value={<RecordOf observation={observation} />} />
        <LabeledValue label="Registrada em" value={<DateTime value={observation.created_at} format="text" />} />
      </LabeledValueList>
      <section aria-labelledby="o-que-foi-visto" className="flex flex-col gap-2">
        <h2 id="o-que-foi-visto" className="text-lg font-semibold">
          O que foi visto
        </h2>
        <p className="whitespace-pre-line break-words">{observation.text}</p>
      </section>
      {observation.situation === "severe" && observation.opened_task === null ? (
        <Alert variant="warning">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-3">
            <p>{SEVERE_WITHOUT_TASK}</p>
            {canUpdate ? (
              <Button asChild variant="outline" className="text-foreground">
                <Link href={`${editObservationHref(observation.id)}#tarefa`}>Abrir tarefa</Link>
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      <OpenedTask observation={observation} />
    </div>
  );
}

export function ObservationPage({ id }: { id: string }) {
  const canRead = useCan("observation:read");
  const observation = useObservation(id);
  if (isApiError(observation.error) && observation.error.status === 403) return <ForbiddenState />;
  if (isApiError(observation.error) && observation.error.status === 404) {
    return canRead ? (
      <NotFoundState listName="Observações" listHref={OBSERVATIONS_PATH} />
    ) : (
      <NotFoundState listName="Minhas tarefas" listHref={MY_TASKS_PATH} />
    );
  }
  if (observation.isError) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <ErrorAlert message={observation.error.message} onRetry={() => void observation.refetch()} />
      </div>
    );
  }
  if (!observation.data) {
    return (
      <div className="mx-auto flex w-full max-w-3xl flex-col gap-4" aria-busy="true">
        <Skeleton className="h-8 w-72" />
        <Skeleton className="h-5 w-56" />
        <Skeleton className="h-5 w-full" />
        <Skeleton className="h-5 w-full" />
        <Skeleton className="h-16 w-full" />
      </div>
    );
  }
  return <ObservationView observation={observation.data} />;
}
