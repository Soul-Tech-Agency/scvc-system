"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { ChevronDown, TriangleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useForm, useFormState, useWatch, type Control } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { NameInput } from "@/components/shared/name-input";
import { QuantityInput } from "@/components/shared/quantity-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { useMe } from "@/lib/account/queries";
import { isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  isEarlierRecordError,
  isFirstAnswerLost,
  useRegisterKey,
} from "@/lib/api/register-key";
import { isInvalidNumber } from "@/lib/form-schemas";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { DECIMAL_QUANTITY_MESSAGES } from "@/lib/units";
import { usePoliteText } from "@/lib/use-polite-text";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useReturnFocus } from "@/lib/use-return-focus";

import { procurementKeys } from "../api/keys";
import {
  REGISTER_PURCHASE_REQUEST_PATH,
  REGISTER_QUOTE_PATH,
  fetchStoreNames,
  useRegisterPurchaseRequest,
  useRegisterQuote,
  useRemoveQuote,
  useUpdateQuote,
  type PurchaseRequest,
  type Quote,
  type UpdateQuoteBody,
} from "../api/purchase-requests";
import { PURCHASE_UNITS, TEXT_MAX, lowestAnnouncement, perUnit, quantityText, requestSummary } from "../lib/labels";
import { quoteTotal } from "../lib/quote-total";
import type { RequestChange } from "../lib/request-changes";
import { useFrozenRequest } from "../lib/use-frozen-request";
import { quoteSchema, type QuoteInput, type QuoteValues } from "../schemas/procurement-schemas";
import { BACK_LABEL, CONFLICT_SHOWN, ChangedAlert, StaleAlert, useStaleError } from "./stale-alert";

export type QuoteTask = { id: string; title: string };

const LONG_TEXT_MAX = 2000;

const QUOTE_ERRORS: ApiErrorOptions<QuoteInput> = {
  fallback: "toast",
  codes: { ...CONFLICT_SHOWN, ...REGISTER_KEY_ERRORS },
};

const FIRST_QUOTE_ERRORS: ApiErrorOptions<QuoteInput> = {
  fallback: "toast",
  codes: { ...CONFLICT_SHOWN, ...REGISTER_KEY_ERRORS },
  fields: {
    quantity: "amount",
    unit: "amount",
    ...Object.fromEntries(
      (["store_name", "link", "model", "product_unit_price", "service_unit_price", "freight", "quantity", "notes"] as const).map(
        (name) => [`quote.${name}`, name],
      ),
    ),
  },
};

export const MARK_FELL = "Cotação corrigida. Como a loja ou o valor mudou, escolha de novo.";

type FormControl = Control<QuoteInput, unknown, QuoteValues>;

function cents(value: QuoteInput["product_unit_price"]): number {
  return value === null || isInvalidNumber(value) ? 0 : value;
}

function typedQuantity(value: QuoteInput["quantity"]): string | null {
  return typeof value === "string" && /[1-9]/.test(value) ? value : null;
}

function defaultsOf(request: PurchaseRequest | null, quote: Quote | null, task: QuoteTask | null): QuoteInput {
  return {
    item: request?.item ?? task?.title ?? "",
    amount: { quantity: request?.quantity ?? null, unit: request?.unit ?? null },
    store_name: quote?.store_name ?? "",
    link: quote?.link ?? "",
    model: quote?.model ?? "",
    product_unit_price: quote?.product_unit_price ?? null,
    service_unit_price: quote?.service_unit_price ?? null,
    freight: quote?.freight || null,
    quantity: quote?.quantity ?? null,
    notes: quote?.notes ?? "",
  };
}

const BLANK_PRICE = (
  <span className="flex items-start gap-1.5">
    <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warning" />
    <span>Este campo ficou em branco e será salvo como R$ 0,00.</span>
  </span>
);

function blankNote(saved: number | undefined, typed: QuoteInput["product_unit_price"]) {
  return saved !== undefined && saved > 0 && typed === null ? BLANK_PRICE : undefined;
}

