"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Info } from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState, type FormEvent } from "react";
import { useForm, useFormState, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { PRODUCTS_NO_PERMISSION, ProductCombobox } from "@/components/shared/product-combobox";
import { SubmitButton } from "@/components/shared/submit-button";
import { TimeInput } from "@/components/shared/time-input";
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
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { GRAIN_CATEGORY } from "@/lib/product-categories";
import { productKeys } from "@/lib/records/products";
import { useReturnFocus } from "@/lib/use-return-focus";

import {
  boardPriceListQueryOptions,
  inEffectParams,
  useRegisterBoardPrice,
  type BoardPrice,
} from "../api/board-prices";
import { brasiliaParts, instantMoment, isTime, momentOf, startOfMinute } from "../lib/moment";
import { usePoliteText } from "../lib/use-polite-text";
import {
  boardPriceFormSchema,
  calendarDateOf,
  type BoardPriceFormInput,
  type BoardPriceFormValues,
} from "../schemas/board-price-schema";
import { InfoNotice } from "./detail-parts";

export const BOARD_PRICE_TEXTS = {
  title: "Lançar lousa",
  description: "O preço novo vale a partir da hora abaixo.",
  product: "Produto",
  price: "Preço por saca",
  per: "por saca",
  from: "Vale a partir de",
  date: "Data",
  time: "Hora",
  submit: "Lançar lousa",
  another: "Lançar e adicionar outra",
  pending: "Lançando…",
  done: "Lousa lançada.",
  cleared: "Lousa lançada. Formulário limpo.",
  none: "Ainda não há lousa deste produto.",
  past: "Este preço vale a partir de um horário que já passou. As compras e vendas já feitas continuam com o preço que usaram.",
  waiting:
    "As vendas sem preço feitas a partir do momento desta lousa passam a ter preço: as feitas a produtores e as de contrato pela lousa do dia. As outras não mudam.",
  changeTime: "Mude a hora.",
};

const API_ERRORS: ApiErrorOptions<BoardPriceFormInput> = {
  codes: {
    board_price_exists: "time",
    product_not_grain: "product",
    not_found: "alert",
    network: "alert",
  },
  fields: {
    product_id: "product",
    price_per_sack: "price",
    effective_at: "time",
  },
};

function currentTime(): number {
  return Date.now();
}

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

function sinceText(effectiveAt: string, today: string): string {
  const { date, time } = brasiliaParts(effectiveAt);
  return date === today ? `as ${time}` : `${formatCalendarDate(date)} às ${time}`;
}

export function currentPriceLine(entry: BoardPrice | null, price: number | null, today: string): string {
  if (!entry) return BOARD_PRICE_TEXTS.none;
  const base = `Agora vale ${formatMoney(entry.price_per_sack)} desde ${sinceText(entry.effective_at, today)}.`;
  if (price === null || price <= 0) return base;
  const change = price - entry.price_per_sack;
  return `${base} A mudança é de ${change > 0 ? "+" : ""}${formatMoney(change)}.`;
}

function nowDefaults(product: string | null): BoardPriceFormInput {
  const { date, time } = brasiliaParts(new Date());
  return { product, price: null, date, time };
}

function CurrentPrice({ id, text }: { id: string; text: string }) {
  const polite = usePoliteText(text);
  return (
    <>
      <p id={id} className="text-sm text-muted-foreground tabular-nums">
        {text}
      </p>
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

function BoardPriceForm({
  register,
  productId,
  onPosted,
  onClose,
}: {
  register: ReturnType<typeof useRegisterBoardPrice>;
  productId: string | null;
  onPosted: (entry: BoardPrice) => void;
  onClose: () => void;
}) {
  const queryClient = useQueryClient();
  const lineId = useId();
  const canReadProducts = useCan("product:read");
  const canReadPrices = useCan("board_price:read");
  const [openedAt, setOpenedAt] = useState(() => startOfMinute(Date.now()));
  const schema = useMemo(() => boardPriceFormSchema(currentTime), []);
  const form = useForm<BoardPriceFormInput, unknown, BoardPriceFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: nowDefaults(productId),
  });
  const another = useRef(false);
  const cleared = useRef(false);
  const [announcement, setAnnouncement] = useState("");
  const values = useWatch({ control: form.control });
  const { isSubmitting } = useFormState({ control: form.control });
  const product = values.product ?? null;
  const today = brasiliaParts(new Date(openedAt)).date;
  const inEffect = useQuery({
    ...boardPriceListQueryOptions(inEffectParams(instantMoment(openedAt))),
    enabled: canReadPrices && product !== null,
  });
  const current = product ? (inEffect.data?.data.find((entry) => entry.product_id === product) ?? null) : null;
  const price = typeof values.price === "number" ? values.price : null;
  const date = calendarDateOf(values.date ?? "");
  const time = (values.time ?? "").trim();
  const typedMoment = date && isTime(time) ? momentOf(date, time) : null;
  const past = typedMoment !== null && typedMoment < openedAt;
  const blocked = !canReadProducts;

  useEffect(() => {
    form.setFocus(productId ? "price" : "product");
  }, [form, productId]);

  useEffect(() => {
    if (isSubmitting || !cleared.current) return;
    cleared.current = false;
    setAnnouncement(BOARD_PRICE_TEXTS.cleared);
    form.setFocus("product");
  }, [isSubmitting, form]);

  const onSubmit = async (valid: BoardPriceFormValues) => {
    const keepGoing = another.current;
    another.current = false;
    let entry: BoardPrice;
    try {
      entry = await register.mutateAsync(valid);
    } catch (error) {
      if (isApiError(error) && error.status === 404) {
        void queryClient.invalidateQueries({ queryKey: productKeys.all });
      }
      throw error;
    }
    notify.success(BOARD_PRICE_TEXTS.done);
    onPosted(entry);
    if (!keepGoing) {
      onClose();
      return;
    }
    setOpenedAt(startOfMinute(Date.now()));
    form.reset(nowDefaults(null));
    setAnnouncement("");
    cleared.current = true;
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <p aria-live="polite" className="sr-only">
        {announcement}
      </p>
      <InfoNotice messages={blocked ? [PRODUCTS_NO_PERMISSION] : []} />
      <FormField
        control={form.control}
        name="product"
        label={BOARD_PRICE_TEXTS.product}
        render={({ field, controlProps }) => (
          <ProductCombobox
            {...controlProps}
            ref={field.ref}
            category={GRAIN_CATEGORY}
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      <div className="flex flex-col gap-2">
        <FormField
          control={form.control}
          name="price"
          label={BOARD_PRICE_TEXTS.price}
          render={({ field, controlProps }) => (
            <MoneyInput
              {...controlProps}
              aria-describedby={
                [controlProps["aria-describedby"], product ? lineId : null].filter(Boolean).join(" ") || undefined
              }
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
              suffix={BOARD_PRICE_TEXTS.per}
            />
          )}
        />
        {product && canReadPrices && !inEffect.isPending ? (
          <CurrentPrice id={lineId} text={currentPriceLine(current, price, today)} />
        ) : null}
      </div>
      <FieldSet className="min-w-0 gap-2">
        <FieldLegend variant="label">{BOARD_PRICE_TEXTS.from}</FieldLegend>
        <div className="grid grid-cols-1 gap-3 *:min-w-0 sm:grid-cols-2">
          <FormField
            control={form.control}
            name="date"
            label={BOARD_PRICE_TEXTS.date}
            hideLabel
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
            name="time"
            label={BOARD_PRICE_TEXTS.time}
            hideLabel
            errorHint={(type) => (type === "board_price_exists" ? BOARD_PRICE_TEXTS.changeTime : null)}
            render={({ field, controlProps }) => (
              <TimeInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
                onBlur={field.onBlur}
                className="max-md:h-11"
              />
            )}
          />
        </div>
      </FieldSet>
      {past ? (
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{BOARD_PRICE_TEXTS.past}</AlertDescription>
        </Alert>
      ) : null}
      <p className="text-sm text-muted-foreground">{BOARD_PRICE_TEXTS.waiting}</p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <Button
          type="button"
          variant="secondary"
          disabled={blocked}
          onClick={(event) => {
            another.current = true;
            event.currentTarget.form?.requestSubmit();
          }}
        >
          {BOARD_PRICE_TEXTS.another}
        </Button>
        <SubmitButton
          pendingLabel={BOARD_PRICE_TEXTS.pending}
          disabled={blocked}
          onClick={() => {
            another.current = false;
          }}
        >
          {BOARD_PRICE_TEXTS.submit}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export type BoardPriceDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  productId?: string | null;
  onPosted?: (entry: BoardPrice) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function BoardPriceDialog({
  open,
  onOpenChange,
  productId = null,
  onPosted,
  onCloseAutoFocus,
}: BoardPriceDialogProps) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const register = useRegisterBoardPrice();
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
    <Dialog open={open} onOpenChange={changeOpen}>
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
        <DialogHeader>
          <DialogTitle>{BOARD_PRICE_TEXTS.title}</DialogTitle>
          <DialogDescription>{BOARD_PRICE_TEXTS.description}</DialogDescription>
        </DialogHeader>
        <BoardPriceForm
          key={`${opening}-${productId ?? "none"}`}
          register={register}
          productId={productId}
          onPosted={(entry) => onPosted?.(entry)}
          onClose={() => onOpenChange(false)}
        />
      </DialogContent>
    </Dialog>
  );
}
