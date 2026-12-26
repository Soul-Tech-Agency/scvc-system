"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useMemo, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { TextLink } from "@/components/shared/text-link";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { isEarlierRecordError, isFirstAnswerLost, useRegisterKeys } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { FormDialog, Footer, SHARED_CODES, type DialogProps } from "../../components/card-entry-dialogs";
import { InfoNotice } from "../../components/detail-parts";
import { isNotFound } from "../../lib/page-errors";
import { PERIOD_CLOSED } from "../../period-close/lib/errors";
import {
  INTERCOMPANY_REFUND_PATH,
  leftToRefund,
  useIntercompanyPayment,
  useRegisterIntercompanyRefund,
  useRemoveIntercompanyRefund,
  type IntercompanyPayment,
} from "../api/shared-accounts";
import {
  intercompanyRefundSchema,
  type IntercompanyRefundInput,
  type IntercompanyRefundValues,
} from "../schemas/intercompany-refund-schema";
import { refundTitleHref, type RefundRef } from "../intercompany";
import {
  REFUND_TEXTS,
  otherOwnerRefundHint,
  owedByRefundText,
  refundEffectText,
  refundLimitText,
  refundOfPaymentText,
  refundReverseDescription,
  refundReverseTitle,
} from "../texts";

const REFUND_ERRORS: ApiErrorOptions<IntercompanyRefundInput> = {
  codes: {
    ...SHARED_CODES,
    not_found: "none",
    conflict: "alert",
    [PERIOD_CLOSED]: "date",
    card_before_start: "date",
    card_refund_over_purchase: "amount",
    card_bill_has_payment: "alert",
    card_unavailable_in_other_company: "alert",
    account_not_offered: "alert",
    intercompany_refund_card_only: "alert",
    intercompany_payment_side_purged: "alert",
  },
  fields: { amount: "amount", refunded_on: "date" },
};

type Side = "expense" | "account";

function RefundForm({
  payment: given,
  current,
  register,
  companyId,
  onSaved,
  onGone,
  onCancel,
  onReread,
}: {
  payment: IntercompanyPayment;
  current: IntercompanyPayment;
  register: ReturnType<typeof useRegisterIntercompanyRefund>;
  companyId: string | undefined;
  onSaved: () => void;
  onGone: () => void;
  onCancel: () => void;
  onReread: () => void;
}) {
  const keyOf = useRegisterKeys(INTERCOMPANY_REFUND_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const effectId = useId();
  const [readAgain, setReadAgain] = useState(false);
  const payment = readAgain ? current : given;
  const expense = payment.side === "expense";
  const left = leftToRefund(payment);
  const schema = useMemo(() => intercompanyRefundSchema(left, payment.settled_on), [left, payment.settled_on]);
  const form = useForm<IntercompanyRefundInput, unknown, IntercompanyRefundValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { amount: null, date: todayInBrasilia() },
  });

  const readLimit = () => {
    setReadAgain(true);
    onReread();
  };

  const onSubmit = async (valid: IntercompanyRefundValues) => {
    try {
      const { refund, alreadySaved } = await register.mutateAsync({
        id: payment.id,
        keyForm: payment.id,
        companyId,
        answerLost: answerLost.current,
        body: { amount: valid.amount, refunded_on: valid.date },
      });
      const owed = refund.owed_amount > 0 ? ` ${owedByRefundText(expense, payment.other_company_name, refund.owed_amount)}` : "";
      outcome.saved(alreadySaved, `${REFUND_TEXTS.done}${owed}`);
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isNotFound(error)) {
        notify.info(REFUND_TEXTS.gone);
        onGone();
        return;
      }
      if (isApiError(error)) {
        if (isEarlierRecordError(error.code) || error.code === "card_refund_over_purchase" || error.code === "conflict") {
          readLimit();
        }
        if (error.code === "account_not_offered") {
          throw new ApiError({
            status: error.status,
            code: error.code,
            message: `${error.message} ${otherOwnerRefundHint(payment.other_company_name)}`,
          });
        }
      }
      throw error;
    }
    if (!outcome.hasLeft()) onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={REFUND_ERRORS} warnOnLeave={false} className="gap-4">
      <EarlierRecordActions
        onRegisterAsNew={() => {
          keyOf(payment.id, companyId).renew();
          answerLost.current = false;
          readLimit();
        }}
      />
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        <FormField
          control={form.control}
          name="amount"
          label={REFUND_TEXTS.amount}
          note={refundLimitText(left)}
          render={({ field, controlProps }) => (
            <MoneyInput
              {...controlProps}
              {...field}
              autoFocus
              aria-describedby={[controlProps["aria-describedby"], effectId].filter(Boolean).join(" ")}
            />
          )}
        />
        <FormField
          control={form.control}
          name="date"
          label={REFUND_TEXTS.date}
          render={({ field, controlProps }) => <DateInput {...controlProps} {...field} />}
        />
      </div>
      <div id={effectId}>
        <InfoNotice messages={[refundEffectText(expense, payment.other_company_name)]} />
      </div>
      <Footer onCancel={onCancel} submit={REFUND_TEXTS.register} pending={REFUND_TEXTS.registering} />
    </Form>
  );
}

