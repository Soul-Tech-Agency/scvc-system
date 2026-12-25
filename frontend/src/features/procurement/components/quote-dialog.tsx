"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { TriangleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type FormEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { NameInput } from "@/components/shared/name-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { isInvalidNumber } from "@/lib/form-schemas";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { procurementKeys } from "../api/keys";
import {
  fetchStoreNames,
  useRegisterQuote,
  useRemoveQuote,
  useUpdateQuote,
  type PurchaseRequest,
  type Quote,
  type UpdateQuoteBody,
} from "../api/purchase-requests";
import { lowestAnnouncement, perUnit, quantityText, requestSummary } from "../lib/labels";
import { quoteTotal } from "../lib/quote-total";
import { quoteSchema, type QuoteInput, type QuoteValues } from "../schemas/procurement-schemas";
import { BACK_LABEL, StaleAlert, useStaleError } from "./stale-alert";

export type QuoteRequest = Pick<PurchaseRequest, "id" | "number" | "item" | "quantity" | "unit" | "version">;

const API_ERRORS: ApiErrorOptions<QuoteInput> = { fallback: "toast" };

const EMPTY: QuoteInput = { store_name: "", product_unit_price: null, service_unit_price: null };

function cents(value: QuoteInput["product_unit_price"]): number {
  return value === null || isInvalidNumber(value) ? 0 : value;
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

function TotalLine({ request, control, id }: { request: QuoteRequest; control: ReturnType<typeof useForm<QuoteInput, unknown, QuoteValues>>["control"]; id: string }) {
  const [product, service] = useWatch({ control, name: ["product_unit_price", "service_unit_price"] });
  const productCents = cents(product);
  const serviceCents = cents(service);
  const total = quoteTotal(request.quantity, productCents, serviceCents);
  const visible = (productCents > 0 || serviceCents > 0) && total !== null;
  return (
    <div id={id} className="flex flex-col gap-0.5 text-sm">
      {visible ? (
        <>
          <span className="font-semibold tabular-nums">{`Total da loja: ${formatMoney(total)}`}</span>
          <span className="text-muted-foreground tabular-nums">
            {`${quantityText(request)} × (${formatMoney(productCents)} + ${formatMoney(serviceCents)})`}
          </span>
        </>
      ) : null}
    </div>
  );
}

function QuoteForm({
  request,
  quote,
  onDone,
  onClose,
  onRefresh,
}: {
  request: QuoteRequest;
  quote: Quote | null;
  onDone: (saved: PurchaseRequest, focusStore: string | null) => void;
  onClose: () => void;
  onRefresh: () => void;
}) {
  const register = useRegisterQuote(request.id);
  const update = useUpdateQuote(request.id);
  const canSuggest = useCan("quote:read");
  const stale = useStaleError({ notFoundToast: true, onNotFound: onRefresh });
  const again = useRef(false);
  const [status, setStatus] = useState("");
  const [version, setVersion] = useState(request.version);
  const totalId = useId();
  const unit = perUnit(request.unit);
  const form = useForm<QuoteInput, unknown, QuoteValues>({
    resolver: zodResolver(quoteSchema),
    mode: "onTouched",
    defaultValues: quote
      ? { store_name: quote.store_name, product_unit_price: quote.product_unit_price, service_unit_price: quote.service_unit_price }
      : EMPTY,
  });

  const [product, service] = useWatch({ control: form.control, name: ["product_unit_price", "service_unit_price"] });
  const priced = cents(product) > 0 || cents(service) > 0;

  useEffect(() => {
    form.setFocus("store_name");
  }, [form]);

  const onSubmit = async (values: QuoteValues) => {
    const product = values.product_unit_price ?? 0;
    const service = values.service_unit_price ?? 0;
    if (quote) {
      const body: UpdateQuoteBody = {
        ...(values.store_name !== quote.store_name ? { store_name: values.store_name } : {}),
        ...(product !== quote.product_unit_price ? { product_unit_price: product } : {}),
        ...(service !== quote.service_unit_price ? { service_unit_price: service } : {}),
      };
      if (Object.keys(body).length === 0) {
        onClose();
        return;
      }
      await stale.run(async () => {
        const saved = await update.mutateAsync({ quoteId: quote.id, body: { ...body, version } });
        notify.success("Cotação corrigida.");
        onDone(saved, quote.id);
      });
      return;
    }
    const keepOpen = again.current;
    again.current = false;
    await stale.run(async () => {
      const saved = await register.mutateAsync({
        store_name: values.store_name,
        product_unit_price: product,
        service_unit_price: service,
        version,
      });
      if (!keepOpen) {
        notify.success("Cotação registrada.");
        onDone(saved, saved.quotes?.at(-1)?.id ?? null);
        return;
      }
      setVersion(saved.version);
      const lowest = lowestAnnouncement(saved.quotes ?? []);
      setStatus(
        [`Cotação da ${values.store_name} registrada. Formulário limpo.`, lowest].filter(Boolean).join(" "),
      );
      form.reset(EMPTY);
      form.setFocus("store_name");
    });
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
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
        name="product_unit_price"
        label="Preço do produto"
        note={priced ? blankNote(quote?.product_unit_price, product) : undefined}
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            aria-label={`Preço do produto, ${unit}`}
            aria-describedby={[controlProps["aria-describedby"], totalId].filter(Boolean).join(" ")}
            name={field.name}
            ref={field.ref}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            suffix={unit}
          />
        )}
      />
      <FormField
        control={form.control}
        name="service_unit_price"
        label="Mão de obra"
        note={priced ? blankNote(quote?.service_unit_price, service) : undefined}
        description="Pode ficar em R$ 0,00 o que a loja não cobra. Informe pelo menos um dos dois."
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            aria-label={`Preço da mão de obra, ${unit}`}
            aria-describedby={[controlProps["aria-describedby"], totalId].filter(Boolean).join(" ")}
            name={field.name}
            ref={field.ref}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            suffix={unit}
          />
        )}
      />
      <TotalLine request={request} control={form.control} id={totalId} />
      <p role="status" className="sr-only">
        {status}
      </p>
      <StaleAlert message={stale.message} onRefresh={onRefresh} />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={form.formState.isSubmitting} className="max-sm:h-11">
          {BACK_LABEL}
        </Button>
        {quote ? null : (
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
  request,
  quote = null,
  open,
  onOpenChange,
  onSaved,
  onRefresh,
  onCloseAutoFocus,
}: {
  request: QuoteRequest | null;
  quote?: Quote | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onSaved?: (saved: PurchaseRequest, quoteId: string | null) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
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
          <DialogDescription>{request ? requestSummary(request) : ""}</DialogDescription>
        </DialogHeader>
        {open && request ? (
          <QuoteForm
            request={request}
            quote={quote}
            onClose={close}
            onRefresh={() => {
              close();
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
  request,
  quote,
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
  const remove = useRemoveQuote(request.id);
  const last = (request.quotes?.length ?? 0) === 1;
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
      title={quote ? `Remover a cotação da ${quote.store_name}?` : ""}
      description={[
        "Ela sai do pedido e o total das outras lojas continua o mesmo. O histórico guarda o que foi removido. Esta ação não pode ser desfeita.",
        last ? "Este é o último: o pedido volta para Aguardando." : null,
      ]
        .filter(Boolean)
        .join(" ")}
      confirmLabel="Remover"
      pendingLabel="Removendo…"
      cancelLabel={BACK_LABEL}
      codes={["conflict", "purchase_request_choice_made", "purchase_request_bought", "purchase_request_canceled"]}
      onError={(error) => {
        if (isApiError(error) && error.status === 404) onRefresh();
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
