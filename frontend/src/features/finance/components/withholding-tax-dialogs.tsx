"use client";

import { CircleAlert } from "lucide-react";
import { useId, useRef, useState } from "react";
import { flushSync } from "react-dom";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useRemoveWithholdingTax, useUpdateWithholdingTax } from "../api/withholdings";
import { isNotFound } from "../lib/page-errors";
import { WITHHOLDING_MESSAGES, WITHHOLDING_REASON_TEXTS, withholdingReasonIssue } from "../lib/withholdings";

export const WITHHOLDING_TAX_DIALOG_TEXTS = {
  deactivateTitle: (name: string) => `Desativar o imposto ${name}?`,
  deactivateText: "Ele deixa de ser retido nas compras novas. As compras que já retiveram o imposto continuam como estão.",
  deactivate: "Desativar",
  deactivating: "Desativando…",
  deactivated: "Imposto desativado.",
  activateTitle: (name: string) => `Ativar o imposto ${name}?`,
  activateText: "Ele volta a ser retido nas compras novas, como o padrão dele e o de cada produtor mandam.",
  activate: "Ativar",
  activating: "Ativando…",
  activated: "Imposto ativado.",
  removeTitle: (name: string) => `Remover o imposto ${name}?`,
  removeText:
    "Ele sai do cadastro, e o padrão de cada produtor para este imposto também. Só é possível se nenhuma compra reteve o imposto. Esta ação não pode ser desfeita.",
  removeReason: "Motivo",
  removeReasonHelp: "Pelo menos 10 caracteres. Fica guardado no histórico.",
  remove: "Remover",
  removing: "Removendo…",
  removed: "Imposto removido.",
  deactivateInstead: "Desativar em vez de remover",
  askToDeactivate: "Peça a quem pode editar os impostos para desativá-lo.",
};

const REASON_FIELDS: readonly (string | null)[] = ["reason", "withholding_reason"];

export type TaxTarget = { id: string; name: string; active: boolean };

