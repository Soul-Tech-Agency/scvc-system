"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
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

import { useAccounts } from "../api/accounts";
import {
  PAY_CARD_BILL_PATH,
  cardBillQueryOptions,
  usePayCardBill,
  useUndoCardBillPayment,
  type CardBill,
  type CardBillPayment,
} from "../api/card-bills";
import { useCard } from "../api/cards";
import {
  CARD_BILL_TEXTS,
  billTitle,
  leftOpenText,
  openOfBillText,
  undoPaymentLabel,
  undoPaymentText,
} from "../lib/card-bill-texts";
import { ACCOUNTS_NO_PERMISSION } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { cardBillPath } from "../lib/paths";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import {
  cardBillPaymentSchema,
  type CardBillPaymentInput,
  type CardBillPaymentValues,
} from "../schemas/card-bill-schema";
import { AccountSelect } from "./account-select";
import { CategorySelect } from "./category-select";
import { InfoNotice, RefreshAlert } from "./detail-parts";
import { NetLine } from "./settlement-dialog";

const PAYING_KINDS = ["bank", "cash"] as const;

const API_ERRORS: ApiErrorOptions<CardBillPaymentInput> = {
  codes: {
    conflict: "none",
    card_bill_overpaid: "amount",
    card_before_start: "date",
    category_kind_mismatch: "interest_category",
    not_found: "alert",
    forbidden: "alert",
    network: "alert",
    [PERIOD_CLOSED]: "alert",
    ...REGISTER_KEY_ERRORS,
  },
  fields: {
    account_id: "account",
    amount: "amount",
    paid_on: "date",
    interest: "interest",
    interest_category_id: "interest_category",
  },
};

