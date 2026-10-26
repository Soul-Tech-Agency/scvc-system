"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useState, type FormEvent } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useUpdateContract, type Contract } from "../api/contracts";
import { contractKeys } from "../api/keys";
import { NO_NUMBER_TEXT, contractTitle } from "../lib/contracts";
import { isNotFound } from "../lib/page-errors";
import { NUMBER_MAX_LENGTH, contractNumberIssue } from "../schemas/contract-schema";
import { RefreshAlert } from "./detail-parts";

export const CONTRACT_NUMBER_TEXTS = {
  change: "Mudar o número do contrato",
  give: "Dar um número ao contrato",
  label: "Número do contrato",
  helpWithNumber: "Pode ser o número do comprador. Não pode ficar em branco depois de definido.",
  helpWithout: "Digite o número que ele tem no papel.",
  submit: "Salvar número",
  pending: "Salvando…",
  changed: "Número do contrato alterado.",
  given: "Número do contrato definido.",
};

type NumberTarget = Pick<Contract, "id" | "kind" | "number" | "partner_name" | "harvest_name">;

export function contractNumberDescription(contract: NumberTarget): string {
  const base = [contractTitle(contract), contract.harvest_name].filter(Boolean).join(" · ");
  return contract.number ? base : `${base}: ${NO_NUMBER_TEXT}`;
}

type NumberInput = { number: string };
type NumberValues = { number: string };

const numberSchema = z.object({ number: z.string() }).transform((values, context): NumberValues => {
  const issue = contractNumberIssue(values.number, { required: true });
  if (issue) {
    context.addIssue({ code: "custom", message: issue, path: ["number"], input: values.number });
    return z.NEVER;
  }
  return { number: values.number.trim() };
});

const API_ERRORS: ApiErrorOptions<NumberInput> = {
  codes: { contract_number_in_use: "number", conflict: "none", not_found: "none" },
  fields: { number: "number" },
};

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function NumberForm({
  contract,
  onDone,
  onCancel,
  onGone,
}: {
  contract: NumberTarget;
  onDone: () => void;
  onCancel: () => void;
  onGone: () => void;
}) {
  const queryClient = useQueryClient();
  const update = useUpdateContract(contract.id);
  const [conflict, setConflict] = useState<string | null>(null);
  const form = useForm<NumberInput, unknown, NumberValues>({
    resolver: zodResolver(numberSchema),
    mode: "onTouched",
    defaultValues: { number: contract.number ?? "" },
  });

  useEffect(() => {
    form.setFocus("number", { shouldSelect: true });
  }, [form]);

  const onSubmit = async ({ number }: NumberValues) => {
    setConflict(null);
    if (number === contract.number) {
      onCancel();
      return;
    }
    try {
      await update.mutateAsync({ number });
    } catch (error) {
      if (isNotFound(error)) {
        onGone();
        return;
      }
      if (isApiError(error) && error.code === "conflict") setConflict(error.message);
      throw error;
    }
    notify.success(contract.number ? CONTRACT_NUMBER_TEXTS.changed : CONTRACT_NUMBER_TEXTS.given);
    onDone();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? (
        <RefreshAlert
          message={conflict}
          onRefresh={() => {
            setConflict(null);
            void queryClient.invalidateQueries({ queryKey: contractKeys.detail(contract.id) });
          }}
        />
      ) : null}
      <FormField
        control={form.control}
        name="number"
        label={CONTRACT_NUMBER_TEXTS.label}
        description={contract.number ? CONTRACT_NUMBER_TEXTS.helpWithNumber : CONTRACT_NUMBER_TEXTS.helpWithout}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            maxLength={NUMBER_MAX_LENGTH}
            autoComplete="off"
            className="tabular-nums max-sm:h-11"
          />
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={CONTRACT_NUMBER_TEXTS.pending} className="max-sm:h-11">
          {CONTRACT_NUMBER_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function ContractNumberDialog({
  open,
  onOpenChange,
  contract,
  onGone,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: NumberTarget | null;
  onGone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpening((count) => count + 1);
  }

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
              <DialogTitle>{contract.number ? CONTRACT_NUMBER_TEXTS.change : CONTRACT_NUMBER_TEXTS.give}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{contractNumberDescription(contract)}</DialogDescription>
            </DialogHeader>
            <NumberForm
              key={`${contract.id}-${opening}`}
              contract={contract}
              onDone={() => onOpenChange(false)}
              onCancel={() => onOpenChange(false)}
              onGone={() => {
                onOpenChange(false);
                onGone();
              }}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
