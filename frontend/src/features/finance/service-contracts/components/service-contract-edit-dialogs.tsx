"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { isApiError } from "@/lib/api/api-error";
import { DATE_MESSAGES } from "@/lib/form-schemas";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";

import { RefreshAlert } from "../../components/detail-parts";
import { isNotFound } from "../../lib/page-errors";
import { useUpdateServiceContract } from "../api/service-contracts";
import type { ServiceContract } from "../api/types";
import { fullName, waiverConsequence, waiverLimit } from "../lib/names";
import { SERVICE_FORM_MESSAGES, SERVICE_NUMBER_MAX_LENGTH } from "../schemas/service-contract-schema";
import { SERVICE_DIALOG_TEXTS } from "./service-contract-dialogs";

export const NUMBER_DIALOG_TEXTS = {
  title: "Mudar o número do contrato",
  label: "Número do contrato",
  help: "Pode ser o número do papel. Não pode ficar em branco.",
  submit: "Salvar número",
  pending: "Salvando…",
  changed: "Número do contrato alterado.",
};

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

type Target = ServiceContract;

type DialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: Target | null;
  onGone: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

function useOpening(open: boolean) {
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpening((count) => count + 1);
  }
  return opening;
}

type NumberInput = { number: string };

const numberSchema = z.object({ number: z.string() }).transform((values, context): NumberInput => {
  const number = values.number.trim();
  const message =
    number === ""
      ? SERVICE_FORM_MESSAGES.numberBlank
      : number.length > SERVICE_NUMBER_MAX_LENGTH
        ? SERVICE_FORM_MESSAGES.numberTooLong
        : null;
  if (message) {
    context.addIssue({ code: "custom", message, path: ["number"], input: values.number });
    return z.NEVER;
  }
  return { number };
});

const NUMBER_ERRORS: ApiErrorOptions<NumberInput> = {
  codes: { service_contract_number_in_use: "number", conflict: "none", not_found: "none" },
  fields: { number: "number" },
};

function NumberForm({
  contract,
  onClose,
  onGone,
  onRefresh,
}: {
  contract: Target;
  onClose: () => void;
  onGone: () => void;
  onRefresh: () => void;
}) {
  const update = useUpdateServiceContract(contract.id);
  const [conflict, setConflict] = useState(false);
  const form = useForm<NumberInput, unknown, NumberInput>({
    resolver: zodResolver(numberSchema),
    mode: "onTouched",
    defaultValues: { number: contract.number },
  });

  useEffect(() => {
    form.setFocus("number", { shouldSelect: true });
  }, [form]);

  const onSubmit = async ({ number }: NumberInput) => {
    setConflict(false);
    if (number === contract.number) {
      onClose();
      return;
    }
    try {
      await update.mutateAsync({ version: contract.version, number });
    } catch (error) {
      if (isNotFound(error)) {
        onGone();
        return;
      }
      if (isApiError(error) && error.code === "conflict") setConflict(true);
      throw error;
    }
    notify.success(NUMBER_DIALOG_TEXTS.changed);
    onClose();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={NUMBER_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? (
        <RefreshAlert
          message={SERVICE_DIALOG_TEXTS.conflict}
          onRefresh={() => {
            setConflict(false);
            onRefresh();
          }}
        />
      ) : null}
      <FormField
        control={form.control}
        name="number"
        label={NUMBER_DIALOG_TEXTS.label}
        description={NUMBER_DIALOG_TEXTS.help}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            maxLength={SERVICE_NUMBER_MAX_LENGTH + 10}
            autoComplete="off"
            className="tabular-nums max-sm:h-11"
          />
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={NUMBER_DIALOG_TEXTS.pending} className="max-sm:h-11">
          {NUMBER_DIALOG_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function ServiceNumberDialog({ open, onOpenChange, contract, onGone, onRefresh, onCloseAutoFocus }: DialogProps) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const opening = useOpening(open);
  return (
    <Dialog open={open && contract !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        {contract ? (
          <>
            <DialogHeader>
              <DialogTitle>{NUMBER_DIALOG_TEXTS.title}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{fullName(contract)}</DialogDescription>
            </DialogHeader>
            <NumberForm
              key={`${contract.id}-${opening}`}
              contract={contract}
              onClose={() => onOpenChange(false)}
              onGone={() => {
                onOpenChange(false);
                onGone();
              }}
              onRefresh={() => {
                onOpenChange(false);
                onRefresh();
              }}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
