"use client";

import { Check, TriangleAlert, X } from "lucide-react";
import Link from "next/link";
import { useId, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { isForbidden, useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate, formatCount, formatDateTimeText } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { todayInBrasilia } from "@/lib/period";

import { useObservations } from "../api/observations";
import { useConcludeRoutineRun, useRoutineRun, type RoutineRun } from "../api/routine-runs";
import { NEW_OBSERVATION_PATH, ROUTINE_RUNS_PATH, TODAY_PATH, personName, placeText } from "../lib/labels";
import { longDay } from "../lib/routines";
import { unrecordedItems, useRunChecks } from "../lib/run-checks";
import { canOpenTask } from "../lib/task-access";
import { ObservationOf } from "./observation-of";
import { RunStatusBadge } from "./task-badges";

export const ROUTINE_RUN_TEXTS = {
  toMark: "Marque o que você fez",
  onlyWhenConcluded: "O que você marcar só fica registrado quando concluir a rotina.",
  items: "Itens",
  noItems: "Esta rotina não tem itens.",
  noItemsToMark: "Esta rotina não tem itens. Conclua quando terminar.",
  marked: "Marcado",
  notMarked: "Não marcado",
  conclude: "Concluir rotina",
  concluding: "Concluindo…",
  concluded: "Rotina concluída.",
  allMarked: "Todos os itens foram marcados.",
  final: "Depois de concluída, a rotina não muda.",
  unmarked: "Itens sem marcar",
  unrecorded: "Você marcou e não ficou registrado:",
  recordUnrecorded: "Registrar em uma observação",
  understood: "Entendi",
  observations: "Observações desta rotina",
  noObservations: "Nenhuma ainda.",
  record: "Registrar observação",
};

const recordHref = (runId: string) => `${NEW_OBSERVATION_PATH}?execucao=${runId}`;

const TODAY = { label: "Hoje", href: TODAY_PATH };
const RUNS = { label: "Execuções", href: ROUTINE_RUNS_PATH };

export function markedText(marked: number, total: number): string {
  return `${formatCount(marked)} de ${formatCount(total)} ${total === 1 ? "marcado" : "marcados"}`;
}

function beforeConcluding(items: number, unmarked: number): string {
  if (items === 0) return ROUTINE_RUN_TEXTS.final;
  if (unmarked === 0) return `${ROUTINE_RUN_TEXTS.allMarked} ${ROUTINE_RUN_TEXTS.final}`;
  return `${unmarked === 1 ? "1 item ficou" : `${formatCount(unmarked)} itens ficaram`} sem marcar. ${ROUTINE_RUN_TEXTS.final}`;
}

function RunChecklist({
  items,
  checked,
  onChange,
}: {
  items: RoutineRun["items"];
  checked: string[];
  onChange: (checked: string[]) => void;
}) {
  const headingId = useId();
  const marked = items.filter((item) => checked.includes(item.item_id)).length;
  return (
    <div role="group" aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold">
        {ROUTINE_RUN_TEXTS.toMark}
      </h2>
      <p>{ROUTINE_RUN_TEXTS.onlyWhenConcluded}</p>
      <p role="status" className="text-sm text-muted-foreground tabular-nums">
        {markedText(marked, items.length)}
      </p>
      <ul className="divide-y surface">
        {items.map(({ item_id: id, text }) => (
          <li key={id}>
            <label className="flex min-h-14 cursor-pointer items-center gap-3 px-4 py-2">
              <Checkbox
                checked={checked.includes(id)}
                className="scroll-mb-24 max-md:size-5"
                onCheckedChange={(now) => onChange(now === true ? [...checked, id] : checked.filter((each) => each !== id))}
              />
              <span className="min-w-0 wrap-anywhere">{text}</span>
            </label>
          </li>
        ))}
      </ul>
    </div>
  );
}

function RunItems({ run, noItems }: { run: RoutineRun; noItems: string }) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold">
        {ROUTINE_RUN_TEXTS.items}
      </h2>
      {run.items.length === 0 ? (
        <p>{noItems}</p>
      ) : (
        <ul aria-labelledby={headingId} className="divide-y surface">
          {run.items.map((item) => {
            const Icon = item.checked ? Check : X;
            return (
              <li key={item.item_id} className="flex min-h-14 items-center justify-between gap-3 px-4 py-2">
                <span className="min-w-0 wrap-anywhere">{item.text}</span>
                {run.status === "done" ? (
                  <span className="flex shrink-0 items-center gap-1 text-sm">
                    <Icon aria-hidden="true" className="size-4" />
                    {item.checked ? ROUTINE_RUN_TEXTS.marked : ROUTINE_RUN_TEXTS.notMarked}
                  </span>
                ) : null}
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

function RunObservations({ run }: { run: RoutineRun }) {
  const headingId = useId();
  const canReadAll = useCan("observation:read");
  const canRecordAny = useCan("observation:create");
  const canReadTasks = useCan("task:read");
  const canList = canReadAll || run.caller_is_responsible;
  const canRecord = canRecordAny || run.caller_is_responsible;
  const observations = useObservations({ routine_run_id: run.id, per_page: 100 }, { enabled: canList });
  if (!canList && !canRecord) return null;
  return (
    <section aria-labelledby={headingId} aria-busy={observations.isLoading || undefined} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold">
        {ROUTINE_RUN_TEXTS.observations}
      </h2>
      {observations.isLoading ? <Skeleton className="h-16" /> : null}
      {observations.isLoadingError ? (
        <ErrorAlert message={errorMessage(observations.error)} onRetry={() => void observations.refetch()} />
      ) : null}
      {observations.data?.data.length === 0 ? <p>{ROUTINE_RUN_TEXTS.noObservations}</p> : null}
      {observations.data && observations.data.data.length > 0 ? (
        <ol aria-labelledby={headingId} className="divide-y">
          {observations.data.data.map((observation) => (
            <li key={observation.id} className="flex flex-col gap-2 py-4">
              <div className="flex flex-wrap items-baseline gap-x-2">
                <span className="wrap-anywhere">{personName(observation.author)}</span>
                <span className="text-sm text-muted-foreground tabular-nums">
                  {formatDateTimeText(observation.created_at)}
                </span>
              </div>
              <ObservationOf
                id={observation.id}
                observation={{
                  ...observation,
                  attachments: observation.attachments.filter((file) => file.removed_at === null),
                }}
                linksTask={observation.opened_task !== null && canOpenTask(canReadTasks, observation.opened_task)}
              />
            </li>
          ))}
        </ol>
      ) : null}
      {canRecord ? (
        <Button asChild variant="outline" className="max-md:w-full md:self-start">
          <Link href={recordHref(run.id)}>{ROUTINE_RUN_TEXTS.record}</Link>
        </Button>
      ) : null}
    </section>
  );
}

function RunView({ run }: { run: RoutineRun }) {
  const canRead = useCan("routine:read");
  const canUpdate = useCan("routine:update");
  const canRecordAny = useCan("observation:create");
  const conclude = useConcludeRoutineRun(run.id);
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const { checked, change } = useRunChecks(run.id);
  const [confirming, setConfirming] = useState(false);

  const canConclude = run.status === "pending" && (canUpdate || run.caller_is_responsible);
  const unmarked = run.items.filter((item) => !checked.includes(item.item_id));
  const unrecorded = unrecordedItems(run, checked);
  const isInToday = run.caller_is_responsible && run.day === todayInBrasilia();

  return (
    <div className={canConclude ? "mx-auto w-full max-w-2xl max-md:pb-24" : "mx-auto w-full max-w-2xl"}>
      <DocumentTitle title={run.title} />
      <PageHeader
        title={run.title}
        breadcrumb={<PageBreadcrumb trail={[canRead && !isInToday ? RUNS : TODAY]} current={run.title} />}
        badges={<RunStatusBadge run={run} />}
        description={`${longDay(run.day)} · ${placeText(run)}`}
      />
      <div className="flex flex-col gap-6">
        {unrecorded.length > 0 ? (
          <Alert variant="warning">
            <TriangleAlert aria-hidden="true" />
            <AlertTitle>{ROUTINE_RUN_TEXTS.unrecorded}</AlertTitle>
            <AlertDescription className="flex flex-col items-start gap-3">
              <ul className="list-disc pl-5 wrap-anywhere">
                {unrecorded.map((item) => (
                  <li key={item.item_id}>{item.text}</li>
                ))}
              </ul>
              <div className="flex flex-wrap gap-2">
                {canRecordAny || run.caller_is_responsible ? (
                  <Button
                    asChild
                    variant="outline"
                    className="max-w-full text-foreground max-md:h-auto max-md:min-h-12 max-md:whitespace-normal"
                  >
                    <Link href={`${recordHref(run.id)}&fiz=${unrecorded.map((item) => item.item_id).join(",")}&etapa=1`}>
                      {ROUTINE_RUN_TEXTS.recordUnrecorded}
                    </Link>
                  </Button>
                ) : null}
                <Button
                  type="button"
                  variant="outline"
                  className="text-foreground"
                  onClick={() => {
                    change([]);
                    focusPageHeading();
                  }}
                >
                  {ROUTINE_RUN_TEXTS.understood}
                </Button>
              </div>
            </AlertDescription>
          </Alert>
        ) : null}
        {canConclude && run.not_done ? (
          <p>{`Esta rotina era de ${formatCalendarDate(run.day)}. Você ainda pode concluir.`}</p>
        ) : null}
        {run.concluded_by && run.concluded_at ? (
          <p>{`Concluída por ${personName(run.concluded_by)} em ${formatDateTimeText(run.concluded_at)}.`}</p>
        ) : null}
        {canConclude && run.items.length > 0 ? (
          <RunChecklist items={run.items} checked={checked} onChange={change} />
        ) : (
          <RunItems run={run} noItems={canConclude ? ROUTINE_RUN_TEXTS.noItemsToMark : ROUTINE_RUN_TEXTS.noItems} />
        )}
        {canConclude ? (
          <div
            data-bottom-actions
            className="fixed inset-x-0 bottom-0 z-10 border-t bg-background p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] md:static md:border-0 md:p-0"
          >
            <Button type="button" className="max-md:w-full" onClick={() => setConfirming(true)}>
              {ROUTINE_RUN_TEXTS.conclude}
            </Button>
          </div>
        ) : null}
        <RunObservations run={run} />
      </div>
      <ConfirmDialog
        open={confirming && canConclude}
        onOpenChange={setConfirming}
        title={`Concluir a rotina ${run.title}?`}
        description={beforeConcluding(run.items.length, unmarked.length)}
        notice={
          unmarked.length > 0 ? (
            <ul aria-label={ROUTINE_RUN_TEXTS.unmarked} className="list-disc pl-5 text-sm wrap-anywhere">
              {unmarked.map((item) => (
                <li key={item.item_id}>{item.text}</li>
              ))}
            </ul>
          ) : null
        }
        confirmLabel={ROUTINE_RUN_TEXTS.conclude}
        pendingLabel={ROUTINE_RUN_TEXTS.concluding}
        variant="default"
        codes={["run_concluded", "conflict", "invalid"]}
        onConfirm={async () => {
          const concluded = await conclude.mutateAsync(
            run.items.filter((item) => checked.includes(item.item_id)).map((item) => item.item_id),
          );
          if (unrecordedItems(concluded, checked).length === 0) notify.success(ROUTINE_RUN_TEXTS.concluded);
        }}
        onError={refreshPermissions}
      />
    </div>
  );
}

function RunSkeleton({ list }: { list: typeof TODAY }) {
  return (
    <div role="status" aria-busy="true" className="mx-auto flex w-full max-w-2xl flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <PageBreadcrumb trail={[list]} current="Rotina" />
      <Skeleton className="h-8 w-2/3" />
      <Skeleton className="h-6 w-1/2" />
      {Array.from({ length: 3 }, (_, index) => (
        <Skeleton key={index} className="h-14" />
      ))}
    </div>
  );
}

export function RoutineRunPage({ id }: { id: string }) {
  const list = useCan("routine:read") ? RUNS : TODAY;
  const run = useRoutineRun(id);
  const runError = usePageError(run);
  if (run.isPending) return <RunSkeleton list={list} />;
  if (isForbidden(runError)) return <ForbiddenState />;
  if (isApiError(runError) && runError.status === 404) return <NotFoundState listName={list.label} listHref={list.href} />;
  if (!run.data) {
    return (
      <div className="mx-auto w-full max-w-2xl">
        <ErrorAlert message={errorMessage(run.error)} onRetry={() => void run.refetch()} />
      </div>
    );
  }
  return <RunView key={run.data.id} run={run.data} />;
}
