"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { RadioField } from "@/components/shared/radio-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import {
  REGISTER_KEY_ERRORS,
  isEarlierRecordError,
  isFirstAnswerLost,
  useRegisterKeys,
} from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useReturnFocus } from "@/lib/use-return-focus";

import { cardBillQueryOptions, type CardBill, type CardBillLine } from "../api/card-bills";
import {
  CARD_CHARGE_PATH,
  CARD_REFUND_PATH,
  CARRY_CARD_BILL_PATH,
  useCarryCardBill,
  useMoveCardEntry,
  useRegisterCharge,
  useRegisterRefund,
  useReverseCardEntry,
} from "../api/card-entries";
import { billTitle } from "../lib/card-bill-texts";
import {
  CARD_ENTRY_TEXTS,
  CHARGE_KINDS,
  carriedDoneText,
  chargeDoneText,
  moveDescription,
  moveTitle,
  movedText,
  refundDoneText,
  refundOfText,
  reverseDescription,
  reverseTitle,
  toCarryText,
} from "../lib/card-entry-texts";
import { isNotFound } from "../lib/page-errors";
import { cardBillPath, cardBillsPath } from "../lib/paths";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import {
  carrySchema,
  chargeSchema,
  refundSchema,
  type CarryInput,
  type CarryValues,
  type ChargeInput,
  type ChargeValues,
  type RefundInput,
  type RefundValues,
} from "../schemas/card-entry-schema";
import { CardPurchasePreview } from "./card-purchase-preview";
import { CategorySelect } from "./category-select";
import { RefreshAlert } from "./detail-parts";

export const SHARED_CODES = {
  not_found: "alert",
  forbidden: "alert",
  network: "alert",
  card_removed: "alert",
  [PERIOD_CLOSED]: "alert",
  ...REGISTER_KEY_ERRORS,
} as const;

const CHARGE_ERRORS: ApiErrorOptions<ChargeInput> = {
  codes: { ...SHARED_CODES, card_before_start: "date", category_kind_mismatch: "category" },
  fields: { amount: "amount", occurred_on: "date", description: "description", category_id: "category" },
};

const REFUND_ERRORS: ApiErrorOptions<RefundInput> = {
  codes: {
    ...SHARED_CODES,
    card_before_start: "date",
    card_refund_over_purchase: "amount",
    category_kind_mismatch: "category",
  },
  fields: { amount: "amount", refunded_on: "date", category_id: "category" },
};

const CARRY_ERRORS: ApiErrorOptions<CarryInput> = {
  codes: { ...SHARED_CODES, conflict: "none", card_bill_open: "alert" },
  fields: { parts: "parts" },
};

export type DialogProps = {
  companyId: string | undefined;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function FormDialog({
  title,
  description,
  pending,
  titleRef,
  open,
  onOpenChange,
  onCloseAutoFocus,
  children,
}: {
  title: string;
  description: ReactNode;
  pending: boolean;
  titleRef?: RefObject<HTMLHeadingElement | null>;
  children: ReactNode;
} & Pick<DialogProps, "open" | "onOpenChange" | "onCloseAutoFocus">) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="grid-cols-[minmax(0,1fr)] sm:max-w-lg"
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          if (!titleRef) return;
          event.preventDefault();
          titleRef.current?.focus();
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle
            ref={titleRef}
            tabIndex={titleRef ? -1 : undefined}
            className="rounded-sm focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none"
          >
            {title}
          </DialogTitle>
          <DialogDescription className="wrap-anywhere">{description}</DialogDescription>
        </DialogHeader>
        {children}
      </DialogContent>
    </Dialog>
  );
}

export function Footer({
  onCancel,
  submit,
  pending,
  disabled,
}: {
  onCancel: () => void;
  submit: string;
  pending: string;
  disabled?: boolean;
}) {
  return (
    <DialogFooter>
      <Button type="button" variant="outline" onClick={onCancel}>
        {CANCEL_LABEL}
      </Button>
      <SubmitButton pendingLabel={pending} disabled={disabled}>
        {submit}
      </SubmitButton>
    </DialogFooter>
  );
}

type CardRef = { id: string; name: string };
type FormProps = { companyId: string | undefined; onSaved: () => void; onCancel: () => void };

