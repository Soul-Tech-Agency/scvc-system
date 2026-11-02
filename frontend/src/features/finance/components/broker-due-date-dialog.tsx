"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CircleAlert, Info } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { DATE_MESSAGES } from "@/lib/form-schemas";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";

import { useContract, useUpdateContract, type Contract, type ContractBrokerage } from "../api/contracts";
import { rateTerms, rateText } from "../lib/brokerage";
import { contractTitle } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { contractEditPath } from "../lib/paths";
import { usePoliteText } from "../lib/use-polite-text";
import { RefreshAlert } from "./detail-parts";
import { TextLink } from "@/components/shared/text-link";

export const BROKER_DATE_TEXTS = {
  setTitle: "Data de pagamento ao corretor",
  changeTitle: "Mudar a data de pagamento",
  label: "Data de pagamento",
  required: "Informe a data de pagamento.",
  submit: "Salvar data",
  pending: "Salvando…",
  set: "Data de pagamento definida.",
  changed: "Data de pagamento alterada.",
  paid: "A comissão já tem pagamento. Para mudar a data, edite o contrato.",
  edit: "Editar o contrato",
};

function brokerName(brokerage: ContractBrokerage): string {
  return brokerage.broker_name ?? REMOVED_PARTNER_LABEL;
}

export function brokerRateLine(contract: Pick<Contract, "kind">, brokerage: ContractBrokerage): string {
  const terms = rateTerms(brokerage.rate);
  const rate = terms?.kind === "per_sack" ? `${formatMoney(terms.cents)} por saca` : rateText(brokerage.rate, contract.kind);
  return `Corretor: ${brokerName(brokerage)} · ${rate}`;
}

export function brokerDateSentence(brokerage: ContractBrokerage, date: string, canReadCommissions: boolean): string {
  const on = formatCalendarDate(date);
  const name = brokerName(brokerage);
  if (!canReadCommissions) {
    return brokerage.due_on
      ? `A conta a pagar do corretor, se houver, passa a vencer em ${on}.`
      : `Quando houver comissão ganha, ela vira uma conta a pagar a ${name}, com vencimento em ${on}.`;
  }
  if (brokerage.due_on && brokerage.title_id && brokerage.title_amount !== null) {
    return `A conta a pagar de ${formatMoney(brokerage.title_amount)} passa a vencer em ${on}.`;
  }
  const total = brokerage.commissions_total ?? 0;
  if (total <= 0) return `Ainda não há comissão ganha. A conta a pagar nasce com a primeira, com vencimento em ${on}.`;
  if (brokerage.rate.kind === "fixed") {
    return `O valor fixo de ${formatMoney(total)} vira uma conta a pagar a ${name}, com vencimento em ${on}.`;
  }
  return `As comissões ganhas somam ${formatMoney(total)}. Elas viram uma conta a pagar a ${name}, com vencimento em ${on}.`;
}

type DateInputValues = { dueOn: string };
type DateValues = { due_on: string };

const dateSchema = z.object({ dueOn: z.string() }).transform((values, context): DateValues => {
  const dueOn = values.dueOn.trim();
  const message = dueOn === "" ? BROKER_DATE_TEXTS.required : isCalendarDate(dueOn) ? null : DATE_MESSAGES.invalid;
  if (message) {
    context.addIssue({ code: "custom", message, path: ["dueOn"], input: values.dueOn });
    return z.NEVER;
  }
  return { due_on: dueOn };
});

const API_ERRORS: ApiErrorOptions<DateInputValues> = {
  codes: { title_has_settlements: "none", conflict: "none", not_found: "none" },
  fields: { due_on: "dueOn", "brokerage.due_on": "dueOn", brokerage: "dueOn" },
};

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

type Blocking = { message: string; kind: "paid" | "conflict" };

