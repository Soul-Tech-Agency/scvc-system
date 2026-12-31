"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { CircleAlert, Info } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { QuantityInput } from "@/components/shared/quantity-input";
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
import { isApiError } from "@/lib/api/api-error";
import {
  LOST_ANSWER_CODE,
  REGISTER_KEY_ERRORS,
  isEarlierRecordError,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import { formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";
import { smallerOf, valueOf } from "@/lib/grain-value";

import type { Contract } from "../api/contracts";
import { REGISTER_FIXATION_PATH, useRegisterFixation, type Fixation } from "../api/fixations";
import { contractKeys } from "../api/keys";
import { contractWithPartner, fixationDue, fixationDueText, termsOf } from "../lib/contracts";
import { contractPath } from "../lib/paths";
import { usePoliteText } from "../lib/use-polite-text";
import { QUANTITY_UNITS } from "../schemas/contract-schema";
import { fixationFormSchema, type FixationFormInput, type FixationFormValues } from "../schemas/fixation-schema";
import { RefreshAlert } from "./detail-parts";
import { SackAbbr, leftOfText, sacks } from "./contract-parts";

export const FIXATION_TEXTS = {
  title: "Registrar fixação",
  quantity: "Quantidade fixada",
  price: "Preço por saca (do comprador)",
  per: "por saca",
  date: "Data da fixação",
  useRemaining: "Usar o que falta",
  submit: "Registrar fixação",
  pending: "Registrando…",
  done: "Fixação registrada.",
  leftover: "As próximas entregas usam o que sobrar desta fixação.",
  unknown:
    "As entregas já feitas e ainda sem preço, da mais antiga à mais nova, recebem este preço e viram uma conta a receber.",
  nothingYet:
    "Ainda não há entregas sem preço. A conta a receber nasce quando as próximas entregas usarem esta fixação.",
};

export type FixationContract = Pick<
  Contract,
  | "id"
  | "kind"
  | "number"
  | "partner_name"
  | "product_name"
  | "harvest_name"
  | "quantity"
  | "delivered"
  | "fixed"
  | "unpriced_delivered"
  | "pricing"
  | "payment_modality"
  | "payment_term_days"
  | "payment_due_on"
  | "premium"
>;

const API_ERRORS: ApiErrorOptions<FixationFormInput> = {
  codes: {
    fixation_exceeds_contract: "quantity",
    contract_closed: "none",
    not_found: "none",
    conflict: "none",
    fixation_not_allowed: "none",
    forbidden: "alert",
    network: "alert",
    ...REGISTER_KEY_ERRORS,
  },
  fields: { quantity: "quantity", price_per_sack: "price", fixed_on: "date" },
};

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

type Fixable = { quantity: number | null; delivered: number; fixed: number };

function fixableQuantity(contract: Fixable): number | null {
  return contract.quantity === null ? null : Math.max(contract.quantity, contract.delivered);
}

export function remainingToFix(contract: Fixable): number | null {
  const fixable = fixableQuantity(contract);
  return fixable === null ? null : Math.max(0, fixable - contract.fixed);
}

export function fixationDialogDescription(
  contract: Pick<Contract, "number" | "partner_name" | "harvest_name">,
): string {
  const parts = [contractWithPartner({ kind: "sale", ...contract }), contract.harvest_name];
  return parts.filter(Boolean).join(" · ");
}

export function fixationInfoLines(
  contract: FixationContract,
  quantity: number | null,
  price: number | null,
  fixedOn: string | null,
): string[] {
  if (quantity === null || price === null || quantity <= 0 || price <= 0) return [];
  const lines = [`Valor da fixação: ${formatMoney(valueOf(quantity, price))}.`];
  const unpriced = contract.unpriced_delivered;
  if (unpriced === null) {
    lines.push(FIXATION_TEXTS.unknown);
  } else if (unpriced <= 0) {
    lines.push(FIXATION_TEXTS.nothingYet);
  } else {
    const priced = valueOf(smallerOf(quantity, unpriced), price);
    const terms = termsOf(contract);
    const dueOn = terms && fixedOn ? fixationDue(terms, fixedOn) : null;
    const due = dueOn && isCalendarDate(dueOn.on) ? ` ${fixationDueText(dueOn)}` : "";
    lines.push(`Hoje há ${sacks(unpriced)} entregues sem preço: ${formatMoney(priced)} viram uma conta a receber${due}.`);
  }
  lines.push(FIXATION_TEXTS.leftover);
  return lines;
}

function InfoLine({ lines }: { lines: readonly string[] }) {
  const text = lines.join(" ");
  const polite = usePoliteText(text);
  return (
    <>
      {lines.length > 0 ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription className="text-sm">
            {lines.map((line) => (
              <p key={line}>{line}</p>
            ))}
          </AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

type Blocking = { message: string; refresh: boolean; locks: boolean };

function FixationForm({
  register,
  contract: latest,
  onDone,
  onCancel,
}: {
  register: ReturnType<typeof useRegisterFixation>;
  contract: FixationContract;
  onDone: (fixation: Fixation) => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const { renew: renewKey } = useRegisterKey(REGISTER_FIXATION_PATH, latest.id);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const [kept, setKept] = useState<FixationContract | null>(null);
  const contract = kept ?? latest;
  const [today] = useState(() => todayInBrasilia());
  const remaining = remainingToFix(contract);
  const schema = useMemo(() => fixationFormSchema({ remaining, today }), [remaining, today]);
  const form = useForm<FixationFormInput, unknown, FixationFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { quantity: remaining, unit: "sc", price: null, date: today },
  });
  const values = useWatch({ control: form.control });
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const quantity = typeof values.quantity === "number" ? values.quantity : null;
  const price = typeof values.price === "number" ? values.price : null;
  const date = values.date && isCalendarDate(values.date) ? values.date : null;
  const lines = fixationInfoLines(contract, quantity, price, date);

  useEffect(() => {
    form.setFocus("quantity");
  }, [form]);

  const refresh = async () => {
    setBlocking(null);
    setKept(null);
    await queryClient.invalidateQueries({ queryKey: contractKeys.all });
  };

  const onSubmit = async (valid: FixationFormValues) => {
    setBlocking(null);
    let saved: Awaited<ReturnType<typeof register.mutateAsync>>;
    try {
      saved = await register.mutateAsync({
        answerLost: answerLost.current,
        contract_id: contract.id,
        ...valid,
      });
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error)) {
        if (error.code === LOST_ANSWER_CODE) setKept(contract);
        if (isEarlierRecordError(error.code) || error.code === "fixation_exceeds_contract") setKept(null);
        if (error.code === "contract_closed" || error.status === 404) {
          setBlocking({ message: error.message, refresh: true, locks: true });
        } else if (error.code === "conflict") {
          setBlocking({ message: error.message, refresh: true, locks: false });
        } else if (error.code === "fixation_not_allowed") {
          setBlocking({ message: error.message, refresh: false, locks: true });
        }
      }
      throw error;
    }
    outcome.saved(saved.alreadySaved, FIXATION_TEXTS.done);
    if (!outcome.hasLeft()) onDone(saved.fixation);
  };

  const locked = blocking?.locks === true;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {blocking ? (
        blocking.refresh ? (
          <RefreshAlert message={blocking.message} onRefresh={() => void refresh()} />
        ) : (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>{blocking.message}</AlertDescription>
          </Alert>
        )
      ) : null}
      <EarlierRecordActions
        href={contractPath(contract.id)}
        label="Ver o contrato"
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
        }}
      />
      <FormField
        control={form.control}
        name="quantity"
        label={FIXATION_TEXTS.quantity}
        errorHint={(type) => (type === "fixation_exceeds_contract" ? `Falta fixar ${sacks(remaining)}.` : null)}
        note={
          remaining === null ? undefined : (
            <Button
              type="button"
              variant="link"
              className="h-auto p-0 max-md:min-h-11"
              aria-label={`Usar o que falta fixar: ${sacks(remaining)}`}
              onClick={() => form.setValue("quantity", remaining, { shouldValidate: form.formState.isSubmitted })}
            >
              {FIXATION_TEXTS.useRemaining}
            </Button>
          )
        }
        render={({ field, controlProps }) => (
          <QuantityInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            unit={values.unit ?? "sc"}
            units={QUANTITY_UNITS}
            onUnitChange={(unit) => form.setValue("unit", unit === "kg" ? "kg" : "sc")}
          />
        )}
      />
      <FormField
        control={form.control}
        name="price"
        label={FIXATION_TEXTS.price}
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            suffix={FIXATION_TEXTS.per}
          />
        )}
      />
      <FormField
        control={form.control}
        name="date"
        label={FIXATION_TEXTS.date}
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="sm:max-w-60"
          />
        )}
      />
      <InfoLine lines={lines} />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={FIXATION_TEXTS.pending} disabled={locked}>
          {FIXATION_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export type FixationDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contract: FixationContract | null;
  onRegistered?: (fixation: Fixation) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function FixationDialog({ open, onOpenChange, contract, onRegistered, onCloseAutoFocus }: FixationDialogProps) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const register = useRegisterFixation();
  const [opening, setOpening] = useState(0);
  const [wasOpen, setWasOpen] = useState(open);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setOpening((count) => count + 1);
  }

  const changeOpen = (next: boolean) => {
    if (register.isPending && !next) return;
    onOpenChange(next);
  };

  return (
    <Dialog open={open && contract !== null} onOpenChange={changeOpen}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (register.isPending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (register.isPending) event.preventDefault();
        }}
        onSubmit={stopOuterSubmit}
      >
        {contract ? (
          <>
            <DialogHeader>
              <DialogTitle>{FIXATION_TEXTS.title}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{fixationDialogDescription(contract)}</DialogDescription>
              <p className="text-sm tabular-nums">
                <SackAbbr text={`Falta fixar ${leftOfText(remainingToFix(contract), fixableQuantity(contract))}.`} />
              </p>
            </DialogHeader>
            <FixationForm
              key={`${contract.id}-${opening}`}
              register={register}
              contract={contract}
              onDone={(fixation) => {
                onOpenChange(false);
                onRegistered?.(fixation);
              }}
              onCancel={() => onOpenChange(false)}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
