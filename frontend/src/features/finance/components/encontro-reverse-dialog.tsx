"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info } from "lucide-react";
import { useEffect, useId, useRef, useState } from "react";
import { useForm, useFormState, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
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
import { errorMessage, isApiError, isHandledByTheShell, NETWORK_ERROR_CODE } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { refreshAfterEncontro, useReverseEncontro } from "../api/encontros";
import { ENCONTRO_DIALOG_TEXTS, ENCONTRO_REVERSE_TEXTS as TEXTS, monthOfDate } from "../lib/encontro-texts";
import {
  reverseNotChargedSchema,
  type ReverseNotChargedFormInput,
  type ReverseNotChargedFormValues,
} from "../schemas/not-charged-schema";
import { NotChargedReasonField } from "./not-charged-reason-field";

export type EncontroReverseTarget = {
  offsetId: string;
  titleId: string;
  version: number;
  payableDescription: string;
  receivableDescription: string;
  settledOn: string;
  amount: number;
  partnerPurged: boolean;
};

type Problem = { message: string; detail?: string; action: "close" | "refresh" | null; focus?: boolean };

function ReverseForm({
  target,
  reverse,
  onClose,
  onDone,
}: {
  target: EncontroReverseTarget;
  reverse: ReturnType<typeof useReverseEncontro>;
  onClose: () => void;
  onDone?: () => void;
}) {
  const queryClient = useQueryClient();
  const formId = useId();
  const [problem, setProblem] = useState<Problem | null>(null);
  const refreshButton = useRef<HTMLButtonElement>(null);
  const alertRef = useRef<HTMLDivElement>(null);
  const form = useForm<ReverseNotChargedFormInput, unknown, ReverseNotChargedFormValues>({
    resolver: zodResolver(reverseNotChargedSchema),
    mode: "onSubmit",
    reValidateMode: "onChange",
    defaultValues: { reason: "" },
  });
  const reason = useWatch({ control: form.control, name: "reason" });
  const { touchedFields } = useFormState({ control: form.control, name: "reason" });

  useEffect(() => {
    if (problem?.action === "refresh") refreshButton.current?.focus();
    else if (problem?.focus) alertRef.current?.focus();
  }, [problem]);

  const fail = (error: unknown) => {
    if (!isApiError(error)) {
      notify.error(errorMessage(error));
      return;
    }
    if (isHandledByTheShell(error)) return;
    if (error.status === 404) {
      notify.error(TEXTS.alreadyReversed);
      void refreshAfterEncontro(queryClient);
      onClose();
      return;
    }
    if (error.code === "invalid" && error.field === "reason") {
      form.setError("reason", { type: "api", message: error.message }, { shouldFocus: true });
      return;
    }
    if (error.code === "period_closed") {
      setProblem({ message: error.message, detail: TEXTS.periodClosed(monthOfDate(target.settledOn)), action: null, focus: true });
      return;
    }
    if (error.code === "conflict") {
      setProblem({ message: TEXTS.conflict, action: "refresh" });
      return;
    }
    if (error.code === "offset_is_shareholder_ledger" || error.code === "offset_is_intercompany") {
      setProblem({ message: error.message, action: "close" });
      return;
    }
    if (error.status === 403) {
      setProblem({ message: TEXTS.forbidden, action: "close" });
      return;
    }
    if (error.code === NETWORK_ERROR_CODE) {
      setProblem({ message: ENCONTRO_DIALOG_TEXTS.network, action: null });
      return;
    }
    notify.error(error.message);
  };

  const submit = async (values: ReverseNotChargedFormValues) => {
    setProblem(null);
    try {
      await reverse.mutateAsync({
        offsetId: target.offsetId,
        reason: values.reason,
        title_id: target.titleId,
        version: target.version,
      });
    } catch (error) {
      fail(error);
      return;
    }
    notify.success(TEXTS.done);
    onDone?.();
    onClose();
  };

  return (
    <>
      {problem ? (
        <Alert ref={alertRef} tabIndex={-1} variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{problem.message}</p>
            {problem.detail ? <p>{problem.detail}</p> : null}
            {problem.action === "refresh" ? (
              <Button
                ref={refreshButton}
                type="button"
                variant="outline"
                size="sm"
                className="max-sm:h-11"
                onClick={() => {
                  void refreshAfterEncontro(queryClient);
                  onClose();
                }}
              >
                {ENCONTRO_DIALOG_TEXTS.refresh}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {target.partnerPurged ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{TEXTS.purged}</AlertDescription>
        </Alert>
      ) : null}
      <form
        id={formId}
        noValidate
        onSubmit={(event) => {
          event.stopPropagation();
          void form.handleSubmit(submit)(event);
        }}
      >
        <fieldset disabled={reverse.isPending} className="flex min-w-0 flex-col gap-4">
          <NotChargedReasonField
            control={form.control}
            name="reason"
            label={TEXTS.reason}
            helper={TEXTS.helper}
            value={reason}
            touched={Boolean(touchedFields.reason)}
          />
        </fieldset>
      </form>
      <DialogFooter className="max-sm:flex-col-reverse max-sm:gap-2">
        {problem?.action === "close" ? (
          <Button type="button" variant="outline" className="max-sm:h-11 max-sm:w-full" onClick={onClose}>
            {ENCONTRO_DIALOG_TEXTS.close}
          </Button>
        ) : (
          <>
            <Button
              type="button"
              variant="outline"
              disabled={reverse.isPending}
              className="max-sm:h-11 max-sm:w-full"
              onClick={onClose}
            >
              {CANCEL_LABEL}
            </Button>
            <PendingButton
              type="submit"
              form={formId}
              variant="destructive"
              pending={reverse.isPending}
              pendingLabel={TEXTS.reversing}
              className="max-sm:h-11 max-sm:w-full"
            >
              {TEXTS.reverse}
            </PendingButton>
          </>
        )}
      </DialogFooter>
    </>
  );
}

export function EncontroReverseDialog({
  target,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  target: EncontroReverseTarget | null;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const reverse = useReverseEncontro();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const busy = reverse.isPending;
  return (
    <Dialog
      open={target !== null}
      onOpenChange={(next) => {
        if (busy && !next) return;
        onOpenChange(next);
      }}
    >
      <DialogContent
        className="max-sm:max-w-[calc(100%-2rem)] sm:max-w-md"
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          const field = (event.currentTarget as HTMLElement | null)?.querySelector<HTMLElement>("textarea");
          if (!field) return;
          event.preventDefault();
          field.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (busy) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (busy) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>{TEXTS.title}</DialogTitle>
          <DialogDescription asChild>
            <div className="flex flex-col gap-2 wrap-anywhere">
              {target ? (
                <>
                  <span>{TEXTS.pair(target.payableDescription, target.receivableDescription)}</span>
                  <span className="tabular-nums">{TEXTS.summary(target.settledOn, target.amount)}</span>
                  <span>{TEXTS.body(target.amount)}</span>
                </>
              ) : null}
            </div>
          </DialogDescription>
        </DialogHeader>
        {target ? (
          <ReverseForm
            key={target.offsetId}
            target={target}
            reverse={reverse}
            onDone={onDone}
            onClose={() => onOpenChange(false)}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
