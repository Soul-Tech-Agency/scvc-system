"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { FormProvider, useForm, useWatch } from "react-hook-form";
import { z } from "zod";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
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
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { DATE_MESSAGES, MONEY_MESSAGES, type NumberFieldValue, isInvalidNumber } from "@/lib/form-schemas";
import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";

import { contractQueryOptions } from "../../api/contracts";
import { BoardPriceSelect } from "../../components/board-price-select";
import { valueOf } from "../../lib/grain-value";
import { fixationDue, termsOf } from "../../lib/contracts";
import { productBoardPricesPath } from "../../lib/paths";
import { usePoliteText } from "../../lib/use-polite-text";
import { useFixPurchase } from "../api/split-api";
import type { FixPurchaseBody } from "../api/types";
import { scText, kgText } from "../lib/split-lines";

export const FIXATION_TEXTS = {
  title: "Registrar fixação",
  submit: "Registrar fixação",
  pending: "Registrando…",
  done: "Fixação registrada.",
  date: "Data da fixação",
  boardPrice: "Lousa usada",
  agreed: "Preço combinado",
  perSack: "por saca",
  boardRequired: "Escolha a lousa.",
  future: "A data não pode ser no futuro.",
  notAwaiting: "Esta compra não está esperando fixação.",
  refresh: "Atualizar",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
  commission: "A comissão do corretor é calculada sobre este valor.",
};

export type FixablePurchase = {
  id: string;
  quantity: number;
  purchased_on: string;
  producer_name: string | null;
  product_id: string;
  product_name: string | null;
  ticket_scale_code: string | null;
  contract_id: string | null;
  contract_number: string | null;
  contract_premium: number | null;
};

export function beforePurchaseText(date: string): string {
  return `A fixação não pode ser antes da compra (${formatCalendarDate(date)}).`;
}

export function wholePartText(grams: number): string {
  return `Esta fixação vale para a parte inteira: ${scText(grams)} (${kgText(grams)}).`;
}