function TotalLine({ control, id }: { control: FormControl; id: string }) {
  const [amount, own, product, service, freight] = useWatch({
    control,
    name: ["amount", "quantity", "product_unit_price", "service_unit_price", "freight"],
  });
  const productCents = cents(product);
  const serviceCents = cents(service);
  const freightCents = cents(freight);
  const quantity = typedQuantity(own) ?? typedQuantity(amount.quantity);
  const total = quantity === null ? null : quoteTotal(quantity, productCents, serviceCents, freightCents);
  const text = (productCents > 0 || serviceCents > 0) && total !== null ? `Total da loja: ${formatMoney(total)}` : "";
  const announced = usePoliteText(text);
  return (
    <div className="text-sm">
      <div id={id} className="flex flex-col gap-0.5">
        {text && quantity !== null ? (
          <>
            <span className="font-semibold tabular-nums">{text}</span>
            <span className="text-muted-foreground tabular-nums">
              {`${amount.unit ? quantityText({ quantity, unit: amount.unit }) : quantity} × (${formatMoney(productCents)} + ${formatMoney(serviceCents)})${freightCents > 0 ? ` + frete ${formatMoney(freightCents)}` : ""}`}
            </span>
          </>
        ) : null}
      </div>
      <p aria-live="polite" className="sr-only">
        {announced}
      </p>
    </div>
  );
}

function PriceField({
  control,
  name,
  label,
  unit,
  note,
  description,
  totalId,
}: {
  control: FormControl;
  name: "product_unit_price" | "service_unit_price" | "freight";
  label: string;
  unit?: string;
  note?: React.ReactNode;
  description?: string;
  totalId: string;
}) {
  const spoken = name === "service_unit_price" ? "Preço da mão de obra" : label;
  return (
    <FormField
      control={control}
      name={name}
      label={label}
      note={note}
      description={description}
      render={({ field, controlProps }) => (
        <MoneyInput
          {...controlProps}
          {...(unit ? { "aria-label": `${spoken}, ${unit}`, suffix: unit } : {})}
          aria-describedby={[controlProps["aria-describedby"], totalId].filter(Boolean).join(" ")}
          name={field.name}
          ref={field.ref}
          value={field.value}
          onChange={field.onChange}
          onBlur={field.onBlur}
        />
      )}
    />
  );
}

function ItemFields({ control }: { control: FormControl }) {
  return (
    <>
      <FormField
        control={control}
        name="item"
        label="O que comprar"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} className="max-sm:h-11" />
        )}
      />
      <FormField
        control={control}
        name="amount"
        label="Quantidade"
        render={({ field, controlProps, fieldState }) => (
          <QuantityInput
            {...controlProps}
            base="decimal"
            units={PURCHASE_UNITS}
            stackOnPhone
            name={field.name}
            ref={field.ref}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            unitInvalid={fieldState.error?.message === DECIMAL_QUANTITY_MESSAGES.unit}
          />
        )}
      />
    </>
  );
}

function MoreFields({ control, startOpen, children }: { control: FormControl; startOpen: boolean; children?: React.ReactNode }) {
  const [opened, setOpened] = useState(startOpen);
  const { errors } = useFormState({ control, name: ["quantity", "notes", "service_unit_price"] });
  const { unit } = useWatch({ control, name: "amount" });
  const open = opened || Boolean(errors.quantity || errors.notes || errors.service_unit_price);
  return (
    <Collapsible open={open} onOpenChange={setOpened}>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" className="-ml-3 h-11" aria-expanded={open}>
          <ChevronDown aria-hidden="true" className={open ? "rotate-180" : undefined} />
          Mais campos
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-4 pt-2">
        <FormField
          control={control}
          name="quantity"
          label="Quantidade nesta loja"
          description="Preencha só se for diferente, como em um kit."
          render={({ field, controlProps }) => (
            <QuantityInput
              {...controlProps}
              base="decimal"
              units={PURCHASE_UNITS.filter((option) => option.value === unit)}
              unitLabel="Unidade nesta loja"
              name={field.name}
              ref={field.ref}
              value={{ quantity: field.value, unit }}
              onChange={(next) => field.onChange(next.quantity)}
              onBlur={field.onBlur}
            />
          )}
        />
        {children}
        <FormField
          control={control}
          name="notes"
          label="Anotação"
          render={({ field, controlProps }) => (
            <Textarea
              {...controlProps}
              {...field}
              rows={2}
              maxLength={LONG_TEXT_MAX}
              onKeyDown={(event) => {
                if (event.key === "Enter") event.stopPropagation();
              }}
            />
          )}
        />
      </CollapsibleContent>
    </Collapsible>
  );
}

