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

export const WAIVER_DIALOG_TEXTS = {
  title: "Mudar a isenção da taxa de retirada",
  waives: "Isenta taxa de retirada",
  until: "Isenta até",
  help: "A isenção pode valer até 1 ano depois do fim do período. Ela não depende de o contrato estar aberto.",
  forward: "Vale só para as retiradas registradas daqui em diante. As retiradas que já existem não mudam.",
  submit: "Salvar",
  pending: "Salvando…",
  changed: "Isenção da taxa alterada.",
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

type WaiverInput = { waives: boolean; until: string };
type WaiverValues = { waives: boolean; until: string | null };

function waiverSchema(contract: Target) {
  return z.object({ waives: z.boolean(), until: z.string() }).transform((values, context): WaiverValues => {
    if (!values.waives) return { waives: false, until: null };
    const until = values.until.trim();
    const message =
      until === ""
        ? SERVICE_FORM_MESSAGES.waiverUntil
        : !isCalendarDate(until)
          ? DATE_MESSAGES.invalid
          : until < contract.delivery_from
            ? SERVICE_FORM_MESSAGES.waiverBefore
            : until > waiverLimit(contract.delivery_until)
              ? SERVICE_FORM_MESSAGES.waiverLimit
              : null;
    if (message) {
      context.addIssue({ code: "custom", message, path: ["until"], input: values.until });
      return z.NEVER;
    }
    return { waives: true, until };
  });
}

const WAIVER_ERRORS: ApiErrorOptions<WaiverInput> = {
  codes: { conflict: "none", not_found: "none" },
  fields: { waives_withdrawal_fee_until: "until", waives_withdrawal_fee: "waives" },
};

function WaiverForm({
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
  const initial: WaiverInput = {
    waives: contract.waives_withdrawal_fee,
    until: contract.waives_withdrawal_fee_until ?? "",
  };
  const form = useForm<WaiverInput, unknown, WaiverValues>({
    resolver: zodResolver(waiverSchema(contract)),
    mode: "onTouched",
    defaultValues: initial,
  });
  const values = useWatch({ control: form.control });
  const changed = values.waives !== initial.waives || (values.waives === true && values.until !== initial.until);

  const onSubmit = async (valid: WaiverValues) => {
    setConflict(false);
    try {
      await update.mutateAsync({
        version: contract.version,
        waives_withdrawal_fee: valid.waives,
        waives_withdrawal_fee_until: valid.until,
      });
    } catch (error) {
      if (isNotFound(error)) {
        onGone();
        return;
      }
      if (isApiError(error) && error.code === "conflict") setConflict(true);
      throw error;
    }
    notify.success(WAIVER_DIALOG_TEXTS.changed);
    onClose();
  };

  const helpId = "isencao-consequencia";
  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={WAIVER_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? (
        <RefreshAlert
          message={SERVICE_DIALOG_TEXTS.conflict}
          onRefresh={() => {
            setConflict(false);
            onRefresh();
          }}
        />
      ) : null}
      <div className="flex flex-col gap-2">
        <label className="flex min-h-11 items-center gap-3 text-sm font-medium">
          <Checkbox
            checked={values.waives ?? false}
            aria-describedby={helpId}
            onCheckedChange={(checked) => {
              const on = checked === true;
              form.setValue("waives", on, { shouldDirty: true });
              if (on && form.getValues("until") === "") form.setValue("until", contract.delivery_until);
              if (!on) {
                form.setValue("until", "");
                form.clearErrors("until");
              }
            }}
          />
          {WAIVER_DIALOG_TEXTS.waives}
        </label>
        <p id={helpId} className="text-sm text-muted-foreground">
          {waiverConsequence(
            contract.product_name,
            contract.delivery_from,
            values.waives && isCalendarDate(values.until ?? "") ? (values.until ?? null) : null,
          )}
        </p>
      </div>
      {values.waives ? (
        <FormField
          control={form.control}
          name="until"
          label={WAIVER_DIALOG_TEXTS.until}
          description={WAIVER_DIALOG_TEXTS.help}
          render={({ field, controlProps }) => (
            <DateInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              max={waiverLimit(contract.delivery_until)}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
      ) : null}
      <p className="text-sm text-muted-foreground">{WAIVER_DIALOG_TEXTS.forward}</p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={WAIVER_DIALOG_TEXTS.pending} disabled={!changed} className="max-sm:h-11">
          {WAIVER_DIALOG_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function ServiceWaiverDialog({ open, onOpenChange, contract, onGone, onRefresh, onCloseAutoFocus }: DialogProps) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const opening = useOpening(open);
  return (
    <Dialog open={open && contract !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        {contract ? (
          <>
            <DialogHeader>
              <DialogTitle>{WAIVER_DIALOG_TEXTS.title}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{fullName(contract)}</DialogDescription>
            </DialogHeader>
            <WaiverForm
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
