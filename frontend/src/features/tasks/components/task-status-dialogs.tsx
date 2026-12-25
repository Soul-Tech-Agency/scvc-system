"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Info } from "lucide-react";
import { useId, useState } from "react";
import { Controller, useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { NETWORK_ERROR_CODE, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useChangeTaskStatus, type ChangeTaskStatusBody, type Task } from "../api/tasks";
import { NETWORK_TEXT, REFRESH_LABEL, isOpen } from "../lib/labels";
import {
  cancelSchema,
  concludeSchema,
  type CancelInput,
  type CancelValues,
  type ConcludeInput,
  type ConcludeValues,
} from "../schemas/status-schemas";

export type StatusAction = "start" | "conclude" | "back_to_do" | "cancel" | "reopen";

export const STATUS_ACTION_LABELS: Record<StatusAction, string> = {
  start: "Iniciar",
  conclude: "Concluir",
  back_to_do: "Voltar para A fazer",
  cancel: "Cancelar tarefa",
  reopen: "Reabrir",
};

export const STATUS_TOASTS: Record<StatusAction, string> = {
  start: "Tarefa iniciada.",
  conclude: "Tarefa concluída.",
  back_to_do: "Tarefa voltou para A fazer.",
  cancel: "Tarefa cancelada.",
  reopen: "Tarefa reaberta.",
};

export function statusAnnouncement(task: Pick<Task, "number">, action: StatusAction): string {
  return STATUS_TOASTS[action].replace("Tarefa", `Tarefa ${task.number}`);
}

export const FORBIDDEN_TEXT = "Você não tem permissão para esta ação.";

export function isResponsible(task: Pick<Task, "caller_is_responsible">): boolean {
  return task.caller_is_responsible;
}

export function statusActionsFor(
  task: Pick<Task, "status" | "caller_is_responsible">,
  { canUpdate }: { canUpdate: boolean },
): StatusAction[] {
  const mover = canUpdate || isResponsible(task);
  const actions: StatusAction[] = [];
  if (mover && task.status === "to_do") actions.push("start");
  if (mover && isOpen(task.status)) actions.push("conclude");
  if (mover && task.status === "in_progress") actions.push("back_to_do");
  if (canUpdate && isOpen(task.status)) actions.push("cancel");
  if (canUpdate && !isOpen(task.status)) actions.push("reopen");
  return actions;
}

export function useStatusActions(): (task: Pick<Task, "status" | "caller_is_responsible">) => StatusAction[] {
  const canUpdate = useCan("task:update");
  return (task) => statusActionsFor(task, { canUpdate });
}

type Problem = { message: string; refresh: boolean; close: boolean };

type Callbacks = {
  onChanged?: (task: Task, action: StatusAction) => void;
  onGone?: () => void;
  onRefresh?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

function useStatusChange(task: Task, action: StatusAction, callbacks: Callbacks, close: () => void) {
  const change = useChangeTaskStatus();
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const [problem, setProblem] = useState<Problem | null>(null);

  const run = async (body: ChangeTaskStatusBody, onInvalid?: (field: string, message: string) => boolean) => {
    setProblem(null);
    try {
      const next = await change.mutateAsync({ id: task.id, body });
      notify.success(STATUS_TOASTS[action]);
      close();
      callbacks.onChanged?.(next, action);
      return true;
    } catch (error) {
      if (!isApiError(error)) {
        notify.error(errorMessage(error));
        return false;
      }
      if (isHandledByTheShell(error)) return false;
      if (error.status === 403) {
        notify.error(FORBIDDEN_TEXT);
        refreshPermissions(error);
        close();
        callbacks.onRefresh?.();
      } else if (error.status === 404) {
        close();
        callbacks.onGone?.();
      } else if (error.code === "invalid" && error.field && onInvalid?.(error.field, error.message)) {
        return false;
      } else if (error.code === "task_concluded") {
        setProblem({ message: error.message, refresh: false, close: true });
        callbacks.onRefresh?.();
      } else if (error.code === "conflict") {
        setProblem({ message: error.message, refresh: true, close: false });
      } else if (error.code === NETWORK_ERROR_CODE) {
        notify.error(NETWORK_TEXT);
      } else {
        notify.error(error.message);
      }
      return false;
    }
  };

  return { run, pending: change.isPending, problem, setProblem };
}

function ProblemAlert({ problem, onRefresh }: { problem: Problem; onRefresh: () => void }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{problem.message}</p>
        {problem.refresh ? (
          <Button type="button" variant="outline" className="text-foreground" onClick={onRefresh}>
            {REFRESH_LABEL}
          </Button>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

type DialogProps = Callbacks & { task: Task; notices?: readonly string[]; open: boolean; onOpenChange: (open: boolean) => void };

function SimpleStatusDialog({
  task,
  action,
  open,
  onOpenChange,
  ...callbacks
}: DialogProps & { action: "start" | "back_to_do" | "reopen" }) {
  const change = useChangeTaskStatus();
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const copy = {
    start: {
      title: `Iniciar a tarefa nº ${task.number}?`,
      description: `${task.title}. Ela passa para Em andamento.`,
      confirm: "Iniciar",
      pending: "Iniciando…",
    },
    back_to_do: {
      title: `Voltar a tarefa nº ${task.number} para A fazer?`,
      description: `${task.title}. Ela deixa de estar Em andamento.`,
      confirm: "Voltar para A fazer",
      pending: "Voltando…",
    },
    reopen: {
      title: `Reabrir a tarefa nº ${task.number}?`,
      description:
        task.status === "canceled"
          ? `${task.title}. Ela volta para A fazer e o motivo do cancelamento é apagado.`
          : `${task.title}. Ela volta para A fazer e a data de conclusão é apagada.`,
      confirm: "Reabrir tarefa",
      pending: "Reabrindo…",
    },
  }[action];
  const status = action === "start" ? "in_progress" : "to_do";

  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      variant="default"
      title={copy.title}
      description={copy.description}
      confirmLabel={copy.confirm}
      pendingLabel={copy.pending}
      codes={["conflict"]}
      codeHints={{
        conflict: (
          <Button
            type="button"
            variant="outline"
            className="mt-2 text-foreground"
            onClick={() => {
              onOpenChange(false);
              callbacks.onRefresh?.();
            }}
          >
            {REFRESH_LABEL}
          </Button>
        ),
      }}
      onCloseAutoFocus={callbacks.onCloseAutoFocus}
      onConfirm={async () => {
        try {
          const next = await change.mutateAsync({ id: task.id, body: { status } });
          notify.success(STATUS_TOASTS[action]);
          callbacks.onChanged?.(next, action);
        } catch (error) {
          if (isApiError(error) && error.status === 403) {
            refreshPermissions(error);
            onOpenChange(false);
            callbacks.onRefresh?.();
            notify.error(FORBIDDEN_TEXT);
            return;
          }
          if (isApiError(error) && error.status === 404) {
            onOpenChange(false);
            callbacks.onGone?.();
            return;
          }
          throw error;
        }
      }}
    />
  );
}

function Notices({ texts }: { texts: readonly string[] }) {
  if (texts.length === 0) return null;
  return (
    <Alert variant="info">
      <Info aria-hidden="true" />
      <AlertDescription>
        {texts.map((text) => (
          <p key={text}>{text}</p>
        ))}
      </AlertDescription>
    </Alert>
  );
}

function ConcludeDialog({ task, notices = [], open, onOpenChange, ...callbacks }: DialogProps) {
  const id = useId();
  const errorId = `${id}-error`;
  const noteId = `${id}-note`;
  const [other, setOther] = useState(false);
  const [wasOpen, setWasOpen] = useState(open);
  const returnFocus = useReturnFocus(callbacks.onCloseAutoFocus);
  const today = todayInBrasilia();
  const form = useForm<ConcludeInput, unknown, ConcludeValues>({
    resolver: zodResolver(concludeSchema(today)),
    defaultValues: { concluded_on: today },
  });
  const { run, pending, problem, setProblem } = useStatusChange(task, "conclude", callbacks, () =>
    onOpenChange(false),
  );
  const dateError = form.formState.errors.concluded_on?.message;

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setOther(false);
      setProblem(null);
      form.reset({ concluded_on: today });
    }
  }

  const submit = form.handleSubmit(async (values) => {
    await run(other ? { status: "done", concluded_on: values.concluded_on } : { status: "done" }, (field, message) => {
      if (field !== "concluded_on") return false;
      setOther(true);
      form.setError("concluded_on", { type: "invalid", message }, { shouldFocus: true });
      return true;
    });
  });

  const changeOpen = (next: boolean) => {
    if (pending) return;
    onOpenChange(next);
  };

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        showCloseButton={!pending}
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
          <DialogHeader>
            <DialogTitle>{`Concluir a tarefa nº ${task.number}?`}</DialogTitle>
            <DialogDescription>{task.title}</DialogDescription>
          </DialogHeader>
          {problem ? (
            <ProblemAlert
              problem={problem}
              onRefresh={() => {
                onOpenChange(false);
                callbacks.onRefresh?.();
              }}
            />
          ) : null}
          <Notices texts={notices} />
          <fieldset disabled={pending} className="flex flex-col gap-2">
            {other ? (
              <Field data-invalid={dateError ? true : undefined}>
                <FieldLabel htmlFor={id}>Concluída em</FieldLabel>
                <Controller
                  control={form.control}
                  name="concluded_on"
                  render={({ field }) => (
                    <DateInput
                      ref={field.ref}
                      name={field.name}
                      onBlur={field.onBlur}
                      id={id}
                      value={field.value}
                      onChange={field.onChange}
                      aria-invalid={dateError ? true : undefined}
                      aria-describedby={dateError ? `${errorId} ${noteId}` : noteId}
                      className="max-w-48"
                    />
                  )}
                />
                {dateError ? <FieldErrorMessage id={errorId} message={dateError} /> : null}
                <FieldDescription id={noteId}>Para corrigir a data depois, reabra a tarefa e conclua de novo.</FieldDescription>
              </Field>
            ) : (
              <LabeledValueList>
                <LabeledValue
                  label="Concluída em"
                  value={`${formatCalendarDate(today)} (hoje)`}
                  action={
                    <Button
                      type="button"
                      variant="link"
                      autoFocus
                      className="max-sm:h-11"
                      onClick={() => {
                        setOther(true);
                        requestAnimationFrame(() => form.setFocus("concluded_on"));
                      }}
                    >
                      Outra data
                    </Button>
                  }
                />
              </LabeledValueList>
            )}
          </fieldset>
          <DialogFooter>
            <Button type="button" variant="outline" disabled={pending} onClick={() => onOpenChange(false)} className="max-sm:h-11">
              Cancelar
            </Button>
            <PendingButton type="submit" pending={pending} pendingLabel="Concluindo…" className="max-sm:h-11">
              Concluir tarefa
            </PendingButton>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

function CancelTaskDialog({ task, notices = [], open, onOpenChange, ...callbacks }: DialogProps) {
  const id = useId();
  const errorId = `${id}-error`;
  const [wasOpen, setWasOpen] = useState(open);
  const returnFocus = useReturnFocus(callbacks.onCloseAutoFocus);
  const form = useForm<CancelInput, unknown, CancelValues>({
    resolver: zodResolver(cancelSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });
  const { run, pending, problem, setProblem } = useStatusChange(task, "cancel", callbacks, () => onOpenChange(false));
  const reasonError = form.formState.errors.reason?.message;

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setProblem(null);
      form.reset({ reason: "" });
    }
  }

  const submit = form.handleSubmit(async (values) => {
    await run({ status: "canceled", reason: values.reason }, (field, message) => {
      if (field !== "reason") return false;
      form.setError("reason", { type: "invalid", message }, { shouldFocus: true });
      return true;
    });
  });

  const changeOpen = (next: boolean) => {
    if (pending) return;
    onOpenChange(next);
  };

  return (
    <Dialog open={open} onOpenChange={changeOpen}>
      <DialogContent
        showCloseButton={!pending}
        className="sm:max-w-md"
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("reason");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <form noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
          <DialogHeader>
            <DialogTitle>{`Cancelar a tarefa nº ${task.number}?`}</DialogTitle>
            <DialogDescription>
              {`${task.title}. Ela sai das tarefas abertas e do % no prazo. Você pode reabrir depois.`}
            </DialogDescription>
          </DialogHeader>
          {problem ? (
            <ProblemAlert
              problem={problem}
              onRefresh={() => {
                onOpenChange(false);
                callbacks.onRefresh?.();
              }}
            />
          ) : null}
          <Notices texts={notices} />
          {problem?.close ? null : (
            <fieldset disabled={pending} className="flex flex-col gap-2">
              <Field data-invalid={reasonError ? true : undefined}>
                <FieldLabel htmlFor={id}>Motivo do cancelamento</FieldLabel>
                <Textarea
                  {...form.register("reason")}
                  id={id}
                  rows={3}
                  autoComplete="off"
                  aria-invalid={reasonError ? true : undefined}
                  aria-describedby={reasonError ? errorId : undefined}
                  className="min-h-11 max-md:text-base"
                />
                {reasonError ? <FieldErrorMessage id={errorId} message={reasonError} /> : null}
              </Field>
            </fieldset>
          )}
          <DialogFooter>
            {problem?.close ? (
              <Button type="button" variant="outline" onClick={() => onOpenChange(false)} className="max-sm:h-11">
                Fechar
              </Button>
            ) : (
              <>
                <Button type="button" variant="outline" disabled={pending} onClick={() => onOpenChange(false)} className="max-sm:h-11">
                  Voltar
                </Button>
                <PendingButton type="submit" variant="destructive" pending={pending} pendingLabel="Cancelando…" className="max-sm:h-11">
                  Cancelar tarefa
                </PendingButton>
              </>
            )}
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
  );
}

export function TaskStatusDialogs({
  task,
  notices,
  dialog,
  onClose,
  ...callbacks
}: Callbacks & { task: Task | null; notices?: readonly string[]; dialog: StatusAction | null; onClose: () => void }) {
  if (!task) return null;
  const props = (action: StatusAction) => ({
    task,
    open: dialog === action,
    onOpenChange: (open: boolean) => {
      if (!open) onClose();
    },
    ...callbacks,
  });
  return (
    <>
      <SimpleStatusDialog action="start" {...props("start")} />
      <SimpleStatusDialog action="back_to_do" {...props("back_to_do")} />
      <SimpleStatusDialog action="reopen" {...props("reopen")} />
      <ConcludeDialog notices={notices} {...props("conclude")} />
      <CancelTaskDialog notices={notices} {...props("cancel")} />
    </>
  );
}