function changesOf(quote: Quote, values: QuoteValues): UpdateQuoteBody {
  const next = {
    store_name: values.store_name,
    link: values.link,
    model: values.model,
    product_unit_price: values.product_unit_price ?? 0,
    service_unit_price: values.service_unit_price ?? 0,
    freight: values.freight ?? 0,
    quantity: values.quantity,
    notes: values.notes,
  };
  return Object.fromEntries(Object.entries(next).filter(([name, value]) => value !== quote[name as keyof typeof next]));
}

function newQuoteBody(values: QuoteValues) {
  return {
    store_name: values.store_name,
    product_unit_price: values.product_unit_price ?? 0,
    service_unit_price: values.service_unit_price ?? 0,
    ...(values.link ? { link: values.link } : {}),
    ...(values.model ? { model: values.model } : {}),
    ...(values.freight ? { freight: values.freight } : {}),
    ...(values.quantity ? { quantity: values.quantity } : {}),
    ...(values.notes ? { notes: values.notes } : {}),
  };
}

type FormProps = {
  request: PurchaseRequest | null;
  quote: Quote | null;
  changes: readonly RequestChange[];
  marked: boolean;
  task: QuoteTask | null;
  onDone: (saved: PurchaseRequest, focusStore: string | null) => void;
  onKept: (saved: PurchaseRequest) => void;
  onClose: () => void;
  onRefresh: (keep: boolean) => void;
};

