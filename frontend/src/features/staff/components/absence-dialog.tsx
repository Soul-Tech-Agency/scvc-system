"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { RadioField } from "@/components/shared/radio-field";
import { TwoStepDialog } from "@/components/shared/two-step-dialog";
import { Button } from "@/components/ui/button";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { isLostAnswer } from "@/lib/api/register-key";
import { notify } from "@/lib/notify";
import { isCalendarDate } from "@/lib/validators";

import { useRegisterAbsence, useRemoveAbsence, type Absence } from "../api/time-clock";
import { ABSENCE_KINDS, ABSENCE_LABELS, removalText } from "../lib/expected-hours";
import { hasCode, isNotFound } from "../lib/page-errors";
import { daysBetween } from "../lib/salary";
import { absenceSchema, type AbsenceInput, type AbsenceValues } from "../schemas/staff-schemas";
import { InfoLine, ProblemAlert, problemOf, type Problem } from "./dialog-parts";

const FORM = "absence";
const MAYBE_SAVED = "Pode ser a que você acabou de registrar: confira no ponto do mês.";
const FIELDS = ["kind", "starts_on", "ends_on"] as const satisfies readonly (keyof AbsenceInput)[];
const KIND_OPTIONS = ABSENCE_KINDS.map((kind) => ({ value: kind, label: ABSENCE_LABELS[kind] }));
const NOT_COUNTED = "Dia com previsto 0h00, como domingo ou feriado, não conta como falta.";

function daysText(kind: string, startsOn: string, endsOn: string): string {
  if (!isCalendarDate(startsOn) || !isCalendarDate(endsOn) || endsOn < startsOn) return "";
  const days = daysBetween(startsOn, endsOn) + 1;
  const count = days === 1 ? "1 dia." : `${days} dias.`;
  return kind === "absence" || kind === "justified_absence" ? `${count} ${NOT_COUNTED}` : count;
}

export function AbsenceDialog({
  employeeId,
  employeeName,
  date,
  onClose,
}: {
  employeeId: string;
  employeeName: string;
  date: string;
  onClose: () => void;
}) {
  const register = useRegisterAbsence(employeeId);
  const lineId = useId();
  const body = useRef<HTMLFormElement>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [refused, setRefused] = useState<{ field: keyof AbsenceInput } | null>(null);
  const [lastDayEdited, setLastDayEdited] = useState(false);
  const [answerLost, setAnswerLost] = useState(false);
  const form = useForm<AbsenceInput, unknown, AbsenceValues>({
    resolver: zodResolver(absenceSchema),
    mode: "onTouched",
    defaultValues: { kind: "", starts_on: date, ends_on: date },
  });
  const lastDayError = form.formState.errors.ends_on;
  const [kind, startsOn, endsOn] = useWatch({ control: form.control, name: ["kind", "starts_on", "ends_on"] });

  useEffect(() => {
    if (problem) body.current?.querySelector<HTMLElement>("[data-form-alert]")?.focus();
  }, [problem]);

  useEffect(() => {
    if (refused) form.setFocus(refused.field);
  }, [refused, form]);

  const close = () => {
    if (register.isPending) return;
    form.reset();
    onClose();
  };

  const submit = form.handleSubmit(async (values) => {
    setProblem(null);
    try {
      await register.mutateAsync(values);
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      const field = isApiError(error) && error.code === "invalid" ? FIELDS.find((item) => item === error.field) : undefined;
      if (isApiError(error) && field) {
        form.setError(field, { type: "api", message: error.message });
        setRefused({ field });
        return;
      }
      setProblem(
        answerLost && hasCode(error, "absence_overlaps")
          ? { variant: "destructive", message: `${errorMessage(error)} ${MAYBE_SAVED}` }
          : problemOf(error),
      );
      if (isLostAnswer(error)) setAnswerLost(true);
      return;
    }
    notify.success("Ausência registrada.");
    onClose();
  });

  return (
    <TwoStepDialog
      open
      onOpenChange={close}
      step={1}
      title={`Registrar ausência de ${employeeName}`}
      description="O tipo e os dias aparecem na folha do ponto, e o funcionário também vê."
      footer={
        <>
          <Button type="button" variant="outline" disabled={register.isPending} onClick={close}>
            Cancelar
          </Button>
          <PendingButton
            type="submit"
            form={FORM}
            aria-describedby={lineId}
            pending={register.isPending}
            pendingLabel="Registrando…"
          >
            Registrar
          </PendingButton>
        </>
      }
    >
      <form id={FORM} ref={body} noValidate onSubmit={(event) => void submit(event)} className="flex flex-col gap-4">
        {problem ? <ProblemAlert problem={problem} /> : null}
        <fieldset disabled={register.isPending} className="flex flex-col gap-4">
          <RadioField control={form.control} name="kind" legend="Tipo" options={KIND_OPTIONS} />
          <div className="flex flex-col gap-2">
            <div className="grid items-start gap-4 sm:grid-cols-2">
              <FormField
                control={form.control}
                name="starts_on"
                label="Primeiro dia"
                render={({ field, controlProps }) => (
                  <DateInput
                    {...controlProps}
                    value={field.value}
                    onChange={(next) => {
                      field.onChange(next);
                      if (!lastDayEdited && isCalendarDate(next)) form.setValue("ends_on", next);
                      if (lastDayError) void form.trigger("ends_on");
                    }}
                    onBlur={field.onBlur}
                    ref={field.ref}
                    name={field.name}
                    className="max-md:h-11"
                  />
                )}
              />
              <FormField
                control={form.control}
                name="ends_on"
                label="Último dia"
                render={({ field, controlProps }) => (
                  <DateInput
                    {...controlProps}
                    value={field.value}
                    onChange={(next) => {
                      setLastDayEdited(true);
                      field.onChange(next);
                    }}
                    onBlur={field.onBlur}
                    ref={field.ref}
                    name={field.name}
                    className="max-md:h-11"
                  />
                )}
              />
            </div>
            <p aria-live="polite" className="text-muted-foreground empty:sr-only">
              {daysText(kind, startsOn, endsOn)}
            </p>
          </div>
        </fieldset>
        <InfoLine id={lineId}>Não informe o motivo aqui, e guarde atestados fora do sistema.</InfoLine>
      </form>
    </TwoStepDialog>
  );
}

export function RemoveAbsenceDialog({ absence, onClose }: { absence: Absence; onClose: () => void }) {
  const remove = useRemoveAbsence();

  const confirm = async () => {
    try {
      await remove.mutateAsync(absence.id);
      notify.success("Ausência removida.");
    } catch (error) {
      if (!isNotFound(error)) throw error;
      notify.info("Essa ausência já tinha sido removida.");
    }
  };

  return (
    <ConfirmDialog
      open
      onOpenChange={onClose}
      title="Remover a ausência?"
      description={removalText(absence)}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      codes={["month_closed", "conflict"]}
      onConfirm={confirm}
    />
  );
}
