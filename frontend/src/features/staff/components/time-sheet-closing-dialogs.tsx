"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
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
import { formatCalendarDate, formatDate } from "@/lib/formatters";
import { spokenMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useCloseTimeSheet, useReopenTimeSheet, type Closing } from "../api/time-clock";
import { todayIn } from "../lib/time";
import {
  TEXT_MAX_LENGTH,
  closeSchema,
  reopenSchema,
  textLength,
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

function CloseForm({ employeeId, employeeName, month, onOpenChange, onReload }: Omit<DialogProps, "open">) {
  const close = useCloseTimeSheet(employeeId, month);
  const consequenceId = useId();
  const [problem, setProblem] = useState<Problem | null>(null);
  const [alreadyClosed, setAlreadyClosed] = useState(false);
  const form = useForm<CloseInput, unknown, CloseValues>({
    resolver: zodResolver(closeSchema(todayIn)),
    mode: "onTouched",
    defaultValues: { signed_on: todayIn() },
  });

  const submit = form.handleSubmit(async ({ signed_on }) => {
    setProblem(null);
    try {
      await close.mutateAsync(signed_on);
    } catch (error) {
      if (isApiError(error) && isHandledByTheShell(error)) return;
      if (isApiError(error) && error.code === "invalid" && error.field === "signed_on") {
        form.setError("signed_on", { type: "api", message: error.message }, { shouldFocus: true });
        return;
      }
      if (isApiError(error) && error.code === "month_already_closed") {
        setAlreadyClosed(true);
        onReload();
      }
      setProblem(problemOf(error));
      return;
    }
    notify.success("Mês fechado.");
    onOpenChange(false);
  });

  return (
    <form noValidate aria-describedby={consequenceId} onSubmit={(event) => void submit(event)} className="flex flex-col gap-6">
      <DialogHeader>
        <DialogTitle>{`Fechar o mês de ${spokenMonth(month)}`}</DialogTitle>
        <DialogDescription>{`Feche depois que ${employeeName} assinar a folha impressa.`}</DialogDescription>
      </DialogHeader>
      {problem ? <ProblemAlert problem={problem} /> : null}
      <fieldset disabled={close.isPending} className="flex flex-col gap-4">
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
        <InfoLine id={consequenceId}>
          {`Depois de fechado, não dá para incluir, alterar nem desconsiderar marcações de ${spokenMonth(month).split(" de ")[0]}. Para ajustar, reabra o mês com um motivo.`}
        </InfoLine>
      </fieldset>
      <DialogFooter>
        {alreadyClosed ? (
          <Button type="button" className="max-sm:h-11" onClick={() => onOpenChange(false)}>
            Fechar
          </Button>
        ) : (
          <>
            <Button type="button" variant="outline" disabled={close.isPending} className="max-sm:h-11" onClick={() => onOpenChange(false)}>
              Voltar
            </Button>
            <PendingButton type="submit" pending={close.isPending} pendingLabel="Fechando…" className="max-sm:h-11">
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
              <p aria-hidden="true" className="text-right text-sm text-muted-foreground tabular-nums">
                {`${textLength(field.value)}/${TEXT_MAX_LENGTH}`}
              </p>
            </>
          )}
        />
        <InfoLine id={consequenceId}>
          O mês volta a aceitar ajustes. Depois, imprima a folha de novo, colha a nova assinatura e feche o mês outra vez.
        </InfoLine>
      </fieldset>
      <DialogFooter>
        <Button type="button" variant="outline" disabled={reopen.isPending} className="max-sm:h-11" onClick={() => onOpenChange(false)}>
          Voltar
        </Button>
        <PendingButton type="submit" pending={reopen.isPending} pendingLabel="Reabrindo…" className="max-sm:h-11">
          Reabrir mês
        </PendingButton>
      </DialogFooter>
    </form>
  );
}

export function CloseTimeSheetDialog(props: DialogProps) {
  return (
    <Frame open={props.open} onOpenChange={props.onOpenChange}>
      <CloseForm {...props} />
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