type RefundDialogProps = {
  side: Side;
  paymentId: string | null;
  description: string;
  account: string;
  company: string;
} & DialogProps;

function RefundLoader({
  paymentId,
  companyId,
  register,
  onClose,
  onDone,
}: {
  paymentId: string;
  companyId: string | undefined;
  register: ReturnType<typeof useRegisterIntercompanyRefund>;
  onClose: () => void;
  onDone: () => void;
}) {
  const query = useIntercompanyPayment(paymentId, { companyId });
  const [given, setGiven] = useState<IntercompanyPayment | null>(null);
  if (given === null && query.data && query.isSuccess && !query.isFetching) setGiven(query.data);
  const finish = () => {
    onClose();
    onDone();
  };
  if (given === null) {
    if (query.isError && !query.isFetching) {
      return <ErrorAlert message={REFUND_TEXTS.paymentError} onRetry={() => void query.refetch()} />;
    }
    return (
      <div role="status" aria-label={REFUND_TEXTS.loading} className="flex flex-col gap-4">
        <Skeleton className="h-10" />
        <Skeleton className="h-10" />
      </div>
    );
  }
  if (leftToRefund(given) <= 0) return <InfoNotice messages={[REFUND_TEXTS.nothingLeft]} />;
  return (
    <RefundForm
      payment={given}
      current={query.data ?? given}
      register={register}
      companyId={companyId}
      onSaved={finish}
      onGone={finish}
      onCancel={onClose}
      onReread={() => void query.refetch()}
    />
  );
}

export function IntercompanyRefundDialog({
  side,
  paymentId,
  description,
  account,
  company,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: RefundDialogProps) {
  const register = useRegisterIntercompanyRefund();
  return (
    <FormDialog
      title={REFUND_TEXTS.register}
      description={refundOfPaymentText(side === "expense", description, account, company)}
      pending={register.isPending}
      open={open && paymentId !== null}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      {paymentId ? (
        <RefundLoader
          paymentId={paymentId}
          companyId={companyId}
          register={register}
          onClose={() => onOpenChange(false)}
          onDone={onDone}
        />
      ) : null}
    </FormDialog>
  );
}

export function ReverseIntercompanyRefundDialog({
  side,
  refund,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: { side: Side; refund: RefundRef | null } & DialogProps) {
  const remove = useRemoveIntercompanyRefund(companyId);
  const canSeeTitles = useCan("title:read");
  const canRead = useCan("settlement:read");
  const payment = useIntercompanyPayment(refund?.paymentId ?? null, { enabled: open && canRead, companyId });
  const expense = side === "expense";
  const owed = payment.data?.refunds.find((each) => each.id === refund?.id)?.owed_amount;
  return (
    <ConfirmDialog
      open={open && refund !== null}
      onOpenChange={onOpenChange}
      title={refund ? refundReverseTitle(formatCalendarDate(refund.date)) : ""}
      description={
        refund ? refundReverseDescription(expense, formatMoney(refund.amount), refund.company, owed !== 0) : ""
      }
      confirmLabel={REFUND_TEXTS.reverse}
      pendingLabel={REFUND_TEXTS.reversing}
      codes={[
        "forbidden",
        "conflict",
        "intercompany_title_has_settlements",
        PERIOD_CLOSED,
        ...(expense
          ? ["account_not_offered", "card_unavailable_in_other_company"]
          : ["card_bill_has_payment", "card_removed"]),
      ]}
      codeHints={{
        intercompany_title_has_settlements:
          canSeeTitles && refund ? (
            <TextLink href={refundTitleHref(refund.id, expense)}>
              {expense ? REFUND_TEXTS.seeReceivable : REFUND_TEXTS.seePayable}
            </TextLink>
          ) : null,
        account_not_offered: refund ? otherOwnerRefundHint(refund.company) : null,
      }}
      blockingCodes={{ intercompany_payment_side_purged: null }}
      onConfirm={async () => {
        if (!refund) return;
        try {
          await remove.mutateAsync(refund.id);
          notify.success(REFUND_TEXTS.reversed);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.info(REFUND_TEXTS.gone);
        }
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
