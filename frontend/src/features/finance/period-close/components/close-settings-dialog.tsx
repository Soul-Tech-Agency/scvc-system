"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Lock } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MonthInput } from "@/components/shared/month-input";
import { RadioField } from "@/components/shared/radio-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useSaveCloseSettings } from "../api/period-close";
import type { CloseAccountKind, CloseSettingsBody, StatementMode } from "../api/types";
import { DIALOG_TEXTS } from "../lib/texts";
import {
  closeSettingsSchema,
  type CloseSettingsInput,
  type CloseSettingsValues,
} from "../schemas/period-close-schemas";
import { DialogAlert, dialogMessage } from "./dialog-parts";

const API_ERRORS: ApiErrorOptions<CloseSettingsInput> = {
  codes: {
    close_settings_locked: "none",
    first_close_month_after_company: "first_close_month",
    conflict: "none",
    forbidden: "none",
    network: "none",
  },
  fallback: "none",
};

function modeOptions(kind: CloseAccountKind, locked: boolean) {
  const bank = kind === "bank";
  return [
    {
      value: "with_statement",
      label: DIALOG_TEXTS.withStatement,
      description: bank ? DIALOG_TEXTS.withStatementHint : `${DIALOG_TEXTS.withStatementHint} ${DIALOG_TEXTS.bankOnly}`,
      disabled: locked || !bank,
    },
    {
      value: "without_statement",
      label: DIALOG_TEXTS.withoutStatement,
      description: DIALOG_TEXTS.withoutStatementHint,
      disabled: locked,
    },
  ];
}

export function changedSettings(
  values: CloseSettingsValues,
  statementMode: StatementMode,
  firstCloseMonth: string | null,
): Omit<CloseSettingsBody, "version"> {
  return {
    ...(values.statement_mode !== statementMode ? { statement_mode: values.statement_mode } : {}),
    ...(values.first_close_month !== undefined && values.first_close_month !== firstCloseMonth
      ? { first_close_month: values.first_close_month }
      : {}),
  };
}

export type CloseSettingsDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  accountId: string;
  accountName: string;
  accountKind: CloseAccountKind;
  version: number;
  statementMode: StatementMode;
  firstCloseMonth: string | null;
  locked: boolean;
  onSaved: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function CloseSettingsDialog({
  open,
  onOpenChange,
  accountId,
  accountName,
  accountKind,
  version,
  statementMode,
  firstCloseMonth,
  locked,
  onSaved,
  onRefresh,
  onCloseAutoFocus,
}: CloseSettingsDialogProps) {
  const save = useSaveCloseSettings();
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [alert, setAlert] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const initial: CloseSettingsInput = { statement_mode: statementMode, first_close_month: firstCloseMonth ?? "" };
  const form = useForm<CloseSettingsInput, unknown, CloseSettingsValues>({
    resolver: zodResolver(closeSettingsSchema),
    mode: "onTouched",
    defaultValues: initial,
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setAlert(null);
      form.reset(initial);
    }
  }

  const pending = save.isPending;

  const onSubmit = async (values: CloseSettingsValues) => {
    setAlert(null);
    const changes = changedSettings(values, statementMode, firstCloseMonth);
    if (Object.keys(changes).length === 0) {
      onOpenChange(false);
      return;
    }
    try {
      await save.mutateAsync({ accountId, ...changes, version });
    } catch (error) {
      if (isHandledByTheShell(error)) throw error;
      const toField =
        isApiError(error) &&
        (error.code === "first_close_month_after_company" ||
          (error.code === "invalid" && (error.field === "first_close_month" || error.field === "statement_mode")));
      if (!toField) setAlert(dialogMessage(error));
      if (isApiError(error) && error.status === 409) onRefresh();
      throw error;
    }
    notify.success(DIALOG_TEXTS.saved);
    onOpenChange(false);
    onSaved();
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
        aria-describedby={undefined}
        showCloseButton={!pending}
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>{DIALOG_TEXTS.settingsTitle(accountName)}</DialogTitle>
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {alert ? <DialogAlert message={alert} /> : null}
          {locked ? (
            <p className="flex items-center gap-1 text-sm text-muted-foreground">
              <Lock aria-hidden="true" className="size-3.5 shrink-0" />
              {DIALOG_TEXTS.settingsLocked}
            </p>
          ) : null}
          <fieldset disabled={locked || pending} className="flex min-w-0 flex-col gap-4">
            <RadioField
              control={form.control}
              name="statement_mode"
              legend={DIALOG_TEXTS.mode}
              options={modeOptions(accountKind, locked)}
            />
            <FormField
              control={form.control}
              name="first_close_month"
              label={DIALOG_TEXTS.firstMonth}
              description={
                <>
                  <span className="block">{DIALOG_TEXTS.firstMonthHint}</span>
                  <span className="block">{DIALOG_TEXTS.firstMonthAfterFixes}</span>
                </>
              }
              render={({ field, controlProps }) => (
                <MonthInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  disabled={locked}
                  className="max-md:h-11"
                />
              )}
            />
          </fieldset>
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
            <SubmitButton
              pendingLabel={DIALOG_TEXTS.saving}
              disabled={locked}
              className="max-sm:h-11"
            >
              {DIALOG_TEXTS.save}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
