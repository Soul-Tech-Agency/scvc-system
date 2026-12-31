"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { TriangleAlert } from "lucide-react";
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useForm, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { QuantityInput } from "@/components/shared/quantity-input";
import { INPUT_UNDO_TEXTS } from "@/components/shared/reverse-movement-dialog";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { afterPointerRelease } from "@/lib/after-pointer-release";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import type { NumberFieldValue } from "@/lib/form-schemas";
import { formatDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { productUnitSymbol } from "@/lib/units";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import {
  RECEIVE_INPUT_PATH,
  inputPurchaseQueryOptions,
  useReceiveInput,
  type InputPurchase,
} from "../api/input-purchases";
import { itemNames, lineOf, quantityText } from "../lib/input-delivery";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import {
  excessOf,
  isCompleteDate,
  receiveInputSchema,
  type ReceivableLine,
  type ReceiveInputInput,
  type ReceiveInputValues,
} from "../schemas/receive-input-schema";
import { Footer, FormDialog } from "./card-entry-dialogs";
import { RefreshAlert } from "./detail-parts";

export const RECEIVE_TEXTS = {
  title: "Receber",
  description: "Confira o que chegou. Deixe em branco o que não veio.",
  date: "Data do recebimento",
  fill: "Chegou tudo o que falta",
  filled: "Quantidades preenchidas.",
  quantity: "Chegou agora",
  reason: "Motivo",
  submit: "Registrar recebimento",
  sending: "Registrando…",
  saved: "Recebimento registrado.",
  excess: (quantity: string) =>
    `A mais do que foi comprado: ${quantity}. Entra no estoque sem custo, porque não foi cobrado. Se a quantidade da compra foi digitada errada, estorne a compra e registre de novo.`,
  closed: (day: string) =>
    `O que faltava deste item foi encerrado em ${day}. Se ele chegou, reabra antes, para entrar com o custo.`,
  early: (day: string) => `A data é antes da compra (${day}). Confira.`,
};

const REREAD_CODES = ["conflict", "input_item_closed", "input_purchase_not_waiting"];

function closingOf(purchase: InputPurchase, line: number) {
  return (purchase.closings ?? []).findLast((closing) => closing.line === line && !closing.reopened);
}

function receivableLines(purchase: InputPurchase): ReceivableLine[] {
  return purchase.items.map((item, index) => {
    const line = lineOf(item, index);
    return {
      line,
      missing: item.missing_quantity ?? 0,
      isOpen: productUnitSymbol(item.product_unit) !== null && closingOf(purchase, line) === undefined,
    };
  });
}

function canBeReceived(purchase: InputPurchase): boolean {
  return (
    purchase.awaits_delivery === true &&
    purchase.status === "registered" &&
    !purchase.undone &&
    purchase.version !== undefined &&
    receivableLines(purchase).some((line) => line.isOpen)
  );
}

function goToNextField(event: KeyboardEvent<HTMLInputElement>) {
  if (event.key !== "Enter") return;
  event.preventDefault();
  const fields = [...(event.currentTarget.form?.querySelectorAll<HTMLElement>("input, textarea") ?? [])];
  fields[fields.indexOf(event.currentTarget) + 1]?.focus();
}

const nextField = { enterKeyHint: "next", onKeyDown: goToNextField } as const;

function Warning({ text }: { text: string | null }) {
  return (
    <div role="status">
      {text ? (
        <p className="flex items-start gap-2 text-sm">
          <TriangleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-warning" />
          {text}
        </p>
      ) : null}
    </div>
  );
}

function EarlierReceipts({ purchase, line, unit }: { purchase: InputPurchase; line: number; unit: string | null }) {
  const earlier = (purchase.receipts ?? []).flatMap((receipt) => {
    const item = receipt.undone ? undefined : receipt.items.find((each) => each.line === line);
    if (!item) return [];
    const parts = [formatDate(receipt.received_on), quantityText(item.quantity, unit), receipt.received_by_name];
    return [{ id: receipt.id, text: `Já recebido: ${parts.filter(Boolean).join(" · ")}` }];
  });
  if (earlier.length === 0) return null;
  return (
    <ul className="text-sm">
      {earlier.map(({ id, text }) => (
        <li key={id}>{text}</li>
      ))}
    </ul>
  );
}

function ReceiveForm({
  receive,
  purchase: given,
  onDone,
  onCancel,
}: {
  receive: ReturnType<typeof useReceiveInput>;
  purchase: InputPurchase;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const { renew: renewKey } = useRegisterKey(RECEIVE_INPUT_PATH, given.id);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const refusedRef = useRef<HTMLDivElement>(null);
  const headingId = useId();
  const [purchase, setPurchase] = useState(given);
  const [today] = useState(() => todayInBrasilia());
  const [left, setLeft] = useState<NumberFieldValue[]>([]);
  const [filled, setFilled] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  const lines = useMemo(() => receivableLines(purchase), [purchase]);
  const schema = useMemo(() => receiveInputSchema(today, lines), [today, lines]);
  const form = useForm<ReceiveInputInput, unknown, ReceiveInputValues>({
    resolver: zodResolver(schema),
    defaultValues: { date: today, quantities: given.items.map(() => null), reason: "" },
  });
  const { isSubmitted } = form.formState;
  const date = useWatch({ control: form.control, name: "date" });
  const names = itemNames(purchase.items);
  const hasExcess = lines.some((line, index) => excessOf(left[index], line) > 0);
  const firstOpen = lines.findIndex((line) => line.isOpen);
  const apiErrors: ApiErrorOptions<ReceiveInputInput> = {
    codes: {
      ...REGISTER_KEY_ERRORS,
      [PERIOD_CLOSED]: "date",
      conflict: "none",
      input_item_closed: "none",
      input_purchase_not_waiting: "none",
      forbidden: "alert",
      not_found: "alert",
    },
    fields: { received_on: "date", items: `quantities.${Math.max(firstOpen, 0)}`, excess_reason: "reason" },
  };

  const readTyped = () => setLeft([...form.getValues("quantities")]);
  const revalidate = () => {
    if (isSubmitted) void form.trigger();
  };

  const fill = () => {
    lines.forEach(({ missing, isOpen }, index) => {
      if (isOpen && missing > 0) form.setValue(`quantities.${index}`, missing, { shouldDirty: true });
    });
    readTyped();
    revalidate();
    setFilled(true);
  };

  useEffect(() => {
    if (refused !== null) refusedRef.current?.focus();
  }, [refused]);

  const refresh = async () => {
    try {
      const fresh = await queryClient.fetchQuery({ ...inputPurchaseQueryOptions(given.id), staleTime: 0 });
      if (!canBeReceived(fresh)) return onCancel();
      setPurchase(fresh);
      setRefused(null);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const onSubmit = async (body: ReceiveInputValues) => {
    setRefused(null);
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await receive.mutateAsync({
        purchaseId: given.id,
        answerLost: answerLost.current,
        version: purchase.version ?? 0,
        ...body,
      }));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && REREAD_CODES.includes(error.code)) {
        renewKey();
        answerLost.current = false;
        setRefused(error.code === "conflict" ? INPUT_UNDO_TEXTS.changed : error.message);
      }
      throw error;
    }
    outcome.saved(alreadySaved, RECEIVE_TEXTS.saved);
    if (!outcome.hasLeft()) onDone();
  };

  return (
    <Form
      form={form}
      onSubmit={onSubmit}
      onSubmitCapture={readTyped}
      apiErrors={apiErrors}
      warnOnLeave={false}
      className="gap-6"
    >
      {refused === null ? null : <RefreshAlert alertRef={refusedRef} message={refused} onRefresh={() => void refresh()} />}
      <EarlierRecordActions
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
        }}
      />
      <div className="flex flex-col gap-2">
        <FormField
          control={form.control}
          name="date"
          label={RECEIVE_TEXTS.date}
          render={({ field, controlProps }) => <DateInput {...controlProps} {...field} {...nextField} />}
        />
        <Warning
          text={
            isCompleteDate(date) && date < purchase.purchased_on
              ? RECEIVE_TEXTS.early(formatDate(purchase.purchased_on))
              : null
          }
        />
      </div>
      {lines.some(({ missing, isOpen }) => isOpen && missing > 0) ? (
        <Button type="button" variant="outline" className="w-full max-md:h-11" onClick={fill}>
          {RECEIVE_TEXTS.fill}
        </Button>
      ) : null}
      <p role="status" className="sr-only">
        {filled ? RECEIVE_TEXTS.filled : ""}
      </p>
      <ul className="flex flex-col gap-6">
        {purchase.items.map((item, index) => {
          const line = lines[index];
          const unit = productUnitSymbol(item.product_unit);
          const closing = closingOf(purchase, line.line);
          const excess = excessOf(left[index], line);
          const labelId = `${headingId}-${line.line}`;
          return (
            <li key={line.line}>
              <div role="group" aria-labelledby={labelId} className="flex flex-col gap-2 wrap-anywhere">
                <h3 id={labelId} className="font-medium">
                  {names[index]}
                </h3>
                <p className="text-sm tabular-nums">
                  {`Comprado ${quantityText(item.quantity, item.product_unit)} · Recebido ${quantityText(item.received_quantity ?? 0, item.product_unit)}`}
                </p>
                {closing ? <p className="text-sm">{RECEIVE_TEXTS.closed(formatDate(closing.closed_at))}</p> : null}
                {line.isOpen && unit ? (
                  <FormField
                    control={form.control}
                    name={`quantities.${index}`}
                    label={
                      <>
                        {RECEIVE_TEXTS.quantity}
                        <span className="sr-only">{`, ${names[index]}`}</span>
                      </>
                    }
                    note={
                      <span className="text-foreground tabular-nums">
                        {`Falta ${quantityText(line.missing, item.product_unit)}`}
                      </span>
                    }
                    render={({ field, controlProps }) => (
                      <QuantityInput
                        {...controlProps}
                        {...field}
                        {...nextField}
                        aria-required={undefined}
                        unit={unit}
                        onChange={(next) => {
                          field.onChange(next);
                          revalidate();
                        }}
                        onBlur={() => {
                          field.onBlur();
                          afterPointerRelease(readTyped);
                        }}
                      />
                    )}
                  />
                ) : null}
                <Warning text={excess > 0 ? RECEIVE_TEXTS.excess(quantityText(excess, item.product_unit)) : null} />
                <EarlierReceipts purchase={purchase} line={line.line} unit={item.product_unit} />
              </div>
            </li>
          );
        })}
      </ul>
      {hasExcess ? (
        <FormField
          control={form.control}
          name="reason"
          label={RECEIVE_TEXTS.reason}
          render={({ field, controlProps }) => <Textarea {...controlProps} {...field} />}
        />
      ) : null}
      <Footer onCancel={onCancel} submit={RECEIVE_TEXTS.submit} pending={RECEIVE_TEXTS.sending} />
    </Form>
  );
}

export function ReceiveInput({
  purchase,
  onReceived,
  onCloseAutoFocus,
}: {
  purchase: InputPurchase;
  onReceived: () => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const canReceive = useCan("input_receipt:create");
  const receive = useReceiveInput();
  const [open, setOpen] = useState(false);
  if (!canReceive || !canBeReceived(purchase)) return null;
  const isMissing = purchase.items.some((item) => (item.missing_quantity ?? 0) > 0);
  return (
    <>
      <Button
        type="button"
        variant={isMissing ? "default" : "outline"}
        className="self-start max-md:h-11 max-sm:w-full"
        onClick={() => setOpen(true)}
      >
        {RECEIVE_TEXTS.title}
      </Button>
      <FormDialog
        title={RECEIVE_TEXTS.title}
        description={RECEIVE_TEXTS.description}
        pending={receive.isPending}
        open={open}
        onOpenChange={setOpen}
        onCloseAutoFocus={onCloseAutoFocus}
      >
        <ReceiveForm
          receive={receive}
          purchase={purchase}
          onDone={() => {
            onReceived();
            setOpen(false);
          }}
          onCancel={() => setOpen(false)}
        />
      </FormDialog>
    </>
  );
}