function ChargeForm({
  card,
  register,
  companyId,
  onSaved,
  onCancel,
}: { card: CardRef; register: ReturnType<typeof useRegisterCharge> } & FormProps) {
  const keyOf = useRegisterKeys(CARD_CHARGE_PATH);
  const outcome = useRegisterOutcome();
  const canPreview = useCan("settlement:create");
  const answerLost = useRef(false);
  const form = useForm<ChargeInput, unknown, ChargeValues>({
    resolver: zodResolver(chargeSchema),
    mode: "onTouched",
    defaultValues: { kind: "", description: "", amount: null, date: todayInBrasilia(), category: null },
  });
  const values = useWatch({ control: form.control });
  const amount = typeof values.amount === "number" ? values.amount : 0;

  const onSubmit = async (valid: ChargeValues) => {
    try {
      const { entry, alreadySaved } = await register.mutateAsync({
        id: card.id,
        keyForm: card.id,
        companyId,
        answerLost: answerLost.current,
        body: {
          amount: valid.amount,
          occurred_on: valid.date,
          description: valid.kind === CARD_ENTRY_TEXTS.chargeOther ? valid.description : valid.kind,
          category_id: valid.category,
        },
      });
      outcome.saved(alreadySaved, chargeDoneText(entry.bills[0]));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      throw error;
    }
    if (!outcome.hasLeft()) onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={CHARGE_ERRORS} warnOnLeave={false} className="gap-4">
      <EarlierRecordActions
        href={cardBillsPath(card.id)}
        label={CARD_ENTRY_TEXTS.seeBills}
        onRegisterAsNew={() => {
          keyOf(card.id, companyId).renew();
          answerLost.current = false;
        }}
      />
      <RadioField
        control={form.control}
        name="kind"
        legend={CARD_ENTRY_TEXTS.chargeKind}
        options={[...CHARGE_KINDS, CARD_ENTRY_TEXTS.chargeOther].map((kind) => ({ value: kind, label: kind }))}
        className="grid grid-cols-2 gap-2"
      />
      {values.kind === CARD_ENTRY_TEXTS.chargeOther ? (
        <FormField
          control={form.control}
          name="description"
          label={CARD_ENTRY_TEXTS.description}
          render={({ field, controlProps }) => <Input {...controlProps} {...field} autoComplete="off" />}
        />
      ) : null}
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        <FormField
          control={form.control}
          name="amount"
          label={CARD_ENTRY_TEXTS.amount}
          render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} />}
        />
        <FormField
          control={form.control}
          name="date"
          label={CARD_ENTRY_TEXTS.chargeDate}
          description={CARD_ENTRY_TEXTS.chargeDateHelp}
          render={({ field, controlProps }) => <DateInput {...controlProps} {...field} />}
        />
      </div>
      <FormField
        control={form.control}
        name="category"
        label={CARD_ENTRY_TEXTS.category}
        render={({ field, controlProps }) => (
          <CategorySelect
            {...controlProps}
            ref={field.ref}
            kind="expense"
            companyId={companyId}
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      {canPreview && values.date && amount > 0 ? (
        <CardPurchasePreview
          cardId={card.id}
          available={null}
          amount={amount}
          settledOn={values.date}
          installments={1}
          companyId={companyId}
          isCharge
        />
      ) : null}
      <Footer onCancel={onCancel} submit={CARD_ENTRY_TEXTS.addCharge} pending={CARD_ENTRY_TEXTS.addingCharge} />
    </Form>
  );
}