function QuoteForm({ request, quote, changes, marked, task, onDone, onKept, onClose, onRefresh }: FormProps) {
  const registerRequest = useRegisterPurchaseRequest(task?.id);
  const register = useRegisterQuote(request?.id ?? "");
  const update = useUpdateQuote(request?.id ?? "");
  const { renew: renewKey } = useRegisterKey(
    request ? REGISTER_QUOTE_PATH : REGISTER_PURCHASE_REQUEST_PATH,
    request?.id ?? task?.id,
  );
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const me = useMe();
  const canSuggest = useCan("quote:read");
  const stale = useStaleError({ notFoundToast: true, onNotFound: () => onRefresh(false), version: request?.version, keepsForm: true });
  const again = useRef(false);
  const repeatAnother = useRef(false);
  const [status, setStatus] = useState("");
  const totalId = useId();
  const form = useForm<QuoteInput, unknown, QuoteValues>({
    resolver: zodResolver(quoteSchema),
    mode: "onTouched",
    defaultValues: defaultsOf(request, quote, task),
    values: defaultsOf(request, quote, task),
    resetOptions: { keepDirtyValues: true },
  });
  const [amount, product, service] = useWatch({ control: form.control, name: ["amount", "product_unit_price", "service_unit_price"] });
  const unit = amount.unit ? perUnit(amount.unit) : undefined;
  const priced = cents(product) > 0 || cents(service) > 0;

  const requestId = request?.id;
  useEffect(() => {
    form.setFocus(requestId ? "store_name" : "item");
  }, [form, requestId]);

  const send = async <T,>(register: () => Promise<T>): Promise<T | null> => {
    try {
      const saved = await register();
      answerLost.current = false;
      return saved;
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return null;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && error.code === "conflict") {
        renewKey();
        answerLost.current = false;
      }
      if (request && isApiError(error) && isEarlierRecordError(error.code)) onRefresh(true);
      throw error;
    }
  };

  const registerFirst = async (values: QuoteValues) => {
    const saved = await send(() =>
      registerRequest.mutateAsync({
        task_id: task?.id,
        item: values.item,
        quantity: values.amount.quantity,
        unit: values.amount.unit,
        requested_by: me.data?.name ?? "",
        quote: newQuoteBody(values),
        answerLost: answerLost.current,
      }),
    );
    if (!saved) return;
    outcome.saved(saved.alreadySaved, "Cotação adicionada.");
    if (!outcome.hasLeft()) onDone(saved.request, null);
  };

  const onSubmit = async (values: QuoteValues) => {
    if (request && quote) {
      const body = changesOf(quote, values);
      if (Object.keys(body).length === 0) {
        onClose();
        return;
      }
      await stale.run(async () => {
        const saved = await update.mutateAsync({ quoteId: quote.id, body: { ...body, version: request.version } });
        notify.success(marked && saved.mark === null ? MARK_FELL : "Cotação corrigida.");
        onDone(saved, quote.id);
      });
      return;
    }
    if (!request) {
      await stale.run(() => registerFirst(values));
      return;
    }
    const keepOpen = again.current;
    again.current = false;
    repeatAnother.current = keepOpen;
    await stale.run(async () => {
      const result = await send(() =>
        register.mutateAsync({ ...newQuoteBody(values), version: request.version, answerLost: answerLost.current }),
      );
      if (!result) return;
      const { request: saved, alreadySaved } = result;
      if (!keepOpen || outcome.hasLeft()) {
        outcome.saved(alreadySaved, task ? "Cotação adicionada." : "Cotação registrada.");
        if (!outcome.hasLeft()) onDone(saved, saved.quotes?.at(-1)?.id ?? null);
        return;
      }
      if (alreadySaved) notify.info(ALREADY_SAVED_MESSAGE);
      onKept(saved);
      const lowest = lowestAnnouncement(saved.quotes ?? []);
      const done = alreadySaved ? ALREADY_SAVED_MESSAGE : `Cotação da ${values.store_name} registrada.`;
      setStatus([`${done} Formulário limpo.`, lowest].filter(Boolean).join(" "));
      form.reset(defaultsOf(request, null, task));
      form.setFocus("store_name");
    });
  };

  const labor = (
    <PriceField
      control={form.control}
      name="service_unit_price"
      label="Mão de obra"
      unit={unit}
      totalId={totalId}
      note={priced ? blankNote(quote?.service_unit_price, service) : undefined}
      description="Pode ficar em R$ 0,00 o que a loja não cobra. Informe pelo menos um dos dois."
    />
  );

  return (
    <Form
      form={form}
      onSubmit={onSubmit}
      apiErrors={request ? QUOTE_ERRORS : FIRST_QUOTE_ERRORS}
      warnOnLeave={false}
      className="gap-4"
    >
      <EarlierRecordActions
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
          again.current = repeatAnother.current;
        }}
      />
      {request ? null : <ItemFields control={form.control} />}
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
            canSuggest={canSuggest}
            placeholder="Ex.: Casa do Construtor"
            className="max-sm:h-11"
          />
        )}
      />
      <FormField
        control={form.control}
        name="link"
        label="Link"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} inputMode="url" autoComplete="off" maxLength={LONG_TEXT_MAX} className="max-sm:h-11" />
        )}
      />
      <FormField
        control={form.control}
        name="model"
        label="Produto ou modelo"
        render={({ field, controlProps }) => (
          <Input {...controlProps} {...field} autoComplete="off" maxLength={TEXT_MAX} className="max-sm:h-11" />
        )}
      />
      <PriceField
        control={form.control}
        name="product_unit_price"
        label="Preço por unidade"
        unit={unit}
        totalId={totalId}
        note={priced ? blankNote(quote?.product_unit_price, product) : undefined}
      />
      {task ? null : labor}
      <PriceField control={form.control} name="freight" label="Frete" totalId={totalId} />
      <MoreFields
        control={form.control}
        startOpen={Boolean(quote && (quote.quantity || quote.notes || (task && quote.service_unit_price > 0)))}
      >
        {task ? labor : null}
      </MoreFields>
      <TotalLine control={form.control} id={totalId} />
      <p role="status" className="sr-only">
        {status}
      </p>
      <ChangedAlert changes={changes} />
      <StaleAlert
        message={stale.message}
        onRefresh={() => {
          stale.reset();
          onRefresh(stale.isConflict);
        }}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={form.formState.isSubmitting} className="max-sm:h-11">
          {BACK_LABEL}
        </Button>
        {quote || !request ? null : (
          <SubmitButton
            variant="secondary"
            pendingLabel="Salvando…"
            onClick={() => {
              again.current = true;
            }}
            className="max-sm:h-11"
          >
            Salvar e adicionar outra
          </SubmitButton>
        )}
        <SubmitButton
          pendingLabel="Salvando…"
          onClick={() => {
            again.current = false;
          }}
          className="max-sm:h-11"
        >
          {quote ? "Salvar" : "Salvar cotação"}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function QuoteDialog({
  request: live,
  quote: liveQuote = null,
  marked = false,
  task = null,
  open,
  onOpenChange,
  onSaved,
  onRefresh,
  onCloseAutoFocus,
}: {
  request: PurchaseRequest | null;
  quote?: Quote | null;
  marked?: boolean;
  task?: QuoteTask | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSaved?: (saved: PurchaseRequest, quoteId: string | null) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const { request, quote, changes, keepWithNext, adopt } = useFrozenRequest(live, liveQuote, open);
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
          <DialogTitle>{quote ? "Corrigir cotação" : "Adicionar cotação"}</DialogTitle>
          <DialogDescription>{request ? requestSummary(request) : (task?.title ?? "")}</DialogDescription>
        </DialogHeader>
        {open && (request || task) ? (
          <QuoteForm
            request={request}
            quote={quote}
            changes={changes}
            marked={marked}
            task={task}
            onKept={adopt}
            onClose={close}
            onRefresh={(keep) => {
              if (keep) keepWithNext();
              else close();
              onRefresh();
            }}
            onDone={(saved, quoteId) => {
              close();
              onSaved?.(saved, quoteId);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}

export function RemoveQuoteDialog({
  request: live,
  quote: liveQuote,
  open,
  onOpenChange,
  onRemoved,
  onRefresh,
  onCloseAutoFocus,
}: {
  request: PurchaseRequest;
  quote: Quote | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: (saved: PurchaseRequest) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const { request, quote } = useFrozenRequest(live, liveQuote, open);
  const remove = useRemoveQuote(request.id);
  const last = (request.quotes?.length ?? 0) === 1;
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
      title={quote ? `Remover a cotação (${quote.store_name})?` : ""}
      description={[
        "Ela sai do pedido e o total das outras lojas continua o mesmo. O histórico guarda o que foi removido. Esta ação não pode ser desfeita.",
        last ? "Este é o último: o pedido volta para Aguardando." : null,
      ]
        .filter(Boolean)
        .join(" ")}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      cancelLabel={BACK_LABEL}
      codes={["purchase_request_choice_made", "purchase_request_bought", "purchase_request_canceled"]}
      blockingCodes={{ conflict: null }}
      onError={(error) => {
        if (isApiError(error) && (error.status === 404 || error.code === "conflict")) onRefresh();
      }}
      onConfirm={async () => {
        if (!quote) return;
        const saved = await remove.mutateAsync({ quoteId: quote.id, version: request.version });
        notify.success("Cotação removida.");
        onRemoved(saved);
      }}
    />
  );
}