export function ToggleWithholdingTaxDialog({
  target,
  open,
  onOpenChange,
  onCloseAutoFocus,
}: {
  target: TaxTarget | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const update = useUpdateWithholdingTax();
  const texts = WITHHOLDING_TAX_DIALOG_TEXTS;
  const activating = target ? !target.active : false;
  const name = target?.name ?? "";
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      variant="default"
      title={activating ? texts.activateTitle(name) : texts.deactivateTitle(name)}
      description={activating ? texts.activateText : texts.deactivateText}
      confirmLabel={activating ? texts.activate : texts.deactivate}
      pendingLabel={activating ? texts.activating : texts.deactivating}
      notice={activating ? undefined : <p className="text-sm text-muted-foreground">{WITHHOLDING_REASON_TEXTS.help}</p>}
      reason={
        activating
          ? undefined
          : {
              label: WITHHOLDING_REASON_TEXTS.taxStopped,
              required: WITHHOLDING_MESSAGES.taxStopped,
              field: "withholding_reason",
            }
      }
      onConfirm={async (reason) => {
        if (!target) return;
        await update.mutateAsync({
          id: target.id,
          body: activating ? { active: true } : { active: false, withholding_reason: reason },
        });
        notify.success(activating ? texts.activated : texts.deactivated);
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export function RemoveWithholdingTaxDialog({
  target,
  open,
  onOpenChange,
  onRemoved,
  onGone,
  onCloseAutoFocus,
}: {
  target: TaxTarget | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveWithholdingTax();
  const update = useUpdateWithholdingTax();
  const canUpdate = useCan("withholding_tax:update");
  const texts = WITHHOLDING_TAX_DIALOG_TEXTS;
  const [pending, setPending] = useState<"remove" | "deactivate" | null>(null);
  const [inUse, setInUse] = useState<string | null>(null);
  const reasonId = useId();
  const reasonField = useRef<HTMLInputElement>(null);
  const [reason, setReason] = useState("");
  const [reasonError, setReasonError] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const returnFocus = useReturnFocus(onCloseAutoFocus);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setInUse(null);
      setPending(null);
      setReason("");
      setReasonError(null);
    }
  }

  const deactivable = inUse !== null && target?.active === true;
  const canDeactivate = deactivable && canUpdate;

  const refuseReason = (message: string) => {
    setReasonError(message);
    reasonField.current?.focus();
  };

  const reasonIsMissing = (missing: string): boolean => {
    const issue = withholdingReasonIssue(reason, missing);
    if (issue === null) {
      setReasonError(null);
      return false;
    }
    refuseReason(issue);
    return true;
  };

  const fail = (error: unknown) => {
    if (isApiError(error) && error.code === "withholding_tax_in_use") {
      flushSync(() => setInUse(error.message));
      reasonField.current?.focus();
      return;
    }
    if (isApiError(error) && error.code === "invalid" && REASON_FIELDS.includes(error.field)) {
      refuseReason(error.message);
      return;
    }
    if (isNotFound(error)) {
      onOpenChange(false);
      onGone();
      return;
    }
    if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
  };

  const confirmRemove = async () => {
    if (!target || pending || reasonIsMissing(WITHHOLDING_MESSAGES.taxRemoved)) return;
    setPending("remove");
    try {
      await remove.mutateAsync({ id: target.id, reason: reason.trim() });
    } catch (error) {
      setPending(null);
      fail(error);
      return;
    }
    setPending(null);
    notify.success(texts.removed);
    onOpenChange(false);
    onRemoved();
  };

  const deactivate = async () => {
    if (!target || pending || reasonIsMissing(WITHHOLDING_MESSAGES.taxStopped)) return;
    setPending("deactivate");
    try {
      await update.mutateAsync({ id: target.id, body: { active: false, withholding_reason: reason.trim() } });
    } catch (error) {
      setPending(null);
      fail(error);
      return;
    }
    setPending(null);
    notify.success(texts.deactivated);
    onOpenChange(false);
  };

  return (
    <AlertDialog
      open={open && target !== null}
      onOpenChange={(next) => {
        if (pending) return;
        onOpenChange(next);
      }}
    >
      <AlertDialogContent
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <AlertDialogHeader>
          <AlertDialogTitle>{texts.removeTitle(target?.name ?? "")}</AlertDialogTitle>
          <AlertDialogDescription className="max-w-prose">{texts.removeText}</AlertDialogDescription>
        </AlertDialogHeader>
        {inUse ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>
              <p>{inUse}</p>
              {deactivable && !canUpdate ? <p>{texts.askToDeactivate}</p> : null}
            </AlertDescription>
          </Alert>
        ) : null}
        <Field data-invalid={reasonError !== null || undefined}>
          <FieldLabel htmlFor={reasonId}>
            {canDeactivate ? WITHHOLDING_REASON_TEXTS.taxStopped : texts.removeReason}
          </FieldLabel>
          <Input
            ref={reasonField}
            id={reasonId}
            value={reason}
            autoComplete="off"
            readOnly={pending !== null}
            aria-required
            aria-invalid={reasonError !== null || undefined}
            aria-describedby={reasonError === null ? `${reasonId}-help` : `${reasonId}-help ${reasonId}-error`}
            onChange={(event) => {
              setReason(event.target.value);
              setReasonError(null);
            }}
          />
          <FieldDescription id={`${reasonId}-help`}>
            {canDeactivate ? WITHHOLDING_REASON_TEXTS.help : texts.removeReasonHelp}
          </FieldDescription>
          {reasonError === null ? null : <FieldErrorMessage id={`${reasonId}-error`} message={reasonError} />}
        </Field>
        <AlertDialogFooter>
          <AlertDialogCancel disabled={pending !== null}>{CANCEL_LABEL}</AlertDialogCancel>
          {canDeactivate ? (
            <PendingButton
              type="button"
              variant="outline"
              pending={pending === "deactivate"}
              pendingLabel={texts.deactivating}
              disabled={pending === "remove"}
              onClick={() => void deactivate()}
            >
              {texts.deactivateInstead}
            </PendingButton>
          ) : null}
          <PendingButton
            type="button"
            variant="destructive"
            pending={pending === "remove"}
            pendingLabel={texts.removing}
            disabled={pending === "deactivate"}
            onClick={() => void confirmRemove()}
          >
            {texts.remove}
          </PendingButton>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
