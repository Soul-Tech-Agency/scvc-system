"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState, type ReactNode } from "react";
import { Controller, useForm, type Control } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Field } from "@/components/ui/field";
import { Textarea } from "@/components/ui/textarea";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { formatCalendarDate, formatDate } from "@/lib/formatters";
import { spokenMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useCloseTimeSheet, useReopenTimeSheet, type Closing, type SheetDay } from "../api/time-clock";
import { unexplainedText } from "../lib/expected-hours";
import { closingChecks, pairText, todayIn, type ClosingChecks } from "../lib/time";
import {
  closeSchema,
  reopenSchema,
  type CloseInput,
  type CloseValues,
  type ReopenInput,
  type ReopenValues,
} from "../schemas/staff-schemas";
import { InfoLine, ProblemAlert, problemOf, type Problem } from "./dialog-parts";

type DialogProps = {
  employeeId: string;
  employeeName: string;
  month: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onReload: () => void;
};

function Frame({ open, onOpenChange, children }: { open: boolean; onOpenChange: (open: boolean) => void; children: ReactNode }) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg" onOpenAutoFocus={returnFocus.onOpenAutoFocus} onCloseAutoFocus={returnFocus.onCloseAutoFocus}>
        {children}
      </DialogContent>
    </Dialog>
  );
}

const RELOAD_CODES = [
  "conflict",
  "month_already_closed",
  "month_incomplete",
  "long_nights_unconfirmed",
  "long_days_unconfirmed",
  "roles_to_check_unconfirmed",
];

function inTheseDays(dates: readonly string[]): string {
  return dates.length === 1 ? "neste dia" : "nestes dias";
}

function DaysToFix({
  month,
  description,
  message,
  dates,
  onOpenChange,
}: {
  month: string;
  description: string;
  message: string;
  dates: string[];
  onOpenChange: (open: boolean) => void;
}) {
  return (
    <div className="flex flex-col gap-6">
      <DialogHeader>
        <DialogTitle>{`Fechar o mês de ${spokenMonth(month)}`}</DialogTitle>
        <DialogDescription>{description}</DialogDescription>
      </DialogHeader>
      <ProblemAlert problem={{ variant: "warning", message }}>
        <ul className="flex flex-col gap-1">
          {dates.map((date) => (
            <li key={date}>{formatCalendarDate(date)}</li>
          ))}
        </ul>
      </ProblemAlert>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={() => onOpenChange(false)}>
          Voltar
        </Button>
      </DialogFooter>
    </div>
  );
}

function ConfirmField({
  control,
  name,
  label,
}: {
  control: Control<CloseInput, unknown, CloseValues>;
  name: "confirm_long_days" | "confirm_roles_to_check";
  label: string;
}) {
  const errorId = useId();
  return (
    <Controller
      control={control}
      name={name}
      render={({ field, fieldState }) => (
        <Field data-invalid={fieldState.invalid || undefined}>
          <label className="flex min-h-11 cursor-pointer items-center gap-2 text-sm md:min-h-9">
            <Checkbox
              ref={field.ref}
              checked={field.value}
              onBlur={field.onBlur}
              onCheckedChange={(checked) => field.onChange(checked === true)}
              aria-invalid={fieldState.invalid || undefined}
              aria-describedby={fieldState.invalid ? errorId : undefined}
            />
            <span>{label}</span>
          </label>
          {fieldState.error?.message ? <FieldErrorMessage id={errorId} message={fieldState.error.message} /> : null}
        </Field>
      )}
    />
  );
}

type ClosingDraft = { problem: Problem | null; alreadyClosed: boolean; typed: CloseInput | null };