export function CardChargeDialog({ card, companyId, open, onOpenChange, onDone, onCloseAutoFocus }: { card: CardRef } & DialogProps) {
  const register = useRegisterCharge();
  return (
    <FormDialog
      title={CARD_ENTRY_TEXTS.addCharge}
      description={card.name}
      pending={register.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <ChargeForm
        card={card}
        register={register}
        companyId={companyId}
        onSaved={() => {
          onOpenChange(false);
          onDone();
        }}
        onCancel={() => onOpenChange(false)}
      />
    </FormDialog>
  );
}

function RefundForm({
  card,
  line,
  register,
  companyId,
  onSaved,
  onCancel,
}: { card: CardRef; line: CardBillLine | null; register: ReturnType<typeof useRegisterRefund> } & FormProps) {
  const keyOf = useRegisterKeys(CARD_REFUND_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const keyForm = line ? `${card.id}:${line.entry_id}` : card.id;
  const schema = useMemo(() => refundSchema(line === null), [line]);
  const form = useForm<RefundInput, unknown, RefundValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { amount: null, date: todayInBrasilia(), category: null },
  });

  const onSubmit = async (valid: RefundValues) => {
    try {
      const { entry, alreadySaved } = await register.mutateAsync({
        id: card.id,
        keyForm,
        companyId,
        answerLost: answerLost.current,
        body: {
          amount: valid.amount,
          refunded_on: valid.date,
          ...(line ? { entry_id: line.entry_id } : { category_id: valid.category }),
        },
      });
      outcome.saved(alreadySaved, refundDoneText(entry.bills[0]));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      throw error;
    }
    if (!outcome.hasLeft()) onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={REFUND_ERRORS} warnOnLeave={false} className="gap-4">
      <EarlierRecordActions
        href={cardBillsPath(card.id)}
        label={CARD_ENTRY_TEXTS.seeBills}
        onRegisterAsNew={() => {
          keyOf(keyForm, companyId).renew();
          answerLost.current = false;
        }}
      />
      {line ? null : <p className="text-sm text-muted-foreground">{CARD_ENTRY_TEXTS.refundWithoutPurchase}</p>}
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        <FormField
          control={form.control}
          name="amount"
          label={CARD_ENTRY_TEXTS.refundAmount}
          description={line ? CARD_ENTRY_TEXTS.refundLimit : undefined}
          render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} />}
        />
        <FormField
          control={form.control}
          name="date"
          label={CARD_ENTRY_TEXTS.refundDate}
          description={CARD_ENTRY_TEXTS.refundDateHelp}
          render={({ field, controlProps }) => <DateInput {...controlProps} {...field} />}
        />
      </div>
      {line ? null : (
        <FormField
          control={form.control}
          name="category"
          label={CARD_ENTRY_TEXTS.category}
          render={({ field, controlProps }) => (
            <CategorySelect
              {...controlProps}
              ref={field.ref}
              kind="expense"
              companyId={companyId}
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
            />
          )}
        />
      )}
      <p className="text-sm">{line ? CARD_ENTRY_TEXTS.refundEffect : CARD_ENTRY_TEXTS.refundCategoryEffect}</p>
      <Footer onCancel={onCancel} submit={CARD_ENTRY_TEXTS.refund} pending={CARD_ENTRY_TEXTS.refunding} />
    </Form>
  );
}

export function CardRefundDialog({
  card,
  line,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: { card: CardRef; line: CardBillLine | null } & DialogProps) {
  const register = useRegisterRefund();
  return (
    <FormDialog
      title={CARD_ENTRY_TEXTS.refund}
      description={line ? refundOfText(line.description) : card.name}
      pending={register.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <RefundForm
        card={card}
        line={line}
        register={register}
        companyId={companyId}
        onSaved={() => {
          onOpenChange(false);
          onDone();
        }}
        onCancel={() => onOpenChange(false)}
      />
    </FormDialog>
  );
}

function CarryForm({
  bill: given,
  carry,
  companyId,
  onSaved,
  onCancel,
}: { bill: CardBill; carry: ReturnType<typeof useCarryCardBill> } & FormProps) {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(CARRY_CARD_BILL_PATH);
  const outcome = useRegisterOutcome();
  const [bill, setBill] = useState(given);
  const [conflict, setConflict] = useState<string | null>(null);
  const answerLost = useRef(false);
  const form = useForm<CarryInput, unknown, CarryValues>({
    resolver: zodResolver(carrySchema),
    mode: "onTouched",
    defaultValues: { parts: "1" },
  });

  const refresh = async () => {
    try {
      const fresh = await queryClient.fetchQuery({ ...cardBillQueryOptions(bill.id, companyId), staleTime: 0 });
      setConflict(null);
      setBill(fresh.bill);
      if (fresh.bill.open_amount > 0) return;
      notify.info(CARD_ENTRY_TEXTS.nothingToCarry);
      onCancel();
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const onSubmit = async (valid: CarryValues) => {
    setConflict(null);
    try {
      const { alreadySaved } = await carry.mutateAsync({
        id: bill.id,
        keyForm: bill.id,
        companyId,
        answerLost: answerLost.current,
        body: { parts: valid.parts, expected_open_amount: bill.open_amount },
      });
      outcome.saved(alreadySaved, carriedDoneText(bill.open_amount, valid.parts));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error)) {
        if (error.code === "conflict") setConflict(error.message);
        if (isEarlierRecordError(error.code)) void refresh();
      }
      throw error;
    }
    if (!outcome.hasLeft()) onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={CARRY_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? <RefreshAlert message={conflict} onRefresh={() => void refresh()} /> : null}
      <EarlierRecordActions
        href={cardBillPath(bill.id)}
        label={CARD_ENTRY_TEXTS.seeBill}
        onRegisterAsNew={() => {
          keyOf(bill.id, companyId).renew();
          answerLost.current = false;
        }}
      />
      <p className="text-sm tabular-nums">{toCarryText(bill.open_amount)}</p>
      <FormField
        control={form.control}
        name="parts"
        label={CARD_ENTRY_TEXTS.parts}
        description={CARD_ENTRY_TEXTS.partsHelp}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            inputMode="numeric"
            autoComplete="off"
            className="tabular-nums sm:max-w-32"
          />
        )}
      />
      <p className="text-sm text-muted-foreground">{CARD_ENTRY_TEXTS.carryEffect}</p>
      <Footer onCancel={onCancel} submit={CARD_ENTRY_TEXTS.carryAction} pending={CARD_ENTRY_TEXTS.carrying} />
    </Form>
  );
}

