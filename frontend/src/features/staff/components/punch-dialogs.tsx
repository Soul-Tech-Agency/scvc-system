"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useForm, type Control } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { PendingButton } from "@/components/shared/pending-button";
import { TimeInput } from "@/components/shared/time-input";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { REGISTER_AS_NEW_LABEL, isEarlierRecordError, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import { formatCalendarDate, formatTime } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useReturnFocus } from "@/lib/use-return-focus";

import { addPunchPath, useAddPunch, useChangePunch, useCheckRole, useDisregardPunch, type TimePunch } from "../api/time-clock";
import { brasiliaInstant, instantDate, todayIn } from "../lib/time";
import {
  TEXT_MAX_LENGTH,
  disregardSchema,
  punchSchema,
  textLength,
  type PunchInput,
  type PunchValues,
} from "../schemas/staff-schemas";
import { InfoLine, ProblemAlert, problemOf, type Problem } from "./dialog-parts";

export type PunchAction =
  | { kind: "add"; date: string }
  | { kind: "change"; punch: TimePunch }
  | { kind: "disregard"; punch: TimePunch }
  | { kind: "system_role"; punch: TimePunch };

const ADD_PAIRS_LINE =
  "As marcações são pareadas pela ordem do horário (Entrada, Saída, Entrada…). Se faltou a Saída, informe o dia e a hora em que ele saiu. Confira os pares depois de salvar.";
const PAIRS_LINE = "As marcações são pareadas pela ordem do horário (Entrada, Saída, Entrada…). Confira os pares depois de salvar.";
const PREVIOUS_MONTH_LINE = "Esta marcação faz parte de uma jornada que começou no mês anterior, que está fechado.";

function ReasonField({ control, autoFocus }: { control: Control<PunchInput, unknown, PunchValues>; autoFocus?: boolean }) {
  return (
    <FormField
      control={control}
      name="reason"
      label="Motivo"
      description="Não escreva sobre doença ou saúde."
      render={({ field, controlProps }) => (
        <>
          <Textarea {...controlProps} {...field} rows={2} autoFocus={autoFocus} className="max-md:text-base" />
          <p aria-hidden="true" className="text-right text-sm text-muted-foreground tabular-nums">
            {`${textLength(field.value)}/${TEXT_MAX_LENGTH}`}
          </p>
        </>
      )}
    />
  );
}