function CloseForm({
  employeeId,
  employeeName,
  month,
  unexplained,
  checks: { longDays, longNights, rolesToCheck },
  draft: { problem, alreadyClosed, typed },
  onDraft,
  onOpenChange,
  onReload,
}: Omit<DialogProps, "open"> & {
  unexplained: string | null;
  checks: ClosingChecks;
  draft: ClosingDraft;
  onDraft: (change: Partial<ClosingDraft>) => void;
}) {
  const close = useCloseTimeSheet(employeeId, month);
  const consequenceId = useId();
  const unexplainedId = useId();
  const form = useForm<CloseInput, unknown, CloseValues>({
    resolver: zodResolver(closeSchema(todayIn, { hasLongDays: longDays.length > 0, hasRolesToCheck: rolesToCheck > 0 })),
    mode: "onTouched",
    defaultValues: {
      signed_on: typed?.signed_on ?? todayIn(),
      confirm_long_days: false,
      confirm_roles_to_check: false,
      long_nights: longNights.map(({ pair: { entrada } }) => ({
        punch_id: entrada.punch_id,
        reason: typed?.long_nights.find((night) => night.punch_id === entrada.punch_id)?.reason ?? "",
      })),
    },
  });

  const submit = form.handleSubmit(async (values) => {
    onDraft({ problem: null });
    try {
      await close.mutateAsync(values);
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "invalid" && error.field === "signed_on") {
        form.setError("signed_on", { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      onDraft({
        problem: problemOf(error),
        typed: form.getValues(),
        ...(isApiError(error) && error.code === "month_already_closed" ? { alreadyClosed: true } : {}),
      });
      if (isApiError(error) && RELOAD_CODES.includes(error.code)) onReload();
      return;
    }
    notify.success("Mês fechado.");
    onOpenChange(false);
  });

  return (
    <form
      noValidate
      aria-describedby={unexplained ? `${unexplainedId} ${consequenceId}` : consequenceId}
      onSubmit={(event) => void submit(event)}
      onChange={() => onDraft({ typed: form.getValues() })}
      className="flex flex-col gap-6"
    >
      <DialogHeader>
        <DialogTitle>{`Fechar o mês de ${spokenMonth(month)}`}</DialogTitle>
        <DialogDescription>{`Feche depois que ${employeeName} assinar a folha impressa.`}</DialogDescription>
      </DialogHeader>
      {problem ? <ProblemAlert problem={problem} /> : null}
      <fieldset disabled={close.isPending} className="flex flex-col gap-4">
        {unexplained ? <InfoLine id={unexplainedId}>{unexplained}</InfoLine> : null}
        <FormField
          control={form.control}
          name="signed_on"
          label="Data da assinatura"
          description="O dia em que ele assinou a folha impressa."
          render={({ field, controlProps }) => (
            <DateInput
              {...controlProps}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              ref={field.ref}
              name={field.name}
              autoFocus
              className="max-md:h-11"
            />
          )}
        />
        {longNights.map(({ date, pair }, index) => (
          <FormField
            key={pair.entrada.punch_id}
            control={form.control}
            name={`long_nights.${index}.reason`}
            label={`Motivo da jornada de ${formatCalendarDate(date)}`}
            description={`${pairText(pair)}: mais de 12 horas, passando da meia-noite. Se faltou uma marcação, volte e corrija o ponto.`}
            render={({ field, controlProps }) => (
              <Textarea {...controlProps} {...field} rows={2} className="max-md:text-base" />
            )}
          />
        ))}
        {longDays.length > 0 ? (
          <ConfirmField
            control={form.control}
            name="confirm_long_days"
            label={`Conferi a jornada com mais de 12 horas em: ${longDays.map((date) => formatCalendarDate(date)).join(", ")}.`}
          />
        ) : null}
        {rolesToCheck > 0 ? (
          <ConfirmField
            control={form.control}
            name="confirm_roles_to_check"
            label={`${rolesToCheck === 1 ? "1 marcação tem" : `${rolesToCheck} marcações têm`} Entrada ou Saída escolhida pelo funcionário sem conferir. Fechar o mês assim mesmo.`}
          />
        ) : null}
        <InfoLine id={consequenceId}>
          {`Depois de fechado, não dá para incluir, alterar nem desconsiderar marcações de ${spokenMonth(month).split(" de ")[0]}. Para ajustar, o dono precisa reabrir o mês.`}
        </InfoLine>
      </fieldset>
      <DialogFooter>
        {alreadyClosed ? (
          <Button type="button" onClick={() => onOpenChange(false)}>
            Fechar
          </Button>
        ) : (
          <>
            <Button type="button" variant="outline" disabled={close.isPending} onClick={() => onOpenChange(false)}>
              Voltar
            </Button>
            <PendingButton type="submit" pending={close.isPending} pendingLabel="Fechando…">
              Fechar mês
            </PendingButton>
          </>
        )}
      </DialogFooter>
    </form>
  );
}

function ReopenForm({ employeeId, month, closing, onOpenChange, onReload }: Omit<DialogProps, "open" | "employeeName"> & { closing: Closing }) {
  const reopen = useReopenTimeSheet(employeeId, month);
  const consequenceId = useId();
  const [problem, setProblem] = useState<Problem | null>(null);
  const form = useForm<ReopenInput, unknown, ReopenValues>({
    resolver: zodResolver(reopenSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });

  const submit = form.handleSubmit(async ({ reason }) => {
    setProblem(null);
    try {
      await reopen.mutateAsync(reason);
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "invalid" && error.field === "reason") {
        form.setError("reason", { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      if (isApiError(error) && error.status === 404) {
        notify.info("Esse mês já tinha sido reaberto.");
        onReload();
        onOpenChange(false);
        return;
      }
      setProblem(problemOf(error));
      return;
    }
    notify.success("Mês reaberto.");
    onOpenChange(false);
  });

  return (
    <form noValidate aria-describedby={consequenceId} onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
      <DialogHeader>
        <DialogTitle>{`Reabrir o mês de ${spokenMonth(month)}?`}</DialogTitle>
        <DialogDescription>
          {`Fechado em ${formatDate(closing.created_at)}; a folha foi assinada em ${formatCalendarDate(closing.signed_on)}.`}
        </DialogDescription>
      </DialogHeader>
      {problem ? <ProblemAlert problem={problem} /> : null}
      <fieldset disabled={reopen.isPending} className="flex flex-col gap-4">
        <FormField
          control={form.control}
          name="reason"
          label="Motivo"
          render={({ field, controlProps }) => (
            <>
              <Textarea {...controlProps} {...field} rows={3} autoFocus className="max-md:text-base" />
            </>
          )}
        />
        <InfoLine id={consequenceId}>
          O mês volta a aceitar ajustes. Depois, imprima a folha de novo, colha a nova assinatura e feche o mês outra vez.
        </InfoLine>
      </fieldset>
      <DialogFooter>
        <Button type="button" variant="outline" disabled={reopen.isPending} onClick={() => onOpenChange(false)}>
          Voltar
        </Button>
        <PendingButton type="submit" pending={reopen.isPending} pendingLabel="Reabrindo…">
          Reabrir mês
        </PendingButton>
      </DialogFooter>
    </form>
  );
}

type SheetProps = { days: readonly SheetDay[]; rolesToCheckRefuse: boolean };

function ClosingContent({ days, rolesToCheckRefuse, ...props }: Omit<DialogProps, "open"> & SheetProps) {
  const [draft, setDraft] = useState<ClosingDraft>({ problem: null, alreadyClosed: false, typed: null });
  const checks = closingChecks(days);
  const checked = [...checks.longDays, ...checks.longNights.map(({ pair }) => pair.entrada.punch_id)].concat(String(checks.rolesToCheck)).join();
  if (checks.missing.length > 0) {
    return (
      <DaysToFix
        month={props.month}
        description="O mês só fecha com todas as entradas e saídas marcadas. Toque em “Voltar” e, nas ações do dia (três pontos), em “Ver as marcações”."
        message={`Falta marcação ${inTheseDays(checks.missing)}. Corrija o ponto e feche o mês de novo:`}
        dates={checks.missing}
        onOpenChange={props.onOpenChange}
      />
    );
  }
  if (rolesToCheckRefuse && checks.roleDays.length > 0) {
    return (
      <DaysToFix
        month={props.month}
        description="O mês só fecha depois de conferir as escolhas do funcionário. Toque em “Voltar” e em “Ver o dia”, na lista de dias para conferir."
        message={`Falta conferir a Entrada ou Saída escolhida ${inTheseDays(checks.roleDays)}. Confira e feche o mês de novo:`}
        dates={checks.roleDays}
        onOpenChange={props.onOpenChange}
      />
    );
  }
  return (
    <CloseForm
      key={checked}
      {...props}
      unexplained={unexplainedText(days)}
      checks={checks}
      draft={draft}
      onDraft={(change) => setDraft((current) => ({ ...current, ...change }))}
    />
  );
}

export function CloseTimeSheetDialog({ open, ...props }: DialogProps & SheetProps) {
  return (
    <Frame open={open} onOpenChange={props.onOpenChange}>
      <ClosingContent {...props} />
    </Frame>
  );
}

export function ReopenTimeSheetDialog({ closing, ...props }: Omit<DialogProps, "employeeName"> & { closing: Closing | null }) {
  return (
    <Frame open={props.open && closing !== null} onOpenChange={props.onOpenChange}>
      {closing ? <ReopenForm {...props} closing={closing} /> : null}
    </Frame>
  );
}
