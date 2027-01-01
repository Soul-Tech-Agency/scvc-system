"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";
import { z } from "zod";

import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { NameInput } from "@/components/shared/name-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Skeleton } from "@/components/ui/skeleton";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { errorMessage } from "@/lib/api/api-error";
import { QUANTITY_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatDateTimeText, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { isGrain } from "@/lib/product-categories";
import { productQueryOptions } from "@/lib/records/products";
import { productUnitSymbol } from "@/lib/units";
import { useReturnFocus } from "@/lib/use-return-focus";
import { isCalendarDate } from "@/lib/validators";

import { procurementKeys } from "../api/keys";
import {
  fetchPersonNames,
  fetchStoreNames,
  useBuy,
  useChooseStore,
  type Bought,
  type PurchaseRequest,
  type Quote,
} from "../api/purchase-requests";
import { boughtText, launchHref, suggestedKind, type ExpenseKind } from "../lib/expense";
import { approvalFromLine } from "../lib/status-block";
import {
  cheaperText,
  cheapestQuotes,
  joinNames,
  perUnit,
  quantityText,
  requestSummary,
  LONG_TEXT_MAX,
  TEXT_MAX,
} from "../lib/labels";
import { useFrozenRequest } from "../lib/use-frozen-request";
import {
  BILL_FIELDS,
  MESSAGES,
  STOCK_BILL_FIELDS,
  isBlank,
  pastDate,
  type BillField,
  type BillValues,
} from "../schemas/procurement-schemas";
import { BillFields, type RenderCategory } from "./bill-fields";
import { useExpenseRights } from "./request-expense";
import { BACK_LABEL, StaleAlert, useStaleError } from "./stale-alert";

export type BuyFace = "buy" | "choose" | "approved" | "buy-free" | "choose-free";

type Values = BillValues & {
  reason: string;
  store_name: string;
  amount: NumberFieldValue;
  bought_on: string;
  bought_by: string;
};

const isBuy = (face: BuyFace) => face === "buy" || face === "approved" || face === "buy-free";
const isFree = (face: BuyFace) => face === "buy-free" || face === "choose-free";

export function asksReason(request: Pick<PurchaseRequest, "quotes">, quote: Quote | null, face: BuyFace): boolean {
  return (face === "buy" || face === "choose") && quote !== null && (request.quotes?.length ?? 0) >= 2 && !quote.lowest;
}

function faceFor(face: BuyFace, approvalFrom: number | null, amount: NumberFieldValue): BuyFace {
  if (face !== "buy-free" || approvalFrom === null || typeof amount !== "number") return face;
  return amount >= approvalFrom ? "choose-free" : face;
}

function schemaFor(
  faceOf: (amount: NumberFieldValue) => BuyFace,
  reason: boolean,
  billKind: ExpenseKind | null,
  today: string,
) {
  const billFields: readonly BillField[] =
    billKind === "input_purchase" ? STOCK_BILL_FIELDS : billKind ? BILL_FIELDS : [];
  const fillIn = billKind === "input_purchase" ? MESSAGES.stockBill : MESSAGES.bill;
  const boughtOn = pastDate(today, MESSAGES.futureBought, MESSAGES.boughtOnRequired);
  return z
    .object({
      reason: z.string(),
      store_name: z.string(),
      amount: z.custom<NumberFieldValue>(),
      bought_on: z.string(),
      bought_by: z.string(),
      partner_id: z.string(),
      category_id: z.string(),
      due_on: z.string(),
      quantity: z.custom<NumberFieldValue>(),
      arrival: z.string(),
    })
    .superRefine((values, context) => {
      const face = faceOf(values.amount);
      const check = (path: keyof Values, ok: boolean, message: string) => {
        if (!ok) context.addIssue({ code: "custom", message, path: [path] });
      };
      if (reason) check("reason", values.reason.trim() !== "", MESSAGES.reason);
      if (reason) check("reason", [...values.reason.trim()].length <= LONG_TEXT_MAX, MESSAGES.longTooLong);
      if (isFree(face)) {
        check("store_name", values.store_name.trim() !== "", MESSAGES.store);
        check("store_name", [...values.store_name.trim()].length <= TEXT_MAX, MESSAGES.tooLong);
        check("amount", typeof values.amount === "number" && values.amount > 0, MESSAGES.amount);
      }
      if (isBuy(face)) {
        const date = boughtOn.safeParse(values.bought_on);
        if (!date.success) check("bought_on", false, date.error.issues[0]?.message ?? MESSAGES.invalidDate);
        check("bought_by", values.bought_by.trim() !== "", MESSAGES.boughtBy);
        if (billFields.some((field) => !isBlank(values[field]))) {
          for (const field of billFields) check(field, !isBlank(values[field]), fillIn);
          check("due_on", values.due_on === "" || isCalendarDate(values.due_on), MESSAGES.invalidDate);
          const { quantity } = values;
          if (isInvalidNumber(quantity)) check("quantity", false, quantity.invalid);
          else check("quantity", quantity === null || quantity > 0, QUANTITY_MESSAGES.positive);
        }
      }
    });
}

const API_ERRORS: ApiErrorOptions<Values> = { fallback: "toast" };

function storeOf(request: PurchaseRequest, quote: Quote | null, face: BuyFace): string {
  if (face === "approved") return request.approval?.store_name ?? request.choice?.store_name ?? "";
  return quote?.store_name ?? "";
}

function amountOf(request: PurchaseRequest, quote: Quote | null, face: BuyFace): number | null {
  if (face === "approved") return request.approval?.amount ?? request.choice?.amount ?? null;
  return quote?.total ?? null;
}

const BILL_TEXTS: Record<ExpenseKind, { created: string; missing: string; unknown: string; other: string }> = {
  title: {
    created: "Compra marcada e conta criada.",
    missing: "a conta não foi criada",
    unknown: "não foi possível saber se a conta foi criada",
    other: "A conta não foi criada",
  },
  input_purchase: {
    created: "Compra marcada e compra de insumos registrada.",
    missing: "a compra de insumos não foi registrada",
    unknown: "não foi possível saber se a compra de insumos foi registrada",
    other: "A compra de insumos não foi registrada",
  },
};
const ALREADY_LAUNCHED = "Compra marcada. O pedido já tem despesa lançada, e nenhuma conta nova foi criada.";
const SEND_LABEL = "Enviar para aprovação";
const FREE_TITLE = "Compra sem cotação";

function otherPurchaseText(request: PurchaseRequest, kind: ExpenseKind): string {
  const reason = `${BILL_TEXTS[kind].other}, porque a compra marcada no pedido é outra`;
  return `${[reason, boughtText(request)].filter(Boolean).join(": ")}.`;
}

export function buyTitle(request: PurchaseRequest, quote: Quote | null, face: BuyFace): string {
  if (face === "buy-free") return "Marcar compra sem cotação";
  if (face === "choose-free") return "Escolher loja sem cotação";
  if (face === "choose" && request.task) return SEND_LABEL;
  if (face === "choose") return `Escolher ${storeOf(request, quote, face)}?`;
  return `Marcar compra (${storeOf(request, quote, face)})?`;
}

function Summary({ request, quote, face }: { request: PurchaseRequest; quote: Quote | null; face: BuyFace }) {
  if (isFree(face)) return null;
  const approval = request.approval;
  const shown =
    face === "approved" ? (request.quotes?.find((item) => item.id === approval?.quote_id) ?? null) : quote;
  return (
    <div className="flex flex-col gap-1 text-sm">
      <p className="flex justify-between gap-3 font-medium">
        <span className="wrap-anywhere">{storeOf(request, quote, face)}</span>
        <span className="tabular-nums">{formatMoney(amountOf(request, quote, face))}</span>
      </p>
      {shown ? (
        <p className="text-muted-foreground tabular-nums">
          {`Produto ${formatMoney(shown.product_unit_price)} + mão de obra ${formatMoney(shown.service_unit_price)}, ${perUnit(request.unit)}`}
        </p>
      ) : null}
      {shown?.model ? <p className="text-muted-foreground wrap-anywhere">{shown.model}</p> : null}
      {shown && shown.freight > 0 ? (
        <p className="flex justify-between gap-3 text-muted-foreground tabular-nums">
          <span>Total com frete</span>
          <span>{formatMoney(shown.total)}</span>
        </p>
      ) : null}
      {face === "approved" && approval ? (
        <p className="text-muted-foreground">
          {`Aprovada por ${approval.decided_by_name ?? "Aprovador não encontrado"} em ${formatDateTimeText(approval.decided_at)}.`}
        </p>
      ) : null}
    </div>
  );
}

export function notCheapestText(quotes: readonly Quote[], quote: Quote): string {
  const cheapest = cheapestQuotes(quotes);
  if (quote.model || cheapest[0]?.model) return cheaperText(quotes) ?? "";
  const total = cheapest[0]?.total ?? 0;
  if (cheapest.length > 1) {
    return `Esta não é a loja de menor preço. As de menor preço são a ${joinNames(cheapest.map((item) => item.store_name))}, com ${formatMoney(total)}.`;
  }
  return `Esta não é a loja de menor preço. A de menor preço é a ${cheapest[0]?.store_name ?? ""}, com ${formatMoney(total)} (${formatMoney(quote.total - total)} a menos).`;
}

function useCanCreateBill(kind: ExpenseKind): boolean {
  const rights = useExpenseRights();
  const canReadProducts = useCan("product:read");
  const canReadRequest = useCan("purchase_request:read");
  const canReadPartners = useCan("partner:read");
  const canReadCategories = useCan("category:read");
  return (
    rights[kind] && canReadRequest && canReadPartners && canReadCategories && (kind === "title" || canReadProducts)
  );
}

function useStockUnit(productId: string | null, enabled: boolean) {
  const product = useQuery({ ...productQueryOptions(productId ?? ""), enabled });
  const item = enabled ? product.data : undefined;
  const unit = item && !item.deleted_at && !isGrain(item.category) ? productUnitSymbol(item.unit) : null;
  return { unit, isLoading: enabled && product.isLoading };
}

function BuyForm({
  request,
  quote,
  face: openedFace,
  approvalFrom,
  defaultBuyer,
  renderCategory,
  receiptsActive,
  onDone,
  onClose,
  onRefresh,
}: {
  request: PurchaseRequest;
  quote: Quote | null;
  face: BuyFace;
  approvalFrom: number | null;
  defaultBuyer: string;
  renderCategory: RenderCategory | undefined;
  receiptsActive: boolean;
  onDone: (saved: PurchaseRequest, bill: Bought["bill"]) => void;
  onClose: () => void;
  onRefresh: () => void;
}) {
  const [today] = useState(() => todayInBrasilia());
  const router = useRouter();
  const buy = useBuy(request.id);
  const choose = useChooseStore(request.id);
  const canSuggestStores = useCan("quote:read");
  const stale = useStaleError();
  const warningId = useId();
  const submitRef = useRef<HTMLButtonElement>(null);
  const reason = asksReason(request, quote, openedFace);
  const valueKnown = isFree(openedFace) || amountOf(request, quote, openedFace) !== null;
  const kind = suggestedKind(request);
  const canBill = useCanCreateBill(kind) && renderCategory !== undefined && valueKnown;
  const stock = useStockUnit(request.product_id, canBill && receiptsActive && isBuy(openedFace) && kind === "input_purchase");
  const billable = canBill && (kind === "title" || stock.unit !== null);
  const form = useForm<Values>({
    resolver: zodResolver(
      schemaFor((amount) => faceFor(openedFace, approvalFrom, amount), reason, billable ? kind : null, today),
    ),
    mode: "onTouched",
    defaultValues: {
      reason: quote && request.mark?.quote_id === quote.id ? (request.mark.reason ?? "") : "",
      store_name: "",
      amount: null,
      bought_on: today,
      bought_by: defaultBuyer,
      partner_id: "",
      category_id: "",
      due_on: "",
      quantity: null,
      arrival: "",
    },
  });

  const [typedAmount, typedStore, supplier, category, dueOn, quantity, arrival] = useWatch({
    control: form.control,
    name: ["amount", "store_name", ...STOCK_BILL_FIELDS],
  });
  const face = faceFor(openedFace, approvalFrom, typedAmount);
  const value = isFree(face) ? (typeof typedAmount === "number" ? typedAmount : null) : amountOf(request, quote, face);
  const store = isFree(face) ? typedStore.trim() : storeOf(request, quote, face);

  useEffect(() => {
    if (reason) form.setFocus("reason");
    else if (isFree(openedFace)) form.setFocus("store_name");
    else if (isBuy(openedFace)) form.setFocus("bought_on");
    else submitRef.current?.focus();
  }, [form, reason, openedFace]);

  const onSubmit = async (values: Values) => {
    const target = isFree(face)
      ? { store_name: values.store_name.trim(), amount: typeof values.amount === "number" ? values.amount : 0 }
      : face === "approved"
        ? {}
        : { quote_id: quote?.id ?? null };
    const why = reason ? { reason: values.reason.trim() } : {};
    await stale.run(async () => {
      if (isBuy(face)) {
        const { partner_id, category_id, due_on } = values;
        const bought = await buy.mutateAsync({
          ...target,
          ...why,
          ...(values.bought_on !== today ? { bought_on: values.bought_on } : {}),
          bought_by: values.bought_by.trim(),
          version: request.version,
          bill:
            billable && value !== null && partner_id !== ""
              ? {
                  partner_id,
                  category_id,
                  due_on,
                  amount: value,
                  store_name: store,
                  stock:
                    request.product_id !== null && typeof values.quantity === "number"
                      ? {
                          product_id: request.product_id,
                          quantity: values.quantity,
                          awaits_delivery: values.arrival === "waiting",
                        }
                      : null,
                }
              : null,
        });
        const launch = { action: { label: "Lançar despesa", onClick: () => router.push(launchHref(kind, request.id)) } };
        if (bought.bill === "missing" || bought.bill === "unknown") {
          notify.error(`A compra foi marcada, mas ${BILL_TEXTS[kind][bought.bill]}: ${errorMessage(bought.refusal)}`, launch);
        } else if (bought.bill === "other_purchase") {
          notify.error(otherPurchaseText(bought.request, kind), bought.request.pending_expense ? launch : {});
        } else if (bought.bill === "launched") {
          notify.info(ALREADY_LAUNCHED);
        } else {
          notify.success(bought.bill ? BILL_TEXTS[kind].created : "Compra marcada.");
        }
        onDone(bought.request, bought.bill);
        return;
      }
      const saved = await choose.mutateAsync({ ...target, ...why, version: request.version });
      notify.success(request.task ? "Enviado para aprovação." : "Loja escolhida.");
      onDone(saved, null);
    });
  };

  const stockFilled = typeof quantity === "number" && quantity > 0 && arrival !== "";
  const createsBill =
    Boolean(billable && value && supplier && category) && isCalendarDate(dueOn) && (kind === "title" || stockFilled);
  const stockEffect =
    arrival === "waiting"
      ? " O estoque só aumenta quando a chegada for registrada em “Receber”."
      : " O insumo entra no estoque com a data da compra.";
  const afterBuying = createsBill
    ? `a conta a pagar de ${formatMoney(value)} é criada junto.${kind === "title" ? "" : stockEffect}`
    : "fica em “Falta lançar” até o financeiro lançar a despesa.";
  const consequence = isBuy(face)
    ? `Ao marcar, o pedido passa para Comprado e ${afterBuying}`
    : "O pedido vai para a aprovação. A compra só pode ser marcada depois de aprovada. O aviso aparece no sininho do sistema, para quem aprova e pode ver os pedidos.";

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <Summary request={request} quote={quote} face={face} />
      {reason && quote ? (
        <Alert variant="warning" role="status" id={warningId}>
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{notCheapestText(request.quotes ?? [], quote)}</AlertDescription>
        </Alert>
      ) : null}
      {reason ? (
        <FormField
          control={form.control}
          name="reason"
          label="Por que não escolheu o menor preço?"
          description="Escreva em poucas palavras. Fica guardado no pedido."
          render={({ field, controlProps }) => (
            <Textarea
              {...controlProps}
              {...field}
              aria-describedby={[controlProps["aria-describedby"], warningId].filter(Boolean).join(" ")}
              rows={2}
              onKeyDown={(event) => {
                if (event.key === "Enter") event.stopPropagation();
              }}
            />
          )}
        />
      ) : null}
      {isFree(face) ? (
        <>
          <FormField
            control={form.control}
            name="store_name"
            label="Loja"
            render={({ field, controlProps }) => (
              <NameInput
                {...controlProps}
                name={field.name}
                ref={field.ref}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                suggest={fetchStoreNames}
                suggestKey={procurementKeys.storeNames}
                canSuggest={canSuggestStores}
                placeholder="Ex.: Mercado Z"
                className="max-sm:h-11"
              />
            )}
          />
          <FormField
            control={form.control}
            name="amount"
            label="Valor da compra"
            description="O valor de toda a compra, não o preço de uma unidade."
            render={({ field, controlProps }) => (
              <MoneyInput
                {...controlProps}
                name={field.name}
                ref={field.ref}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
              />
            )}
          />
        </>
      ) : null}
      {isBuy(face) ? (
        <div className="grid gap-4 sm:grid-cols-2">
          <FormField
            control={form.control}
            name="bought_on"
            label="Data da compra"
            render={({ field, controlProps }) => (
              <DateInput {...controlProps} name={field.name} ref={field.ref} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
            )}
          />
          <FormField
            control={form.control}
            name="bought_by"
            label="Quem comprou"
            render={({ field, controlProps }) => (
              <NameInput
                {...controlProps}
                name={field.name}
                ref={field.ref}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                suggest={fetchPersonNames}
                suggestKey={procurementKeys.personNames}
                className="max-sm:h-11"
              />
            )}
          />
        </div>
      ) : null}
      {renderCategory && billable && isBuy(face) ? (
        <BillFields
          storeName={store}
          stock={stock.unit ? { unit: stock.unit, ordered: quantityText(request) } : null}
          renderCategory={renderCategory}
        />
      ) : null}
      {stock.isLoading && isBuy(face) ? (
        <div role="status" aria-busy="true">
          <span className="sr-only">Carregando…</span>
          <Skeleton className="h-64" />
        </div>
      ) : null}
      <div className="flex flex-col gap-1 text-sm text-muted-foreground">
        {isFree(face) && isBuy(face) ? <p>Sem cotação: não há preço de outras lojas para comparar.</p> : null}
        {approvalFrom !== null ? <p>{approvalFromLine(approvalFrom)}</p> : null}
        <p role={approvalFrom !== null || billable ? "status" : undefined}>{consequence}</p>
      </div>
      <StaleAlert message={stale.message} onRefresh={onRefresh} />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={form.formState.isSubmitting}>
          {BACK_LABEL}
        </Button>
        <SubmitButton ref={submitRef} pendingLabel={isBuy(face) ? "Marcando…" : "Escolhendo…"}>
          {isBuy(face) ? "Marcar compra" : request.task ? SEND_LABEL : "Escolher loja"}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function ChooseBuyDialog({
  request: live,
  quote: liveQuote = null,
  face,
  approvalFrom = null,
  open,
  renderCategory,
  receiptsActive = false,
  onOpenChange,
  onDone,
  onRefresh,
  onCloseAutoFocus,
}: {
  request: PurchaseRequest | null;
  quote?: Quote | null;
  face: BuyFace;
  approvalFrom?: number | null;
  open: boolean;
  renderCategory?: RenderCategory;
  receiptsActive?: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: (saved: PurchaseRequest, bill: Bought["bill"]) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const { request, quote } = useFrozenRequest(live, liveQuote, open);
  const me = useMe();
  const close = () => onOpenChange(false);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{request ? (approvalFrom !== null ? FREE_TITLE : buyTitle(request, quote, face)) : ""}</DialogTitle>
          <DialogDescription>{request ? requestSummary(request) : ""}</DialogDescription>
        </DialogHeader>
        {open && request ? (
          <BuyForm
            request={request}
            quote={quote}
            face={face}
            approvalFrom={approvalFrom}
            defaultBuyer={me.data?.name ?? ""}
            renderCategory={renderCategory}
            receiptsActive={receiptsActive}
            onClose={close}
            onRefresh={() => {
              close();
              onRefresh();
            }}
            onDone={(saved, bill) => {
              close();
              onDone?.(saved, bill);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
