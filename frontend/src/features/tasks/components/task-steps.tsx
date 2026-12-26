"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info, TriangleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useForm } from "react-hook-form";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS } from "@/lib/api/register-key";
import { formatDateTimeText } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { HoldsPage } from "@/lib/page-hold";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useChangeSteps, useTaskSteps, type StepChange, type TaskStep } from "../api/steps";
import { TEXT_MAX } from "../lib/labels";
import { personLabel } from "../lib/person-label";
import { stepSchema, type StepInput, type StepValues } from "../schemas/step-schema";

export const STEPS_TEXTS = {
  title: "Passos",
  add: "Novo passo",
  rename: "Renomear",
  renameTitle: "Renomear o passo",
  up: "Mover para cima",
  down: "Mover para baixo",
  remove: "Remover",
  removed: "Passo removido.",
  irreversible: "Esta ação não pode ser desfeita.",
  unknown: "Não foi possível saber quantos passos faltam.",
};

export function stepPlaceText(place: number, total: number): string {
  return `Passo ${place} de ${total}`;
}

export function currentNameText(name: string): string {
  return `Nome atual: ${name}`;
}

export function stepsLeftText(left: number): string {
  return left === 1 ? "Falta 1 passo." : `Faltam ${left} passos.`;
}

export function StepsLeft({ taskId }: { taskId: string }) {
  const steps = useTaskSteps(taskId);
  if (!steps.data && steps.errorUpdateCount > 0) {
    return (
      <Alert variant="warning" role="status">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col items-start gap-2">
          <p>{STEPS_TEXTS.unknown}</p>
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="text-foreground max-sm:h-11"
            onClick={() => void steps.refetch()}
          >
            Tentar de novo
          </Button>
        </AlertDescription>
      </Alert>
    );
  }
  const left = steps.data?.filter((step) => !step.done).length ?? 0;
  if (left === 0) return null;
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>{stepsLeftText(left)}</AlertDescription>
    </Alert>
  );
}

const ADD_ERRORS = { codes: REGISTER_KEY_ERRORS };

type Change = (change: StepChange) => Promise<TaskStep[]>;

function useStepForm(text: string) {
  return useForm<StepInput, unknown, StepValues>({
    resolver: zodResolver(stepSchema),
    mode: "onSubmit",
    defaultValues: { text },
  });
}

function AddStep({ onChange, onRegisterAsNew }: { onChange: Change; onRegisterAsNew: () => void }) {
  const form = useStepForm("");
  const added = useRef(false);
  const { isSubmitting, isDirty } = form.formState;

  useEffect(() => {
    if (isSubmitting || !added.current) return;
    added.current = false;
    form.setFocus("text");
  }, [isSubmitting, form]);

  return (
    <Form
      form={form}
      warnOnLeave={false}
      className="gap-2"
      apiErrors={ADD_ERRORS}
      onSubmit={async ({ text }) => {
        await onChange({ kind: "add", text });
        form.reset({ text: "" });
        added.current = true;
      }}
    >
      {isDirty ? <HoldsPage /> : null}
      <EarlierRecordActions onRegisterAsNew={onRegisterAsNew} />
      <div className="flex flex-col gap-2 sm:flex-row sm:items-end">
        <div className="min-w-0 flex-1">
          <FormField
            control={form.control}
            name="text"
            label={STEPS_TEXTS.add}
            render={({ field, controlProps }) => (
              <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} />
            )}
          />
        </div>
        <SubmitButton variant="outline" pendingLabel="Adicionando…">
          Adicionar
        </SubmitButton>
      </div>
    </Form>
  );
}

function RenameForm({ step, current, onChange, onClose }: { step: TaskStep; current: string; onChange: Change; onClose: () => void }) {
  const [conflicted, setConflicted] = useState(false);
  const seen = conflicted ? current : step.text;
  const form = useStepForm(step.text);
  return (
    <Form
      form={form}
      warnOnLeave={false}
      className="gap-4"
      onSubmit={async ({ text }) => {
        try {
          if (text !== seen) await onChange({ kind: "update", id: step.id, body: { text, seen_text: seen } });
        } catch (error) {
          if (isApiError(error) && error.code === "conflict") setConflicted(true);
          throw error;
        }
        onClose();
      }}
    >
      <FormField
        control={form.control}
        name="text"
        label="Passo"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} />
        )}
      />
      {conflicted ? <p className="text-sm wrap-anywhere text-muted-foreground">{currentNameText(current)}</p> : null}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel="Salvando…">
          Salvar
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function StepRow({ step, canWork, entries, onTick }: { step: TaskStep; canWork: boolean; entries: MenuEntry[]; onTick: (done: boolean) => void }) {
  const id = useId();
  const doneText = step.done_by && step.done_at ? `${personLabel(step.done_by)} · ${formatDateTimeText(step.done_at)}` : null;
  return (
    <li className="flex items-start gap-2">
      <div className="flex min-h-11 min-w-0 flex-1 items-start gap-3 py-2.5">
        <Checkbox
          id={id}
          checked={step.done}
          disabled={!canWork}
          aria-describedby={doneText ? `${id}-done` : undefined}
          className="mt-0.5"
          onCheckedChange={(checked) => onTick(checked === true)}
        />
        <div className="flex min-w-0 flex-col gap-0.5">
          <label htmlFor={id} className={step.done ? "wrap-anywhere text-muted-foreground line-through" : "wrap-anywhere"}>
            {step.text}
          </label>
          {doneText ? (
            <span id={`${id}-done`} className="text-sm text-muted-foreground tabular-nums">
              {doneText}
            </span>
          ) : null}
        </div>
      </div>
      <ActionsMenu label={`Ações do passo ${step.text}`} entries={entries} />
    </li>
  );
}

