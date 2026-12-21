"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { FileInput } from "@/components/shared/file-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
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
import { useIsOwner } from "@/lib/account/active-company-context";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { LONG_TOAST_DURATION, notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useUploadStatement } from "../api/period-close";
import type { StatementUploadResult } from "../api/types";
import { PERIOD_CLOSED, periodLockOf, type PeriodLock } from "../lib/errors";
import { DIALOG_TEXTS, RECONCILIATION_TEXTS } from "../lib/texts";
import {
  STATEMENT_ACCEPT,
  STATEMENT_FILE_MESSAGES,
  STATEMENT_MAX_BYTES,
  statementUploadSchema,
  type StatementUploadInput,
  type StatementUploadValues,
} from "../schemas/period-close-schemas";
import { DialogAlert, dialogMessage } from "./dialog-parts";
import { PeriodLockNotice } from "./period-lock-notice";


const HANDLED_HERE = [
  "statement_wrong_account",
  "statement_incomplete_period",
  "statement_invalid",
  "statement_not_expected",
  "period_not_ended",
  PERIOD_CLOSED,
  "conflict",
  "forbidden",
  "not_found",
  "bad_request",
  "network",
];

const API_ERRORS: ApiErrorOptions<StatementUploadInput> = {
  codes: Object.fromEntries(HANDLED_HERE.map((code) => [code, "none" as const])),
  fallback: "none",
};

const EMPTY: StatementUploadInput = { file: null };

type Refusal = { kind: "lock"; lock: PeriodLock } | { kind: "message"; message: string };

function LockRefusal({
  lock,
  month,
  accountName,
  canReopen,
}: {
  lock: PeriodLock;
  month: string;
  accountName: string;
  canReopen: boolean;
}) {
  if (lock.scope === "intercompany") return <DialogAlert message={lock.message} />;
  return (
    <PeriodLockNotice
      scope={lock.scope ?? "account"}
      month={lock.month ?? month}
      accountName={accountName}
      canReopen={canReopen}
      tone="destructive"
    />
  );
}

export function uploadToast(result: StatementUploadResult, withCounts: boolean): string {
  if (result.data && !withCounts) return result.replaced ? DIALOG_TEXTS.replaced : DIALOG_TEXTS.sent;
  const parts = [DIALOG_TEXTS.countsToast(result.replaced, result.lines_read, result.auto_matched)];
  if (result.dropped_matches.length > 0) parts.push(DIALOG_TEXTS.droppedCount(result.dropped_matches.length));
  if (result.duplicates > 0) parts.push(RECONCILIATION_TEXTS.duplicates(result.duplicates));
  return parts.join(" ");
}

export type StatementUploadDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  accountId: string;
  accountName: string;
  month: string;
  replacing: boolean;
  countsInToast?: boolean;
  onUploaded: (result: StatementUploadResult) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function StatementUploadDialog({
  open,
  onOpenChange,
  accountId,
  accountName,
  month,
  replacing,
  countsInToast = false,
  onUploaded,
  onCloseAutoFocus,
}: StatementUploadDialogProps) {
  const upload = useUploadStatement();
  const isOwner = useIsOwner();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const form = useForm<StatementUploadInput, unknown, StatementUploadValues>({
    resolver: zodResolver(statementUploadSchema),
    mode: "onTouched",
    defaultValues: EMPTY,
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setRefusal(null);
      form.reset(EMPTY);
    }
  }

  const pending = upload.isPending;

  const onSubmit = async ({ file }: StatementUploadValues) => {
    setRefusal(null);
    let result: StatementUploadResult;
    try {
      result = await upload.mutateAsync({ accountId, month, file });
    } catch (error) {
      if (isHandledByTheShell(error)) throw error;
      if (isApiError(error) && error.code === "invalid" && error.field === "file") throw error;
      const lock = periodLockOf(error);
      if (lock) setRefusal({ kind: "lock", lock });
      else setRefusal({ kind: "message", message: dialogMessage(error) });
      throw error;
    }
    const withCounts = countsInToast || result.data === null;
    if (withCounts) notify.success(uploadToast(result, true), { duration: LONG_TOAST_DURATION });
    else notify.success(uploadToast(result, false));
    onOpenChange(false);
    onUploaded(result);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-lg"
        showCloseButton={!pending}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("file");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>{DIALOG_TEXTS.uploadTitle}</DialogTitle>
          <DialogDescription>{DIALOG_TEXTS.uploadDescription(accountName, month)}</DialogDescription>
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {refusal?.kind === "lock" ? (
            <LockRefusal lock={refusal.lock} month={month} accountName={accountName} canReopen={isOwner} />
          ) : null}
          {refusal?.kind === "message" ? <DialogAlert message={refusal.message} /> : null}
          <FormField
            control={form.control}
            name="file"
            label={DIALOG_TEXTS.file}
            description={DIALOG_TEXTS.fileHelp}
            render={({ field, controlProps }) => (
              <FileInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                accept={STATEMENT_ACCEPT}
                maxBytes={STATEMENT_MAX_BYTES}
                messages={STATEMENT_FILE_MESSAGES}
              />
            )}
          />
          {replacing ? (
            <Alert variant="info">
              <Info aria-hidden="true" />
              <AlertDescription>{DIALOG_TEXTS.replaceNotice}</AlertDescription>
            </Alert>
          ) : null}
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
              className="max-sm:h-11"
            >
              {DIALOG_TEXTS.cancel}
            </Button>
            <SubmitButton pendingLabel={DIALOG_TEXTS.sending} className="max-sm:h-11">
              {replacing ? DIALOG_TEXTS.replace : DIALOG_TEXTS.send}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