function PaymentForm({
  bill: given,
  companyId,
  pay,
  onDone,
  onCancel,
}: {
  bill: CardBill;
  companyId: string | undefined;
  pay: ReturnType<typeof usePayCardBill>;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(PAY_CARD_BILL_PATH);
  const outcome = useRegisterOutcome();
  const canReadAccounts = useCan("account:read");
  const [bill, setBill] = useState(given);
  const [conflict, setConflict] = useState<string | null>(null);
  const answerLost = useRef(false);
  const accountTouched = useRef(false);
  const accounts = useAccounts(undefined, { enabled: canReadAccounts, companyId });
  const card = useCard(bill.card_id, { enabled: canReadAccounts, companyId });
  const suggested = card.data?.bank_account_id ?? null;
  const schema = useMemo(() => cardBillPaymentSchema(bill.open_amount), [bill.open_amount]);
  const form = useForm<CardBillPaymentInput, unknown, CardBillPaymentValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: {
      account: null,
      amount: bill.open_amount,
      date: todayInBrasilia(),
      interest: 0,
      interest_category: null,
    },
  });
  const values = useWatch({ control: form.control });
  const amount = typeof values.amount === "number" ? values.amount : 0;
  const interest = typeof values.interest === "number" ? values.interest : 0;
  const left = amount > 0 && amount < bill.open_amount ? bill.open_amount - amount : null;
  const account = accounts.data?.data.find((each) => each.id === values.account);

  useEffect(() => {
    if (accountTouched.current || suggested === null) return;
    accountTouched.current = true;
    form.setValue("account", suggested);
  }, [suggested, form]);

  const refresh = async () => {
    try {
      const fresh = await queryClient.fetchQuery({ ...cardBillQueryOptions(bill.id, companyId), staleTime: 0 });
      setConflict(null);
      setBill(fresh.bill);
      if (fresh.bill.open_amount === 0) {
        notify.info(CARD_BILL_TEXTS.alreadyPaid);
        onCancel();
        return;
      }
      form.setValue("amount", fresh.bill.open_amount);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const onSubmit = async (valid: CardBillPaymentValues) => {
    setConflict(null);
    try {
      const { alreadySaved } = await pay.mutateAsync({
        billId: bill.id,
        companyId,
        answerLost: answerLost.current,
        body: {
          account_id: valid.account,
          amount: valid.amount,
          expected_open_amount: bill.open_amount,
          paid_on: valid.date,
          ...(valid.interest > 0
            ? { interest: valid.interest, interest_category_id: valid.interest_category }
            : {}),
        },
      });
      outcome.saved(alreadySaved, CARD_BILL_TEXTS.paidDone);
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error)) {
        if (error.code === "conflict") setConflict(error.message);
        if (isEarlierRecordError(error.code)) void refresh();
      }
      throw error;
    }
    if (!outcome.hasLeft()) onDone();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? <RefreshAlert message={conflict} onRefresh={() => void refresh()} /> : null}
      <EarlierRecordActions
        href={cardBillPath(bill.id)}
        label={CARD_BILL_TEXTS.seeBill}
        onRegisterAsNew={() => {
          keyOf(bill.id, companyId).renew();
          answerLost.current = false;
        }}
      />
      <InfoNotice messages={canReadAccounts ? [] : [ACCOUNTS_NO_PERMISSION]} />
      <p className="text-sm tabular-nums">{openOfBillText(bill.open_amount)}</p>
      <FormField
        control={form.control}
        name="account"
        label={CARD_BILL_TEXTS.payingAccount}
        render={({ field, controlProps }) => (
          <AccountSelect
            {...controlProps}
            ref={field.ref}
            kind={PAYING_KINDS}
            companyId={companyId}
            value={field.value}
            onChange={(next) => {
              accountTouched.current = true;
              field.onChange(next);
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        <FormField
          control={form.control}
          name="amount"
          label={CARD_BILL_TEXTS.payingAmount}
          description={left === null ? undefined : leftOpenText(left)}
          render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} />}
        />
        <FormField
          control={form.control}
          name="date"
          label={CARD_BILL_TEXTS.payingDate}
          render={({ field, controlProps }) => <DateInput {...controlProps} {...field} />}
        />
      </div>
      <FormField
        control={form.control}
        name="interest"
        label={CARD_BILL_TEXTS.interest}
        optional
        description={CARD_BILL_TEXTS.interestHelp}
        render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} className="sm:max-w-56" />}
      />
      {interest > 0 ? (
        <FormField
          control={form.control}
          name="interest_category"
          label={CARD_BILL_TEXTS.interestCategory}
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
      ) : null}
      <NetLine
        label={account ? CARD_BILL_TEXTS.leaves : CARD_BILL_TEXTS.leavesAccount}
        accountName={account?.name ?? null}
        net={amount + interest}
      />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel={CARD_BILL_TEXTS.paying} disabled={!canReadAccounts}>
          {CARD_BILL_TEXTS.pay}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function CardBillPaymentDialog({
  bill,
  companyId,
  open,
  onOpenChange,
  onPaid,
  onCloseAutoFocus,
}: {
  bill: CardBill;
  companyId: string | undefined;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onPaid: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const pay = usePayCardBill();
  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pay.isPending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="grid-cols-[minmax(0,1fr)] sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{CARD_BILL_TEXTS.pay}</DialogTitle>
          <DialogDescription className="wrap-anywhere">{billTitle(bill.card_name, bill.due_on)}</DialogDescription>
        </DialogHeader>
        <PaymentForm
          bill={bill}
          companyId={companyId}
          pay={pay}
          onDone={() => {
            onOpenChange(false);
            onPaid();
          }}
          onCancel={() => onOpenChange(false)}
        />
      </DialogContent>
    </Dialog>
  );
}

export function UndoCardBillPaymentDialog({
  payment,
  companyId,
  open,
  onOpenChange,
  onUndone,
  onCloseAutoFocus,
}: {
  payment: CardBillPayment | null;
  companyId: string | undefined;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onUndone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const undo = useUndoCardBillPayment(companyId);
  return (
    <ConfirmDialog
      open={open && payment !== null}
      onOpenChange={onOpenChange}
      title={payment ? `${undoPaymentLabel(payment.paid_on)}?` : ""}
      description={payment ? undoPaymentText(payment) : ""}
      confirmLabel={CARD_BILL_TEXTS.undo}
      pendingLabel={CARD_BILL_TEXTS.undoing}
      codes={["conflict", "card_removed", "card_credit_in_closed_bill", PERIOD_CLOSED]}
      onConfirm={async () => {
        if (!payment) return;
        try {
          await undo.mutateAsync(payment.id);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.info(CARD_BILL_TEXTS.undoGone);
          onUndone();
          return;
        }
        notify.success(CARD_BILL_TEXTS.undone);
        onUndone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
