"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";
import { FormProvider, useForm, useWatch } from "react-hook-form";
import { z } from "zod";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { RadioField } from "@/components/shared/radio-field";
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
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { refreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { isApiError } from "@/lib/api/api-error";
import { DATE_MESSAGES, MONEY_MESSAGES, type NumberFieldValue, isInvalidNumber } from "@/lib/form-schemas";
import { formatCalendarDate, formatCount, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";

import { contractQueryOptions } from "../../api/contracts";
import { useProducerWithholdings, type ProducerWithholdings } from "../../api/withholdings";
import { BoardPriceSelect } from "../../components/board-price-select";
import { InstallmentsField } from "../../components/installments-field";
import { WithholdingTaxesField } from "../../components/withholding-taxes-field";
import { valueOf } from "../../lib/grain-value";
import { installmentsDueSentence } from "../../lib/commercial";
import { fixationDue, termsOf } from "../../lib/contracts";
import type { InstallmentInput } from "../../lib/installments";
import { productBoardPricesPath } from "../../lib/paths";
import { usePoliteText } from "../../lib/use-polite-text";
import {
  WITHHOLDING_MESSAGES,
  ratesReachWhole,
  withholdingBreakdown,
  withholdingSourceLine,
  type WithholdingChoice,
  type WithholdingOption,
} from "../../lib/withholdings";
import { installmentIssues, installmentValues } from "../../schemas/installments-schema";
import { useFixPurchase } from "../api/split-api";
import type { FixPurchaseBody } from "../api/types";
import { kgText, scText } from "../lib/split-lines";

export const PRICE_NOTE_MAX = 500;

export const FIXATION_TEXTS = {
  title: "Registrar fixação",
  submit: "Registrar fixação",
  pending: "Registrando…",
  done: "Fixação registrada.",
  date: "Data da fixação",
  boardPrice: "Lousa usada",
  agreed: "Preço combinado",
  perSack: "por saca",
  useBoard: "Usar o preço da lousa",
  askNegotiator: "Para fixar por outro preço, peça a quem pode negociar preço.",
  note: "Observação do preço",
  noteLength: `Use até ${PRICE_NOTE_MAX} caracteres.`,
  priceRequired: "Informe o preço por saca.",
  boardRequired: "Escolha a lousa.",
  future: "A data não pode ser no futuro.",
  notAwaiting: "Esta compra não está esperando fixação.",
  forbiddenPrice: "Você não tem permissão para negociar o preço. Use o preço da lousa ou peça a quem pode.",
  refresh: "Atualizar",
  network: "Sem conexão com o servidor. Confira a internet e tente de novo.",
  commission: "A comissão do corretor é calculada sobre este valor.",
  taxes: "Impostos retidos",
  taxesNoPermission:
    "Os impostos do produtor serão retidos como o cadastro dele manda. Você não tem permissão para ver quais são.",
  taxesRetry: "Não foi possível carregar. Tentar de novo.",
  howToPay: "Como pagar",
  single: "Uma conta, no vencimento",
  split: "Parcelar",
};

export type FixablePurchase = {
  id: string;
  quantity: number;
  purchased_on: string;
  producer_id: string;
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

export function fixationDescription(
  purchase: Pick<FixablePurchase, "product_name" | "producer_name" | "quantity" | "ticket_scale_code">,
): string {
  return [
    `Compra de ${purchase.product_name ?? ""}`.trim(),
    purchase.producer_name,
    scText(purchase.quantity),
    purchase.ticket_scale_code ? `ticket ${purchase.ticket_scale_code}` : null,
  ]
    .filter(Boolean)
    .join(" · ");
}

export function differenceText(price: number, reference: number): string {
  const difference = price - reference;
  return `${formatMoney(Math.abs(difference))} ${difference > 0 ? "acima" : "abaixo"} da lousa`;
}

export function referenceText(board: number, premium: number): string {
  return `Lousa ${formatMoney(board)} + adicional ${formatMoney(premium)} = ${formatMoney(board + premium)}`;
}

export function readOnlyPriceText(reference: number): string {
  return `Preço por saca: ${formatMoney(reference)} (lousa mais adicional do contrato)`;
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

const fixationShape = z.object({
  fixed_on: z.string(),
  board_price_id: z.string().nullable(),
  board_price_price: z.number().nullable(),
  price: money,
  price_touched: z.boolean(),
  price_note: z.string(),
  withholdings: z.custom<WithholdingChoice[] | null>(),
  payment: z.enum(["single", "installments"]),
  installments: z.array(z.custom<InstallmentInput>()),
});

type FixationInput = z.infer<typeof fixationShape>;

type SchemaContext = { purchasedOn: string; today: string; quantity: number; premium: number; negotiate: boolean };

function priceOf(
  values: Pick<FixationInput, "board_price_price" | "price" | "price_touched">,
  premium: number,
  negotiate: boolean,
): number | null {
  const reference = values.board_price_price === null ? null : values.board_price_price + premium;
  if (!negotiate || !values.price_touched) return reference;
  return typeof values.price === "number" ? values.price : null;
}

function fixationSchema(context: SchemaContext) {
  return fixationShape.superRefine((values, ctx) => {
    const add = (path: (string | number)[], message: string) => ctx.addIssue({ code: "custom", path, message });
    if (values.fixed_on.trim() === "") add(["fixed_on"], "Informe a data da fixação.");
    else if (!isCalendarDate(values.fixed_on)) add(["fixed_on"], DATE_MESSAGES.invalid);
    else if (values.fixed_on > context.today) add(["fixed_on"], FIXATION_TEXTS.future);
    else if (values.fixed_on < context.purchasedOn) add(["fixed_on"], beforePurchaseText(context.purchasedOn));
    if (!values.board_price_id) add(["board_price_id"], FIXATION_TEXTS.boardRequired);
    if (context.negotiate && values.price_touched) {
      if (values.price === null) add(["price"], FIXATION_TEXTS.priceRequired);
      else if (isInvalidNumber(values.price)) add(["price"], values.price.invalid);
      else if (values.price <= 0) add(["price"], MONEY_MESSAGES.positive);
    }
    if (values.price_note.length > PRICE_NOTE_MAX) add(["price_note"], FIXATION_TEXTS.noteLength);
    const withholdings = values.withholdings ?? [];
    if (ratesReachWhole(withholdings)) add(["withholdings"], WITHHOLDING_MESSAGES.atOrAbove100);
    if (values.payment === "installments") {
      const price = priceOf(values, context.premium, context.negotiate);
      const gross = price === null ? null : valueOf(context.quantity, price);
      const expected = withholdingBreakdown(gross, withholdings).net ?? gross;
      for (const issue of installmentIssues(values.installments, expected)) add(["installments", ...issue.path], issue.message);
    }
  });
}

function defaultChoices(data: ProducerWithholdings): WithholdingChoice[] {
  return data.taxes
    .filter((tax) => tax.active && tax.withheld)
    .map((tax) => ({ tax_id: tax.tax_id, name: tax.name, rate: tax.rate }));
}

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
  const queryClient = useQueryClient();
  const fix = useFixPurchase(purchase.id);
  const mayNegotiate = useCan("price:negotiate");
  const canReadTaxes = useCan("withholding_tax:read");
  const [lostNegotiate, setLostNegotiate] = useState(false);
  const negotiate = mayNegotiate && !lostNegotiate;
  const [today] = useState(() => todayInBrasilia());
  const [blocking, setBlocking] = useState<Blocking | null>(null);
  const premium = purchase.contract_premium ?? 0;
  const contract = useQuery({ ...contractQueryOptions(purchase.contract_id ?? ""), enabled: purchase.contract_id !== null });
  const taxes = useProducerWithholdings(purchase.producer_id, { enabled: canReadTaxes });
  const taxData = taxes.data && taxes.data.producer_id === purchase.producer_id ? taxes.data : null;
  const taxOptions: WithholdingOption[] = (taxData?.taxes ?? [])
    .filter((tax) => tax.active)
    .map((tax) => ({ tax_id: tax.tax_id, name: tax.name, rate: tax.rate, line: withholdingSourceLine(tax) }));
  const form = useForm<FixationInput>({
    resolver: (values, context, options) =>
      zodResolver(
        fixationSchema({ purchasedOn: purchase.purchased_on, today, quantity: purchase.quantity, premium, negotiate }),
      )(values, context, options),
    mode: "onTouched",
    defaultValues: {
      fixed_on: today,
      board_price_id: null,
      board_price_price: null,
      price: null,
      price_touched: false,
      price_note: "",
      withholdings: null,
      payment: "single",
      installments: [{ due_on: today, amount: null }],
    },
  });
  const [fixedOn, board, typed, touched, withholdings, payment, installments] = useWatch({
    control: form.control,
    name: ["fixed_on", "board_price_price", "price", "price_touched", "withholdings", "payment", "installments"],
  });
  const reference = board === null ? null : board + premium;
  const price = priceOf({ board_price_price: board, price: typed, price_touched: touched }, premium, negotiate);
  const differs = negotiate && touched && price !== null && reference !== null && price !== reference;
  const gross = price === null ? null : valueOf(purchase.quantity, price);
  const choices = canReadTaxes ? (withholdings ?? []) : [];
  const breakdown = withholdingBreakdown(gross, choices);
  const net = choices.length > 0 ? breakdown.net : gross;
  const terms = contract.data ? termsOf(contract.data) : null;
  const dueOn = isCalendarDate(fixedOn) ? fixedOn : today;
  const installmentDates = installments.map((row) => row.due_on).filter(isCalendarDate);
  const due =
    payment === "installments"
      ? installmentsDueSentence(installmentDates)
      : isCalendarDate(fixedOn)
        ? payableDueText(terms, fixedOn)
        : null;
  const summary = price !== null && gross !== null ? `Preço ${formatMoney(price)} / sc · Valor ${formatMoney(gross)}` : "";
  const netLine =
    choices.length > 0 && breakdown.withheld !== null && net !== null
      ? `Impostos retidos ${formatMoney(breakdown.withheld)} · A pagar a ${purchase.producer_name ?? ""} ${formatMoney(net)}`
      : "";
  const agreedLine =
    differs && price !== null && reference !== null
      ? `Preço combinado ${formatMoney(price)}, ${differenceText(price, reference)}.`
      : "";
  const polite = usePoliteText([summary, netLine, due, agreedLine].filter(Boolean).join(" "));

  useEffect(() => {
    if (taxData && form.getValues("withholdings") === null) form.setValue("withholdings", defaultChoices(taxData));
  }, [taxData, form]);

  const submit = async (input: FixationInput) => {
    setBlocking(null);
    const sendPrice = differs && price !== null;
    const note = input.price_note.trim();
    const body: FixPurchaseBody = {
      fixed_on: input.fixed_on,
      board_price_id: input.board_price_id,
      ...(sendPrice ? { price_per_sack: price } : {}),
      ...(sendPrice && note ? { price_note: note } : {}),
      ...(canReadTaxes && input.withholdings !== null
        ? { withholding_tax_ids: input.withholdings.map((choice) => choice.tax_id) }
        : {}),
      ...(input.payment === "installments" ? { installments: installmentValues(input.installments) } : {}),
    };
    try {
      await fix.mutateAsync(body);
    } catch (error) {
      if (!isApiError(error)) {
        setBlocking({ message: FIXATION_TEXTS.network, refresh: false, closes: false });
        return;
      }
      if (error.status === 403 && sendPrice) {
        setLostNegotiate(true);
        form.setValue("price_touched", false);
        refreshPermissionsOnForbidden(queryClient, error);
        setBlocking({ message: FIXATION_TEXTS.forbiddenPrice, refresh: false, closes: false });
        return;
      }
      if (error.code === "board_price_missing" || error.code === "board_price_not_in_effect") {
        form.setError("board_price_id", { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      if (error.code === "installments_total_mismatch") {
        form.setError("root.installments", { type: error.code, message: error.message });
        return;
      }
      if (error.code === "withholding_tax_inactive") {
        form.setError("withholdings", { type: error.code, message: error.message });
        return;
      }
      if (error.code === "invalid" && error.field === "fixed_on") {
        form.setError("fixed_on", { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      if (error.code === "invalid" && error.field === "price_per_sack") {
        form.setError("price", { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      if (error.field === "price_note") {
        form.setError("price_note", { type: error.code, message: error.message }, { shouldFocus: true });
        return;
      }
      if (error.field === "withholding_tax_ids") {
        form.setError("withholdings", { type: error.code, message: error.message });
        return;
      }
      if (error.field === "installments" || error.field?.startsWith("installments[")) {
        form.setError("root.installments", { type: error.code, message: error.message });
        return;
      }
      if (error.code === "purchase_not_awaiting_fixation") {
        setBlocking({ message: FIXATION_TEXTS.notAwaiting, refresh: true, closes: true });
        return;
      }
      if (error.status === 403) refreshPermissionsOnForbidden(queryClient, error);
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
        <fieldset disabled={fix.isPending} className="flex min-w-0 flex-col gap-4">
          <FormField
            control={form.control}
            name="fixed_on"
            label={FIXATION_TEXTS.date}
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
              />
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
          {negotiate ? (
            <div className="flex flex-col gap-1">
              <FormField
                control={form.control}
                name="price"
                label={FIXATION_TEXTS.agreed}
                render={({ field, controlProps }) => (
                  <MoneyInput
                    {...controlProps}
                    ref={field.ref}
                    name={field.name}
                    value={touched ? field.value : reference}
                    onChange={(next) => {
                      field.onChange(next);
                      form.setValue("price_touched", true);
                    }}
                    onBlur={field.onBlur}
                    suffix={FIXATION_TEXTS.perSack}
                    className="max-w-56"
                  />
                )}
              />
              {differs && price !== null && reference !== null && board !== null ? (
                <div className="flex flex-col items-start gap-1 text-sm text-muted-foreground">
                  <p>{differenceText(price, reference)}</p>
                  <p>{referenceText(board, premium)}</p>
                  <Button type="button" variant="link" className="h-auto p-0" onClick={() => form.setValue("price_touched", false)}>
                    {FIXATION_TEXTS.useBoard}
                  </Button>
                </div>
              ) : null}
              {differs ? (
                <FormField
                  control={form.control}
                  name="price_note"
                  label={FIXATION_TEXTS.note}
                  optional
                  render={({ field, controlProps }) => (
                    <>
                      <Textarea {...controlProps} {...field} rows={2} maxLength={PRICE_NOTE_MAX} />
                      <p className="text-right text-xs text-muted-foreground tabular-nums">{`${field.value.length}/${PRICE_NOTE_MAX}`}</p>
                    </>
                  )}
                />
              ) : null}
            </div>
          ) : reference !== null ? (
            <div className="flex flex-col gap-1 text-sm">
              <p>{readOnlyPriceText(reference)}</p>
              <p className="text-muted-foreground">{FIXATION_TEXTS.askNegotiator}</p>
            </div>
          ) : null}
          {canReadTaxes ? (
            taxes.isPending ? (
              <Skeleton className="h-5 w-48" aria-hidden="true" />
            ) : taxes.isError ? (
              <Button type="button" variant="outline" className="self-start" onClick={() => void taxes.refetch()}>
                {FIXATION_TEXTS.taxesRetry}
              </Button>
            ) : taxOptions.length > 0 ? (
              <WithholdingTaxesField control={form.control} name="withholdings" options={taxOptions} legend={FIXATION_TEXTS.taxes} />
            ) : null
          ) : (
            <p className="text-sm text-muted-foreground">{FIXATION_TEXTS.taxesNoPermission}</p>
          )}
          <RadioField
            control={form.control}
            name="payment"
            legend={FIXATION_TEXTS.howToPay}
            options={[
              { value: "single", label: FIXATION_TEXTS.single },
              { value: "installments", label: FIXATION_TEXTS.split },
            ]}
          />
          {payment === "installments" ? <InstallmentsField expectedTotal={net} defaultDueOn={dueOn} /> : null}
        </fieldset>
        <div className="flex flex-col gap-1 text-sm tabular-nums">
          {summary ? <p className="font-medium">{summary}</p> : null}
          {netLine ? <p>{netLine}</p> : null}
          {due ? <p>{due}</p> : null}
          {contract.data?.brokerage ? <p>{FIXATION_TEXTS.commission}</p> : null}
        </div>
        <p role="status" aria-live="polite" className="sr-only">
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
        className="max-h-[90dvh] overflow-y-auto sm:max-w-lg"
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
