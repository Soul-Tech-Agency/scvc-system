"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useReverseRun } from "../api/runs";
import { formatCompetence } from "../lib/competence";
import { RELOAD_RUN_LABEL, isConflict } from "../lib/conflict";
import { ConflictAlert } from "./conflict-alert";

export const REVERSE_RUN_TEXTS = {
  title: (month: string) => `Estornar a folha de ${month}?`,
  body: "A versão atual deixa de entrar nos relatórios, nas provisões e no custo. O registro e as versões anteriores continuam na tela. Para registrar a folha certa depois, crie uma nova folha.",
  reason: "Motivo do estorno",
  reasonHelp: "Aparece no histórico de versões.",
  reasonRequired: "Informe o motivo do estorno.",
  back: "Voltar",
  confirm: "Estornar",
  pending: "Estornando…",
  done: (month: string) => `Folha de ${month} estornada.`,
};

export const REASON_MAX = 500;

const API_ERRORS: ApiErrorOptions<ReverseInput> = {
  codes: { conflict: "none", run_changed: "none", run_void: "none" },
};

const reverseSchema = z.object({
  reason: z.string().trim().min(1, { error: REVERSE_RUN_TEXTS.reasonRequired }).max(REASON_MAX),
});

type ReverseInput = z.input<typeof reverseSchema>;
type ReverseValues = z.output<typeof reverseSchema>;

export type ReverseTarget = { id: string; competence: string; baseNumber: number };

function ReverseForm({
  target,
  onRefresh,
  onDone,
  onCancel,
}: {
  target: ReverseTarget;
  onRefresh: () => Promise<unknown>;
  onDone: () => void;
  onCancel: () => void;
}) {
  const reverse = useReverseRun();
  const [conflict, setConflict] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const form = useForm<ReverseInput, unknown, ReverseValues>({
    resolver: zodResolver(reverseSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });
  const month = formatCompetence(target.competence);

  const onSubmit = async (values: ReverseValues) => {
    setConflict(null);
    try {
      await reverse.mutateAsync({ id: target.id, body: { base_number: target.baseNumber, reason: values.reason } });
    } catch (error) {
      if (isConflict(error) || (isApiError(error) && error.code === "run_void")) setConflict(errorMessage(error));
      throw error;
    }
    notify.success(REVERSE_RUN_TEXTS.done(month));
    onDone();
  };

  const refresh = async () => {
    setRefreshing(true);
    await onRefresh();
    setRefreshing(false);
    onCancel();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? <ConflictAlert
          message={conflict}
          onRefresh={() => void refresh()}
          refreshing={refreshing}
          actionLabel={RELOAD_RUN_LABEL}
        /> : null}
      <FormField
        control={form.control}
        name="reason"
        label={REVERSE_RUN_TEXTS.reason}
        description={REVERSE_RUN_TEXTS.reasonHelp}
        render={({ field, controlProps }) => <Textarea {...controlProps} {...field} maxLength={REASON_MAX} rows={3} />}
      />
      <AlertDialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {REVERSE_RUN_TEXTS.back}
        </Button>
        <SubmitButton variant="destructive" pendingLabel={REVERSE_RUN_TEXTS.pending}>
          {REVERSE_RUN_TEXTS.confirm}
        </SubmitButton>
      </AlertDialogFooter>
    </Form>
  );
}

export function ReverseRunDialog({
  target,
  onOpenChange,
  onRefresh,
}: {
  target: ReverseTarget | null;
  onOpenChange: (open: boolean) => void;
  onRefresh: () => Promise<unknown>;
}) {
  const returnFocus = useReturnFocus();
  return (
    <AlertDialog open={target !== null} onOpenChange={onOpenChange}>
      <AlertDialogContent onOpenAutoFocus={returnFocus.onOpenAutoFocus} onCloseAutoFocus={returnFocus.onCloseAutoFocus}>
        <AlertDialogHeader>
          <AlertDialogTitle>{REVERSE_RUN_TEXTS.title(target ? formatCompetence(target.competence) : "")}</AlertDialogTitle>
          <AlertDialogDescription className="max-w-prose">{REVERSE_RUN_TEXTS.body}</AlertDialogDescription>
        </AlertDialogHeader>
        {target ? (
          <ReverseForm
            target={target}
            onRefresh={onRefresh}
            onDone={() => onOpenChange(false)}
            onCancel={() => onOpenChange(false)}
          />
        ) : null}
      </AlertDialogContent>
    </AlertDialog>
  );
}
