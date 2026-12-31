"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useId, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { ErrorAlert } from "@/components/shared/error-state";
import { FormField } from "@/components/shared/form-field";
import { Duration } from "@/components/shared/formatted-values";
import { NumberTextInput, type NumberTextInputProps } from "@/components/shared/number-text-input";
import { PendingButton } from "@/components/shared/pending-button";
import { TwoStepDialog } from "@/components/shared/two-step-dialog";
import { Button } from "@/components/ui/button";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { Skeleton } from "@/components/ui/skeleton";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate, formatDuration } from "@/lib/formatters";
import { currentMonthInBrasilia } from "@/lib/month";
import { notify } from "@/lib/notify";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { isCalendarDate } from "@/lib/validators";

import { useRemoveWorkSchedule, useSetWorkSchedule, useWorkSchedules, type WorkSchedule } from "../api/time-clock";
import { WEEKDAYS, parseHours } from "../lib/expected-hours";
import { isNotFound } from "../lib/page-errors";
import { todayIn } from "../lib/time";
import { workScheduleSchema, type WorkScheduleInput, type WorkScheduleValues } from "../schemas/staff-schemas";
import { ProblemAlert, problemOf, type Problem } from "./dialog-parts";

const FORM = "work-schedule";

type Draft = { values: WorkScheduleInput; correcting: string | null };

function valuesOf({ starts_on, minutes }: WorkSchedule): WorkScheduleInput {
  return { starts_on, hours: minutes.map((day) => formatDuration(day)) };
}

function nextSchedule(schedules: readonly WorkSchedule[]): WorkScheduleInput {
  const hours = schedules[0] ? valuesOf(schedules[0]).hours : WEEKDAYS.map(() => "");
  return { starts_on: `${currentMonthInBrasilia()}-01`, hours };
}

function dateNotes(startsOn: string, schedules: readonly WorkSchedule[], correcting: string | null): string {
  if (!isCalendarDate(startsOn)) return "";
  const date = formatCalendarDate(startsOn);
  const exists = (day: string) => schedules.some((schedule) => schedule.starts_on === day);
  return [
    exists(startsOn) ? `Já existe um horário desde ${date}. Salvar substitui esse.` : "",
    correcting && correcting !== startsOn && exists(correcting)
      ? `O horário desde ${formatCalendarDate(correcting)} continua cadastrado. Para tirar, use Remover.`
      : "",
    startsOn > todayIn() ? `Começa a valer em ${date}.` : "",
    schedules.length === 0 ? "Meses antes dessa data não mostram previsto." : "",
  ]
    .filter(Boolean)
    .join(" ");
}

function HoursInput({ value, onChange, onBlur, ...props }: Omit<NumberTextInputProps, "sanitize">) {
  return (
    <NumberTextInput
      {...props}
      inputMode="numeric"
      value={value}
      onChange={onChange}
      onBlur={(event) => {
        const minutes = parseHours(value);
        if (minutes !== null) onChange(formatDuration(minutes));
        onBlur?.(event);
      }}
      sanitize={(text) => text.replace(/[^\dh:,.]/gi, "")}
    />
  );
}