export function CarryCardBillDialog({ bill, companyId, open, onOpenChange, onDone, onCloseAutoFocus }: { bill: CardBill } & DialogProps) {
  const carry = useCarryCardBill();
  return (
    <FormDialog
      title={CARD_ENTRY_TEXTS.carry}
      description={billTitle(bill.card_name, bill.due_on)}
      pending={carry.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <CarryForm
        bill={bill}
        carry={carry}
        companyId={companyId}
        onSaved={() => {
          onOpenChange(false);
          onDone();
        }}
        onCancel={() => onOpenChange(false)}
      />
    </FormDialog>
  );
}

const ENTRY_CODES = [
  "conflict",
  "card_bill_has_payment",
  "card_purchase_has_refund",
  "card_removed",
  PERIOD_CLOSED,
] as const;

export type EntryMove = { line: CardBillLine; step: 1 | -1 };

export function MoveCardEntryDialog({
  moving,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: { moving: EntryMove | null } & DialogProps) {
  const move = useMoveCardEntry(companyId);
  return (
    <ConfirmDialog
      open={open && moving !== null}
      onOpenChange={onOpenChange}
      variant="default"
      title={moving ? moveTitle(moving.step) : ""}
      description={moving ? moveDescription(moving.line, moving.step) : ""}
      confirmLabel={CARD_ENTRY_TEXTS.move}
      pendingLabel={CARD_ENTRY_TEXTS.moving}
      codes={ENTRY_CODES}
      onConfirm={async () => {
        if (!moving) return;
        const { line, step } = moving;
        try {
          const entry = await move.mutateAsync({ id: line.entry_id, shift: line.shift + step });
          notify.success(movedText(entry.bills.find((bill) => bill.installment === line.installment)));
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.info(CARD_ENTRY_TEXTS.gone);
        }
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}

export type EntryToReverse = { entryId: string; kind: string; title: string };

export function ReverseCardEntryDialog({
  entry,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: { entry: EntryToReverse | null } & DialogProps) {
  const reverse = useReverseCardEntry(companyId);
  return (
    <ConfirmDialog
      open={open && entry !== null}
      onOpenChange={onOpenChange}
      title={entry ? reverseTitle(entry.title) : ""}
      description={entry ? reverseDescription(entry.kind) : ""}
      confirmLabel={CARD_ENTRY_TEXTS.reverse}
      pendingLabel={CARD_ENTRY_TEXTS.reversing}
      codes={ENTRY_CODES}
      onConfirm={async () => {
        if (!entry) return;
        try {
          await reverse.mutateAsync(entry.entryId);
          notify.success(CARD_ENTRY_TEXTS.reversed);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.info(CARD_ENTRY_TEXTS.gone);
        }
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