export function TaskSteps({ taskId, canWork, canManage }: { taskId: string; canWork: boolean; canManage: boolean }) {
  const headingId = useId();
  const heading = useRef<HTMLHeadingElement>(null);
  const steps = useTaskSteps(taskId);
  const { change, registerAsNew } = useChangeSteps(taskId);
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const [renaming, setRenaming] = useState<TaskStep | null>(null);
  const [removing, setRemoving] = useState<TaskStep | null>(null);
  const [removed, setRemoved] = useState(false);
  const [place, setPlace] = useState("");
  const returnFocus = useReturnFocus();
  const rows = steps.data ?? [];

  if (steps.data?.length === 0 && !canWork && !canManage) return null;

  const run: Change = async (next) => {
    try {
      return await change.mutateAsync(next);
    } catch (error) {
      refreshPermissions(error);
      throw error;
    }
  };
  const showError = (error: unknown) => {
    if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
  };
  const move = (step: TaskStep, from: number, to: number) => {
    setPlace("");
    run({
      kind: "update",
      id: step.id,
      body: { position: to, seen_position: from, seen_neighbour_id: rows[to - 1].id },
    })
      .then((list) => setPlace(stepPlaceText(list.findIndex(({ id }) => id === step.id) + 1, list.length)))
      .catch(showError);
  };
  const entriesOf = (step: TaskStep, index: number): MenuEntry[] =>
    canManage
      ? [
          { kind: "action", label: STEPS_TEXTS.rename, onSelect: () => setRenaming(step) },
          ...(index > 0
            ? [{ kind: "action" as const, label: STEPS_TEXTS.up, onSelect: () => move(step, index + 1, index) }]
            : []),
          ...(index < rows.length - 1
            ? [{ kind: "action" as const, label: STEPS_TEXTS.down, onSelect: () => move(step, index + 1, index + 2) }]
            : []),
          {
            kind: "destructive",
            label: STEPS_TEXTS.remove,
            onSelect: () => {
              setRemoved(false);
              setRemoving(step);
            },
          },
        ]
      : [];

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-2">
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h2 id={headingId} ref={heading} tabIndex={-1} className="text-lg font-semibold outline-none">
          {STEPS_TEXTS.title}
        </h2>
        <p role="status" className="text-sm text-muted-foreground tabular-nums">
          {rows.length > 0 ? `${rows.filter((step) => step.done).length} de ${rows.length}` : null}
        </p>
      </div>
      <p role="status" className="sr-only">
        {place}
      </p>
      {steps.isPending ? (
        <div role="status" aria-busy="true" className="flex flex-col gap-3">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-11" />
          <Skeleton className="h-11" />
        </div>
      ) : steps.isError ? (
        <ErrorAlert message={errorMessage(steps.error)} onRetry={() => void steps.refetch()} />
      ) : (
        <ol className="flex flex-col divide-y empty:hidden">
          {rows.map((step, index) => (
            <StepRow
              key={step.id}
              step={step}
              canWork={canWork}
              entries={entriesOf(step, index)}
              onTick={(done) => void run({ kind: "update", id: step.id, body: { done } }).catch(showError)}
            />
          ))}
        </ol>
      )}
      {canWork && !steps.isPending ? (
        <div hidden={steps.isError}>
          <AddStep onChange={run} onRegisterAsNew={registerAsNew} />
        </div>
      ) : null}
      <Dialog open={renaming !== null} onOpenChange={(open) => (open ? undefined : setRenaming(null))}>
        <DialogContent
          className="sm:max-w-md"
          aria-describedby={undefined}
          onOpenAutoFocus={returnFocus.onOpenAutoFocus}
          onCloseAutoFocus={returnFocus.onCloseAutoFocus}
          onSubmit={(event: FormEvent) => event.stopPropagation()}
        >
          <DialogHeader>
            <DialogTitle>{STEPS_TEXTS.renameTitle}</DialogTitle>
          </DialogHeader>
          {renaming ? (
            <RenameForm
              step={renaming}
              current={rows.find(({ id }) => id === renaming.id)?.text ?? renaming.text}
              onChange={run}
              onClose={() => setRenaming(null)}
            />
          ) : null}
        </DialogContent>
      </Dialog>
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => (open ? undefined : setRemoving(null))}
        title={removing ? `Remover o passo “${removing.text}”?` : ""}
        description={STEPS_TEXTS.irreversible}
        confirmLabel={STEPS_TEXTS.remove}
        pendingLabel="Removendo…"
        blockingCodes={{ conflict: null }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          heading.current?.focus();
        }}
        onConfirm={async () => {
          if (!removing) return;
          await run({ kind: "remove", id: removing.id });
          setRemoved(true);
          notify.success(STEPS_TEXTS.removed);
        }}
      />
    </section>
  );
}