function ScheduleForm({
  schedules,
  draft,
  pending,
  onSave,
  onRemove,
}: {
  schedules: readonly WorkSchedule[];
  draft: Draft | null;
  pending: boolean;
  onSave: (values: WorkScheduleValues) => Promise<void>;
  onRemove: (schedule: WorkSchedule, draft: Draft | null) => void;
}) {
  const id = useId();
  const [correcting, setCorrecting] = useState(draft?.correcting ?? null);
  const corrected = schedules.find((schedule) => schedule.starts_on === correcting);
  const latest = corrected ? valuesOf(corrected) : nextSchedule(schedules);
  const form = useForm<WorkScheduleInput, unknown, WorkScheduleValues>({
    resolver: zodResolver(workScheduleSchema),
    mode: "onTouched",
    defaultValues: draft?.values ?? latest,
    values: draft || (correcting && !corrected) ? undefined : latest,
    resetOptions: { keepDirtyValues: true },
  });
  const { isDirty } = form.formState;
  const [startsOn, hours] = useWatch({ control: form.control, name: ["starts_on", "hours"] });
  const minutes = hours.map(parseHours);
  useInitialFocus(true, () => form.setFocus("starts_on"));

  const copyMonday = () => {
    const monday = form.getValues("hours.0");
    if (parseHours(monday) === null) {
      void form.trigger("hours.0", { shouldFocus: true });
      return;
    }
    for (const day of [1, 2, 3, 4]) form.setValue(`hours.${day}`, monday, { shouldDirty: true, shouldValidate: true });
  };
  const correct = (schedule: WorkSchedule) => {
    form.reset(valuesOf(schedule), { keepDirtyValues: false, keepFieldsRef: true });
    setCorrecting(schedule.starts_on);
    form.setFocus("hours.0");
  };

  return (
    <form id={FORM} noValidate onSubmit={(event) => void form.handleSubmit(onSave)(event)}>
      <fieldset disabled={pending} className="flex flex-col gap-4">
        <div className="flex flex-col gap-2">
          <FormField
            control={form.control}
            name="starts_on"
            label="Vale a partir de"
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
          <p role="status" className="text-muted-foreground empty:sr-only">
            {dateNotes(startsOn, schedules, correcting)}
          </p>
        </div>
        <FieldSet aria-describedby={`${id}-how`} className="gap-3">
          <FieldLegend variant="label">Horas por dia</FieldLegend>
          <FieldDescription id={`${id}-how`}>Digite 8 para 8h00, ou 730 para 7h30.</FieldDescription>
          <div className="grid items-start gap-3 sm:grid-cols-3">
            {WEEKDAYS.map((weekday, day) => (
              <FormField
                key={weekday}
                control={form.control}
                name={`hours.${day}`}
                label={weekday}
                render={({ field, controlProps }) => (
                  <HoursInput {...controlProps} {...field} className="tabular-nums max-md:h-11" />
                )}
              />
            ))}
            <p className="self-center sm:col-span-2">
              {"Na semana: "}
              <Duration minutes={minutes.reduce<number>((sum, day) => sum + (day ?? 0), 0)} className="font-medium" />
            </p>
          </div>
          <Button type="button" variant="link" className="h-auto self-start px-0 max-md:min-h-11" onClick={copyMonday}>
            Copiar segunda até sexta
          </Button>
          <p role="status" className="empty:sr-only">
            {minutes.every((day) => day === 0) ? "Com tudo em 0h00, o previsto deixa de aparecer a partir dessa data." : ""}
          </p>
        </FieldSet>
        <p className="text-muted-foreground">Os dias antes dessa data ficam como estão.</p>
        {schedules.length > 0 ? (
          <section aria-labelledby={`${id}-list`} className="flex flex-col gap-1">
            <h3 id={`${id}-list`} className="font-medium">
              Horários já cadastrados
            </h3>
            <ul className="flex flex-col divide-y">
              {schedules.map((schedule) => {
                const date = formatCalendarDate(schedule.starts_on);
                const week = schedule.minutes.reduce((sum, day) => sum + day, 0);
                return (
                  <li key={schedule.starts_on} className="flex flex-wrap items-center justify-between gap-2 py-2">
                    <span className="tabular-nums">{`Desde ${date} · ${formatDuration(week)} por semana`}</span>
                    <span className="flex gap-2">
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="max-md:h-11"
                        aria-label={`Corrigir o horário desde ${date}`}
                        onClick={() => correct(schedule)}
                      >
                        Corrigir
                      </Button>
                      <Button
                        type="button"
                        variant="outline"
                        size="sm"
                        className="max-md:h-11"
                        aria-label={`Remover o horário desde ${date}`}
                        onClick={() => onRemove(schedule, isDirty || correcting ? { values: form.getValues(), correcting } : null)}
                      >
                        Remover
                      </Button>
                    </span>
                  </li>
                );
              })}
            </ul>
          </section>
        ) : null}
      </fieldset>
    </form>
  );
}

function ScheduleSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-4">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-16 w-44" />
      <Skeleton className="h-52" />
    </div>
  );
}

export function WorkScheduleDialog({
  employeeId,
  employeeName,
  onClose,
}: {
  employeeId: string;
  employeeName: string;
  onClose: () => void;
}) {
  const list = useWorkSchedules(employeeId);
  const save = useSetWorkSchedule(employeeId);
  const remove = useRemoveWorkSchedule(employeeId);
  const body = useRef<HTMLDivElement>(null);
  const [problem, setProblem] = useState<Problem | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [removing, setRemoving] = useState<WorkSchedule | null>(null);
  const schedules = list.data;
  const pending = save.isPending || remove.isPending;
  const before = removing ? schedules?.find((schedule) => schedule.starts_on < removing.starts_on) : undefined;

  useEffect(() => {
    if (problem) body.current?.querySelector<HTMLElement>("[data-form-alert]")?.focus();
  }, [problem]);

  const close = () => {
    if (!pending) onClose();
  };
  const goTo = (schedule: WorkSchedule | null) => {
    setProblem(null);
    setRemoving(schedule);
  };
  const refuse = (error: unknown) => {
    if (isApiError(error) && isHandledByTheShell(error)) return;
    setProblem(problemOf(error));
  };

  const saveSchedule = async ({ starts_on, hours }: WorkScheduleValues) => {
    setProblem(null);
    try {
      await save.mutateAsync({ startsOn: starts_on, minutes: hours });
    } catch (error) {
      refuse(error);
      return;
    }
    notify.success("Horário salvo.");
    onClose();
  };

  const removeSchedule = async (schedule: WorkSchedule) => {
    setProblem(null);
    try {
      await remove.mutateAsync(schedule.starts_on);
      notify.success("Horário removido.");
    } catch (error) {
      if (!isNotFound(error)) {
        refuse(error);
        return;
      }
      await list.refetch();
      notify.info("Esse horário já tinha sido removido.");
    }
    if (draft?.values.starts_on === schedule.starts_on) setDraft(null);
    goTo(null);
  };

  return (
    <TwoStepDialog
      open
      onOpenChange={close}
      step={removing ? 2 : 1}
      title={
        removing ? `Remover o horário desde ${formatCalendarDate(removing.starts_on)}?` : `Horário previsto de ${employeeName}`
      }
      description={
        !removing
          ? "Horas que se espera em cada dia. Sem horário de entrada."
          : before?.minutes.some((day) => day > 0)
            ? "Os dias voltam a usar o horário anterior."
            : "Os dias ficam sem previsto."
      }
      footer={
        removing ? (
          <>
            <Button key="back" type="button" variant="outline" autoFocus disabled={pending} onClick={() => goTo(null)}>
              Voltar
            </Button>
            <PendingButton
              key="remove"
              type="button"
              variant="destructive"
              pending={remove.isPending}
              pendingLabel="Removendo…"
              onClick={() => void removeSchedule(removing)}
            >
              Remover
            </PendingButton>
          </>
        ) : (
          <>
            <Button key="cancel" type="button" variant="outline" disabled={pending} onClick={close}>
              Cancelar
            </Button>
            <PendingButton
              key="save"
              type="submit"
              form={FORM}
              pending={save.isPending}
              pendingLabel="Salvando…"
              disabled={!schedules}
            >
              Salvar
            </PendingButton>
          </>
        )
      }
    >
      <div ref={body} className="flex flex-col gap-4 empty:hidden">
        {problem ? <ProblemAlert problem={problem} /> : null}
        {removing ? null : schedules ? (
          <ScheduleForm
            schedules={schedules}
            draft={draft}
            pending={save.isPending}
            onSave={saveSchedule}
            onRemove={(schedule, typed) => {
              if (typed) setDraft(typed);
              goTo(schedule);
            }}
          />
        ) : list.isPending ? (
          <ScheduleSkeleton />
        ) : (
          <ErrorAlert message="Não foi possível ver os horários." onRetry={() => void list.refetch()} />
        )}
      </div>
    </TwoStepDialog>
  );
}