function PunchForm({
  action,
  employeeName,
  employeeId,
  monthOpen,
  onDone,
  onClose,
  onReload,
}: {
  action: PunchAction;
  employeeName: string;
  employeeId: string;
  monthOpen: boolean;
  onDone: () => void;
  onClose: () => void;
  onReload: () => void;
}) {
  const add = useAddPunch(employeeId);
  const change = useChangePunch();
  const disregard = useDisregardPunch();
  const checkRole = useCheckRole();
  const { renew: renewKey } = useRegisterKey(addPunchPath(employeeId));
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const formElement = useRef<HTMLFormElement>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [savedEarlier, setSavedEarlier] = useState(false);
  const [blocked, setBlocked] = useState(false);
  const punch = action.kind === "add" ? null : action.punch;
  const onlyReason = action.kind === "disregard" || action.kind === "system_role";
  const time = punch ? formatTime(punch.punched_at) : "";
  const form = useForm<PunchInput, unknown, PunchValues>({
    resolver: zodResolver(onlyReason ? disregardSchema : punchSchema(todayIn)),
    mode: "onTouched",
    defaultValues: {
      date: punch ? instantDate(punch.punched_at) : action.kind === "add" ? action.date : "",
      time,
      reason: "",
    },
  });
  const pending = add.isPending || change.isPending || disregard.isPending || checkRole.isPending;

  useEffect(() => {
    if (problem && action.kind === "add") formElement.current?.querySelector<HTMLElement>("[data-form-alert]")?.focus();
  }, [problem, action.kind]);

  const save = async (values: PunchValues) => {
    setProblem(null);
    setSavedEarlier(false);
    try {
      if (action.kind === "add") {
        const { alreadySaved } = await add.mutateAsync({
          punched_at: brasiliaInstant(values.date, values.time),
          reason: values.reason,
          answerLost: answerLost.current,
        });
        outcome.saved(alreadySaved, "Marcação incluída.");
      } else if (action.kind === "change") {
        if (values.date === instantDate(action.punch.punched_at) && values.time === time) {
          form.setError("time", { type: "same", message: "Informe um horário diferente do atual." }, { shouldFocus: true });
          return;
        }
        await change.mutateAsync({
          id: action.punch.id,
          punched_at: brasiliaInstant(values.date, values.time),
          reason: values.reason,
          version: action.punch.version,
        });
        notify.success("Marcação alterada.");
      } else if (action.kind === "system_role") {
        await checkRole.mutateAsync({ id: action.punch.id, accept: false, reason: values.reason, version: action.punch.version });
        notify.success("A marcação voltou à ordem do sistema.");
      } else {
        await disregard.mutateAsync({ id: action.punch.id, reason: values.reason });
        notify.success("Marcação desconsiderada.");
      }
    } catch (error) {
      if (action.kind === "add" && outcome.refusedAfterLeaving(error)) return;
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      setSavedEarlier(isApiError(error) && isEarlierRecordError(error.code));
      if (isApiError(error) && error.code === "invalid" && (error.field === "reason" || error.field === "punched_at")) {
        form.setError(error.field === "reason" ? "reason" : "time", { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      if (isApiError(error) && error.code === "month_closed") {
        setBlocked(true);
        setProblem({ variant: "destructive", message: monthOpen ? `${error.message} ${PREVIOUS_MONTH_LINE}` : error.message });
        return;
      }
      if (isApiError(error) && (error.code === "punch_disregarded" || error.code === "role_not_to_check" || error.status === 404)) onReload();
      setProblem(problemOf(error));
      return;
    }
    if (!outcome.hasLeft()) onDone();
  };
  const submit = (event?: FormEvent) => void form.handleSubmit(save)(event);

  const title =
    action.kind === "add"
      ? `Incluir marcação para ${employeeName}`
      : action.kind === "change"
        ? `Alterar a marcação das ${time}`
        : action.kind === "system_role"
          ? `Usar a ordem do sistema na marcação das ${time}?`
          : `Desconsiderar a marcação das ${time}?`;
  const description =
    action.kind === "add"
      ? "Use quando ele esqueceu de bater o ponto. A marcação entra nas horas e ele vê o motivo."
      : action.kind === "change"
        ? "Informe o novo horário e o motivo. O horário de antes fica no histórico, e ele vê o motivo."
        : action.kind === "system_role"
          ? "A escolha do funcionário fica no histórico, mas a ordem do horário volta a decidir se é Entrada ou Saída. O funcionário vê o motivo."
          : "Ela continua visível, marcada como Desconsiderado, mas sai do cálculo das horas. O funcionário vê o motivo.";
  const button = action.kind === "add" ? "Incluir marcação" : action.kind === "change" ? "Alterar marcação" : action.kind === "system_role" ? "Usar a ordem do sistema" : "Desconsiderar";
  const pendingLabel = action.kind === "add" ? "Incluindo…" : action.kind === "change" ? "Alterando…" : action.kind === "system_role" ? "Salvando…" : "Desconsiderando…";

  return (
    <form ref={formElement} noValidate onSubmit={submit} className="flex flex-col gap-6">
      <DialogHeader>
        <DialogTitle>{title}</DialogTitle>
        <DialogDescription>{description}</DialogDescription>
      </DialogHeader>
      {problem ? (
        <ProblemAlert
          problem={problem}
          onRefresh={() => {
            onClose();
            onReload();
          }}
        >
          {savedEarlier ? (
            <Button
              type="button"
              variant="outline"
              className="text-foreground"
              onClick={() => {
                renewKey();
                answerLost.current = false;
                submit();
              }}
            >
              {REGISTER_AS_NEW_LABEL}
            </Button>
          ) : null}
        </ProblemAlert>
      ) : null}
      <fieldset disabled={pending} className="flex flex-col gap-4">
        {action.kind === "change" ? (
          <LabeledValueList>
            <LabeledValue
              label="Marcação atual"
              value={`${formatCalendarDate(instantDate(action.punch.punched_at))} às ${time}, ${
                action.punch.origin === "employee" ? "marcada pelo funcionário" : "incluída pelo gestor"
              }`}
            />
          </LabeledValueList>
        ) : null}
        {!onlyReason ? (
          <div className="flex flex-wrap gap-4">
            <FormField
              control={form.control}
              name="date"
              label="Data"
              render={({ field, controlProps }) => (
                <DateInput
                  {...controlProps}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  ref={field.ref}
                  name={field.name}
                  className="max-md:h-11"
                />
              )}
            />
            <FormField
              control={form.control}
              name="time"
              label="Hora"
              render={({ field, controlProps }) => (
                <TimeInput
                  {...controlProps}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  ref={field.ref}
                  name={field.name}
                  autoFocus
                  autoComplete="off"
                  className="max-w-32 max-md:h-11"
                />
              )}
            />
          </div>
        ) : null}
        <ReasonField control={form.control} autoFocus={onlyReason} />
        <InfoLine>{action.kind === "add" ? ADD_PAIRS_LINE : PAIRS_LINE}</InfoLine>
      </fieldset>
      <DialogFooter>
        <Button type="button" variant="outline" disabled={pending} onClick={onClose}>
          {onlyReason ? "Voltar" : "Cancelar"}
        </Button>
        <PendingButton
          type="submit"
          variant={action.kind === "disregard" ? "destructive" : "default"}
          pending={pending}
          pendingLabel={pendingLabel}
          disabled={blocked}
        >
          {button}
        </PendingButton>
      </DialogFooter>
    </form>
  );
}

export function PunchDialog({
  action,
  open,
  onOpenChange,
  employeeName,
  employeeId,
  monthOpen,
  onReload,
  onCloseAutoFocus,
}: {
  action: PunchAction | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  employeeName: string;
  employeeId: string;
  monthOpen: boolean;
  onReload: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog open={open && action !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="max-h-[90dvh] overflow-y-auto sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        {action ? (
          <PunchForm
            action={action}
            employeeName={employeeName}
            employeeId={employeeId}
            monthOpen={monthOpen}
            onDone={() => onOpenChange(false)}
            onClose={() => onOpenChange(false)}
            onReload={onReload}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
