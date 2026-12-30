"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useState, type FormEvent } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PercentInput } from "@/components/shared/percent-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { isInvalidNumber, type PercentFieldValue } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useSetContractTolerancePercent, type Contract } from "../api/contracts";
import { contractTitle } from "../lib/contracts";

export const TOLERANCE_PERCENT_TEXTS = {
  title: "Tolerância em percentual",
  label: "Percentual tolerado",
  help: "Até este percentual do contrato, a falta não gera aviso. Deixe em branco para avisar qualquer falta.",
  submit: "Salvar",
  pending: "Salvando…",
  saved: "Tolerância do contrato salva.",
};

type Input = { percent: PercentFieldValue };
type Values = { percent: string | null };

const schema = z.object({ percent: z.custom<PercentFieldValue>() }).transform(({ percent }, context): Values => {
  if (isInvalidNumber(percent)) {
    context.addIssue({ code: "custom", message: percent.invalid, path: ["percent"], input: percent });
    return z.NEVER;
  }
  return { percent };
});

const API_ERRORS: ApiErrorOptions<Input> = { fields: { percent: "percent" } };

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function ToleranceForm({ contract, onDone }: { contract: Contract; onDone: () => void }) {
  const save = useSetContractTolerancePercent();
  const form = useForm<Input, unknown, Values>({
    resolver: zodResolver(schema),
    defaultValues: { percent: contract.tolerance_percent ?? null },
  });
  const onSubmit = async ({ percent }: Values) => {
    await save.mutateAsync({ id: contract.id, percent });
    notify.success(TOLERANCE_PERCENT_TEXTS.saved);
    onDone();
  };
  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="percent"
        label={TOLERANCE_PERCENT_TEXTS.label}
        description={TOLERANCE_PERCENT_TEXTS.help}
        optional
        render={({ field, controlProps }) => (
          <PercentInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
          />
        )}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onDone}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={TOLERANCE_PERCENT_TEXTS.pending}>{TOLERANCE_PERCENT_TEXTS.submit}</SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function ContractToleranceDialog({
  open,
  onOpenChange,
  contract,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: Contract | null;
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
              <DialogTitle>{TOLERANCE_PERCENT_TEXTS.title}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{contractTitle(contract)}</DialogDescription>
            </DialogHeader>
            <ToleranceForm key={`${contract.id}-${opening}`} contract={contract} onDone={() => onOpenChange(false)} />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