export function fixationDescription(purchase: FixablePurchase): string {
  return [
    `Compra de ${purchase.product_name ?? ""}`.trim(),
    purchase.producer_name,
    scText(purchase.quantity),
    purchase.ticket_scale_code ? `ticket ${purchase.ticket_scale_code}` : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

export function payableDueText(terms: Parameters<typeof fixationDue>[0] | null, fixedOn: string): string {
  const start = "A conta a pagar vence em";
  if (!terms) return `${start} ${formatCalendarDate(fixedOn)}.`;
  if (terms.modality === "term" && terms.dueOn) {
    return terms.dueOn < fixedOn
      ? `${start} ${formatCalendarDate(fixedOn)}: a data do contrato já passou.`
      : `${start} ${formatCalendarDate(terms.dueOn)}.`;
  }
  const due = fixationDue(terms, fixedOn);
  if (due.kind === "days") {
    return `${start} ${formatCalendarDate(due.on)}, ${formatCount(due.days)} ${due.days === 1 ? "dia" : "dias"} depois da fixação.`;
  }
  return `${start} ${formatCalendarDate(due.on)}.`;
}

const money = z.custom<NumberFieldValue>((value) => value === null || typeof value === "number" || isInvalidNumber(value));

function fixationSchema(purchasedOn: string, today: string) {
  return z
    .object({
      fixed_on: z.string(),
      board_price_id: z.string().nullable(),
      board_price_price: z.number().nullable(),
      agreed: money,
    })
    .superRefine((values, context) => {
      const add = (path: string, message: string) => context.addIssue({ code: "custom", path: [path], message });
      if (values.fixed_on.trim() === "") add("fixed_on", "Informe a data da fixação.");
      else if (!isCalendarDate(values.fixed_on)) add("fixed_on", DATE_MESSAGES.invalid);
      else if (values.fixed_on > today) add("fixed_on", FIXATION_TEXTS.future);
      else if (values.fixed_on < purchasedOn) add("fixed_on", beforePurchaseText(purchasedOn));
      if (!values.board_price_id) add("board_price_id", FIXATION_TEXTS.boardRequired);
      if (isInvalidNumber(values.agreed)) add("agreed", values.agreed.invalid);
      else if (typeof values.agreed === "number" && values.agreed <= 0) add("agreed", MONEY_MESSAGES.positive);
    });
}

type FixationInput = z.infer<ReturnType<typeof fixationSchema>>;

type Blocking = { message: string; refresh: boolean; closes: boolean };

function FixationForm({
  purchase,
  onDone,
  onCancel,
}: {
  purchase: FixablePurchase;
  onDone: () => void;
  onCancel: () => void;
}) {
  const fix = useFixPurchase(purchase.id);
  const canNegotiate = useCan("price:negotiate");
  const [today] = useState(() => todayInBrasilia());
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const contract = useQuery({ ...contractQueryOptions(purchase.contract_id ?? ""), enabled: purchase.contract_id !== null });
  const form = useForm<FixationInput>({
    resolver: zodResolver(fixationSchema(purchase.purchased_on, today)),
    mode: "onTouched",
    defaultValues: { fixed_on: today, board_price_id: null, board_price_price: null, agreed: null },
  });
  const [fixedOn, boardPrice, agreed] = useWatch({ control: form.control, name: ["fixed_on", "board_price_price", "agreed"] });
  const premium = purchase.contract_premium ?? 0;
  const reference = boardPrice === null ? null : boardPrice + premium;
  const price = typeof agreed === "number" && agreed > 0 ? agreed : reference;
  const value = price === null ? null : valueOf(purchase.quantity, price);
  const terms = contract.data ? termsOf(contract.data) : null;
  const due = isCalendarDate(fixedOn) ? payableDueText(terms, fixedOn) : null;
  const summary = price !== null && value !== null ? `Preço ${formatMoney(price)} / sc · Valor ${formatMoney(value)}` : "";
  const polite = usePoliteText([summary, due].filter(Boolean).join(" "));

  const submit = async (values: FixationInput) => {
    setBlocking(null);
    const typed = typeof values.agreed === "number" && values.agreed > 0 ? values.agreed : null;
    const body: FixPurchaseBody = {
      fixed_on: values.fixed_on,
      board_price_id: values.board_price_id,
      ...(typed !== null ? { price_per_sack: typed } : {}),
    };
    try {
      await fix.mutateAsync(body);
    } catch (error) {
      if (!isApiError(error)) {
        setBlocking({ message: FIXATION_TEXTS.network, refresh: false, closes: false });
        return;
      }
      if (error.code === "board_price_missing" || error.code === "board_price_not_in_effect") {
        form.setError("board_price_id", { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      if (error.code === "invalid" && error.field === "fixed_on") {
        form.setError("fixed_on", { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      if (error.code === "invalid" && error.field === "price_per_sack") {
        form.setError("agreed", { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      if (error.code === "purchase_not_awaiting_fixation") {
        setBlocking({ message: FIXATION_TEXTS.notAwaiting, refresh: true, closes: true });
        return;
      }
      setBlocking({ message: error.message, refresh: error.status === 404 || error.status === 409, closes: false });
      return;
    }
    notify.success(FIXATION_TEXTS.done);
    onDone();
  };

  return (
    <FormProvider {...form}>
      <form noValidate onSubmit={(event) => void form.handleSubmit(submit)(event)} className="flex flex-col gap-4">
        {blocking ? (
          <Alert variant="destructive" role="alert">
            <AlertDescription className="flex flex-col items-start gap-2">
              <p>{blocking.message}</p>
              {blocking.refresh ? (
                <Button type="button" variant="outline" className="text-foreground" onClick={onDone}>
                  {FIXATION_TEXTS.refresh}
                </Button>
              ) : null}
            </AlertDescription>
          </Alert>
        ) : null}
        <p className="text-sm">{wholePartText(purchase.quantity)}</p>
        <fieldset disabled={fix.isPending} className="flex flex-col gap-4">
          <FormField
            control={form.control}
            name="fixed_on"
            label={FIXATION_TEXTS.date}
            render={({ field, controlProps }) => (
              <DateInput {...controlProps} ref={field.ref} name={field.name} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
            )}
          />
          <FormField
            control={form.control}
            name="board_price_id"
            label={FIXATION_TEXTS.boardPrice}
            render={({ field, controlProps }) => (
              <BoardPriceSelect
                {...controlProps}
                ref={field.ref}
                productId={purchase.product_id}
                productName={purchase.product_name}
                date={isCalendarDate(fixedOn) ? fixedOn : null}
                value={field.value}
                postHref={productBoardPricesPath(purchase.product_id)}
                onChange={(next, entry) => {
                  field.onChange(next);
                  form.setValue("board_price_price", entry?.price_per_sack ?? null);
                }}
                onBlur={field.onBlur}
              />
            )}
          />
          <p className="text-sm">{`Adicional do contrato: ${formatMoney(premium)} / sc`}</p>
          {canNegotiate ? (
            <FormField
              control={form.control}
              name="agreed"
              label={FIXATION_TEXTS.agreed}
              optional
              render={({ field, controlProps }) => (
                <MoneyInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                  suffix={FIXATION_TEXTS.perSack}
                  className="max-w-56"
                />
              )}
            />
          ) : null}
        </fieldset>
        <div className="flex flex-col gap-1 text-sm tabular-nums">
          {summary ? <p className="font-medium">{summary}</p> : null}
          {due ? <p>{due}</p> : null}
          {contract.data?.brokerage ? <p>{FIXATION_TEXTS.commission}</p> : null}
        </div>
        <p role="status" className="sr-only">
          {polite}
        </p>
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onCancel} disabled={fix.isPending} className="max-sm:h-11">
            {CANCEL_LABEL}
          </Button>
          <Button type="submit" disabled={fix.isPending || blocking?.closes === true} className="max-sm:h-11">
            {fix.isPending ? FIXATION_TEXTS.pending : FIXATION_TEXTS.submit}
          </Button>
        </DialogFooter>
      </form>
    </FormProvider>
  );
}

export function PurchaseFixationDialog({
  open,
  onOpenChange,
  purchase,
  onCloseAutoFocus,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  purchase: FixablePurchase | null;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog open={open && purchase !== null} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        {purchase ? (
          <>
            <DialogHeader>
              <DialogTitle>{FIXATION_TEXTS.title}</DialogTitle>
              <DialogDescription className="flex flex-col">
                <span>{fixationDescription(purchase)}</span>
                {purchase.contract_number ? <span>{`Contrato de compra ${purchase.contract_number} · a fixar`}</span> : null}
              </DialogDescription>
            </DialogHeader>
            <FixationForm purchase={purchase} onDone={() => onOpenChange(false)} onCancel={() => onOpenChange(false)} />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