function DateForm({
  contract,
  brokerage,
  onDone,
  onCancel,
  onGone,
  onRefresh,
}: {
  contract: Contract;
  brokerage: ContractBrokerage;
  onDone: () => void;
  onCancel: () => void;
  onGone: (message: string) => void;
  onRefresh: () => void;
}) {
  const canReadCommissions = useCan("commission:read");
  const canEdit = useCan("contract:update");
  const update = useUpdateContract(contract.id);
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const form = useForm<DateInputValues, unknown, DateValues>({
    resolver: zodResolver(dateSchema),
    mode: "onTouched",
    defaultValues: { dueOn: brokerage.due_on ?? "" },
  });
  const dueOn = useWatch({ control: form.control, name: "dueOn" });
  const sentence = isCalendarDate(dueOn) ? brokerDateSentence(brokerage, dueOn, canReadCommissions) : "";
  const polite = usePoliteText(sentence);

  useEffect(() => {
    form.setFocus("dueOn");
  }, [form]);

  const onSubmit = async ({ due_on }: DateValues) => {
    setBlocking(null);
    try {
      await update.mutateAsync({ brokerage: { due_on } });
    } catch (error) {
      if (isNotFound(error)) {
        onGone(errorMessage(error));
        return;
      }
      if (isApiError(error) && error.code === "title_has_settlements") setBlocking({ message: error.message, kind: "paid" });
      if (isApiError(error) && error.code === "conflict") setBlocking({ message: error.message, kind: "conflict" });
      throw error;
    }
    notify.success(brokerage.due_on ? BROKER_DATE_TEXTS.changed : BROKER_DATE_TEXTS.set);
    onDone();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {blocking?.kind === "paid" ? (
        <Alert variant="destructive" role="alert">
          <CircleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-1">
            <p>{blocking.message}</p>
            <p>{BROKER_DATE_TEXTS.paid}</p>
            {canEdit ? (
              <TextLink href={contractEditPath(contract.id)} className="text-current underline">
                {BROKER_DATE_TEXTS.edit}
              </TextLink>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : blocking ? (
        <RefreshAlert
          message={blocking.message}
          onRefresh={() => {
            setBlocking(null);
            onRefresh();
          }}
        />
      ) : null}
      <FormField
        control={form.control}
        name="dueOn"
        label={BROKER_DATE_TEXTS.label}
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
      {sentence ? (
        <Alert variant="info" role="note">
          <Info aria-hidden="true" />
          <AlertDescription className="wrap-anywhere">{sentence}</AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={BROKER_DATE_TEXTS.pending} className="max-sm:h-11">
          {BROKER_DATE_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function DialogBody({
  contractId,
  opening,
  onClose,
  onGone,
}: {
  contractId: string;
  opening: number;
  onClose: () => void;
  onGone: (message: string) => void;
}) {
  const contract = useContract(contractId);
  const data = contract.data;
  const brokerage = data?.brokerage ?? null;
  const reported = useRef(false);
  const missing = isNotFound(contract.error) ? errorMessage(contract.error) : null;

  useEffect(() => {
    if (missing === null || reported.current) return;
    reported.current = true;
    onGone(missing);
  }, [missing, onGone]);

  const withoutBroker = data !== undefined && brokerage === null;
  useEffect(() => {
    if (withoutBroker) onClose();
  }, [withoutBroker, onClose]);

  if (!data || !brokerage) {
    return (
      <>
        <DialogHeader>
          <DialogTitle>{BROKER_DATE_TEXTS.setTitle}</DialogTitle>
          <DialogDescription className="sr-only">{BROKER_DATE_TEXTS.label}</DialogDescription>
        </DialogHeader>
        {withoutBroker ? null : (
          <div role="status" aria-busy="true" className="flex flex-col gap-3">
            <span className="sr-only">Carregando…</span>
            <Skeleton className="h-4 w-3/4" />
            <Skeleton className="h-10" />
            <Skeleton className="h-12" />
          </div>
        )}
      </>
    );
  }

  return (
    <>
      <DialogHeader>
        <DialogTitle>{brokerage.due_on ? BROKER_DATE_TEXTS.changeTitle : BROKER_DATE_TEXTS.setTitle}</DialogTitle>
        <DialogDescription className="flex flex-col wrap-anywhere">
          <span>{[contractTitle(data), data.harvest_name].filter(Boolean).join(" · ")}</span>
          <span>{brokerRateLine(data, brokerage)}</span>
        </DialogDescription>
      </DialogHeader>
      <DateForm
        key={`${data.id}-${opening}`}
        contract={data}
        brokerage={brokerage}
        onDone={onClose}
        onCancel={onClose}
        onGone={onGone}
        onRefresh={() => void contract.refetch()}
      />
    </>
  );
}

export function BrokerDueDateDialog({
  open,
  onOpenChange,
  contractId,
  onGone,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  contractId: string | null;
  onGone: (message: string) => void;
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
    <Dialog open={open && contractId !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        {contractId ? (
          <DialogBody
            contractId={contractId}
            opening={opening}
            onClose={() => onOpenChange(false)}
            onGone={(message) => {
              onOpenChange(false);
              onGone(message);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
