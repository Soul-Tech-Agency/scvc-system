"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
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
import { useCompanyWhileOpen } from "@/lib/active-company";
import { LOST_ANSWER_MESSAGE, isLostAnswer } from "@/lib/api/register-key";
import { errorMessage, isApiError, isHandledByTheShell, NETWORK_ERROR_CODE } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { refreshAfterNotCharged, refreshAfterPair, useReverseNotCharged, type NotChargedEntry } from "../api/not-charged";
import type { PaymentLoad } from "../api/titles";
import { NOT_CHARGED_REVERSE_TEXTS, NOT_CHARGED_TEXTS, OTHER_COMPANY, reverseKindOf } from "../lib/not-charged-texts";
import { shortText } from "../lib/text-limits";
import {
  reverseNotChargedSchema,
  type ReverseNotChargedFormInput,
  type ReverseNotChargedFormValues,
} from "../schemas/not-charged-schema";
import { NotChargedReasonField } from "./not-charged-reason-field";
import { usePaymentLoad } from "./payment-load";

export type ReverseNotChargedTarget = {
  entry: NotChargedEntry;
  titleId: string;
  description: string;
  company: string | null;
  version: number;
  loads?: readonly PaymentLoad[];
};

type Problem = { message: string; action: "close" | "refresh" | null };

function ReverseForm({
  target,
  onClose,
  onDone,
  reverse,
}: {
  target: ReverseNotChargedTarget;
  onClose: () => void;
  onDone?: () => void;
  reverse: ReturnType<typeof useReverseNotCharged>;
}) {
  const queryClient = useQueryClient();
  const texts = NOT_CHARGED_REVERSE_TEXTS[reverseKindOf(target.entry.purpose)];
  const pairId = target.entry.intercompany_settlement_id;
  const refresh = pairId ? refreshAfterPair : refreshAfterNotCharged;
  const formId = useId();
  const load = usePaymentLoad(target.loads);
  const [problem, setProblem] = useState<Problem | null>(null);
  const refreshButton = useRef<HTMLButtonElement>(null);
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
  }, [problem]);

  const fail = (error: unknown) => {
    if (!isApiError(error)) {
      notify.error(errorMessage(error));
      return;
    }
    if (isHandledByTheShell(error)) return;
    if (pairId && isLostAnswer(error)) {
      setProblem({ message: LOST_ANSWER_MESSAGE, action: null });
      return;
    }
    if (error.status === 404) {
      notify.error(texts.alreadyReversed);
      void refresh(queryClient);
      onClose();
      return;
    }
    if (error.code === "invalid" && error.field === "reason") {
      form.setError("reason", { type: "api", message: error.message }, { shouldFocus: true });
      return;
    }
    if (error.code === "conflict") {
      setProblem({ message: NOT_CHARGED_TEXTS.conflict, action: "refresh" });
      return;
    }
    if (error.code === "offset_is_intercompany") {
      setProblem({ message: NOT_CHARGED_TEXTS.reverseIntercompany, action: "close" });
      return;
    }
    if (error.code === "intercompany_payment_side_purged" || error.code === "intercompany_settlement_side_purged") {
      setProblem({ message: error.message, action: "close" });
      return;
    }
    if (error.status === 403) {
      setProblem({ message: texts.forbidden, action: "close" });
      return;
    }
    if (error.code === NETWORK_ERROR_CODE) {
      setProblem({ message: NOT_CHARGED_TEXTS.network, action: null });
      return;
    }
    notify.error(error.message);
  };

  const submit = async (values: ReverseNotChargedFormValues) => {
    setProblem(null);
    try {
      await reverse.mutateAsync({
        offsetId: target.entry.offset_id,
        pairId,
        reason: values.reason,
        version: target.version,
        ...load.body,
      });
    } catch (error) {
      fail(error);
      return;
    }
    notify.success(texts.done);
    onDone?.();
    onClose();
  };

  return (
    <>
      {problem ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{problem.message}</p>
            {problem.action === "refresh" ? (
              <Button
                ref={refreshButton}
                type="button"
                variant="outline"
                size="sm"
                className="max-sm:h-11"
                onClick={() => {
                  void refresh(queryClient);
                  onClose();
                }}
              >
                {NOT_CHARGED_TEXTS.refresh}
              </Button>
            ) : null}
          </AlertDescription>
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
          {load.field}
          <NotChargedReasonField
            control={form.control}
            name="reason"
            label={NOT_CHARGED_TEXTS.reverseReason}
            helper={NOT_CHARGED_TEXTS.reverseHelper}
            value={reason}
            touched={Boolean(touchedFields.reason)}
          />
        </fieldset>
      </form>
      <DialogFooter className="max-sm:flex-col-reverse max-sm:gap-2">
        {problem?.action === "close" ? (
          <Button type="button" variant="outline" className="max-sm:w-full" onClick={onClose}>
            {NOT_CHARGED_TEXTS.close}
          </Button>
        ) : (
          <>
            <Button
              type="button"
              variant="outline"
              disabled={reverse.isPending}
              className="max-sm:w-full"
              onClick={onClose}
            >
              {CANCEL_LABEL}
            </Button>
            <PendingButton
              type="submit"
              form={formId}
              variant="destructive"
              pending={reverse.isPending}
              disabled={load.missing}
              pendingLabel={NOT_CHARGED_TEXTS.reversing}
              className="max-sm:w-full"
            >
              {texts.confirm}
            </PendingButton>
          </>
        )}
      </DialogFooter>
    </>
  );
}

export function ReverseNotChargedDialog({
  target,
  companyId,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: {
  target: ReverseNotChargedTarget | null;
  companyId?: string;
  onOpenChange: (open: boolean) => void;
  onDone?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const openCompanyId = useCompanyWhileOpen(target !== null);
  const reverse = useReverseNotCharged(companyId ?? openCompanyId ?? undefined);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const busy = reverse.isPending;
  const texts = NOT_CHARGED_REVERSE_TEXTS[reverseKindOf(target?.entry.purpose ?? "")];
  return (
    <Dialog
      open={target !== null}
      onOpenChange={(next) => {
        if (busy && !next) return;
        onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-md"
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
          <DialogTitle>{texts.title}</DialogTitle>
          <DialogDescription asChild>
            <div className="flex flex-col gap-2 wrap-anywhere">
              {target ? (
                <>
                  <span>
                    {texts.summary(shortText(target.description), target.entry.settled_on, target.entry.amount)}
                  </span>
                  <span>{texts.effect(target.entry.amount, target.company ?? OTHER_COMPANY)}</span>
                  {target.entry.commission_reversed ? <span>{NOT_CHARGED_TEXTS.commissionStays}</span> : null}
                </>
              ) : null}
            </div>
          </DialogDescription>
        </DialogHeader>
        {target ? (
          <ReverseForm
            key={target.entry.offset_id}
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
