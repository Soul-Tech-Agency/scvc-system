"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useMemo, useRef, useState } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { Skeleton } from "@/components/ui/skeleton";
import { isApiError } from "@/lib/api/api-error";
import { isEarlierRecordError, isFirstAnswerLost, useRegisterKeys } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import type { Settlement } from "../../api/settlements";
import type { TitleDetail } from "../../api/titles";
import { ACCOUNT_EMPTY_TEXT, ACCOUNT_PLACEHOLDER, AccountSelect } from "../../components/account-select";
import { FormDialog, Footer, SHARED_CODES, type DialogProps } from "../../components/card-entry-dialogs";
import { InfoNotice } from "../../components/detail-parts";
import { PickerSelect } from "../../components/picker-select";
import { isNotFound } from "../../lib/page-errors";
import { REVERSAL_REASON } from "../../lib/reversal-reason";
import { PERIOD_CLOSED } from "../../period-close/lib/errors";
import {
  BOTH_SIDES_PATH,
  useBothSidesTerms,
  useReverseBothSides,
  useSettleBothSides,
  type BothSidesTerms,
} from "../api/both-sides";
import { bothSidesSchema, type BothSidesInput, type BothSidesValues } from "../schemas/both-sides-schema";
import { shortText } from "../../lib/text-limits";
import {
  BOTH_SIDES_TEXTS as TEXTS,
  bothSidesNotice,
  bothSidesReverseDescription,
  bothSidesReverseTitle,
  openHereText,
  otherAccountLabel,
  ownAccountLabel,
} from "../texts";

const SETTLE_ERRORS: ApiErrorOptions<BothSidesInput> = {
  codes: {
    ...SHARED_CODES,
    conflict: "alert",
    settlement_exceeds_installment: "amount",
    intercompany_sides_differ: "alert",
    intercompany_payment_side_purged: "alert",
    intercompany_settlement_titles: "alert",
  },
  fields: { amount: "amount", settled_on: "date", account_id: "account", other_account_id: "otherAccount" },
};

type TitleRef = Pick<TitleDetail, "id" | "kind" | "description">;

function SettleForm({
  title,
  terms: given,
  current,
  register,
  companyId,
  onSaved,
  onCancel,
  onReread,
}: {
  title: TitleRef;
  terms: BothSidesTerms;
  current: BothSidesTerms;
  register: ReturnType<typeof useSettleBothSides>;
  companyId: string | undefined;
  onSaved: () => void;
  onCancel: () => void;
  onReread: () => void;
}) {
  const keyOf = useRegisterKeys(BOTH_SIDES_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const [readAgain, setReadAgain] = useState(false);
  const terms = readAgain ? current : given;
  const payable = title.kind === "payable";
  const schema = useMemo(() => bothSidesSchema(terms.open_amount), [terms.open_amount]);
  const form = useForm<BothSidesInput, unknown, BothSidesValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { amount: given.open_amount, date: todayInBrasilia(), account: null, otherAccount: null },
  });

  const reread = () => {
    setReadAgain(true);
    onReread();
  };

  const onSubmit = async (valid: BothSidesValues) => {
    try {
      const { alreadySaved } = await register.mutateAsync({
        id: title.id,
        keyForm: title.id,
        companyId,
        answerLost: answerLost.current,
        body: {
          title_id: title.id,
          version: terms.version,
          account_id: valid.account,
          other_account_id: valid.otherAccount,
          amount: valid.amount,
          settled_on: valid.date,
        },
      });
      outcome.saved(alreadySaved, TEXTS.done);
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (
        isApiError(error) &&
        (isEarlierRecordError(error.code) ||
          ["conflict", "not_found", "settlement_exceeds_installment", "intercompany_sides_differ"].includes(error.code))
      ) {
        reread();
      }
      throw error;
    }
    if (!outcome.hasLeft()) onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={SETTLE_ERRORS} warnOnLeave={false} className="gap-4">
      <EarlierRecordActions
        onRegisterAsNew={() => {
          keyOf(title.id, companyId).renew();
          answerLost.current = false;
          reread();
        }}
      />
      <InfoNotice messages={[bothSidesNotice(payable, terms.other_company_name)]} />
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        <FormField
          control={form.control}
          name="amount"
          label={TEXTS.amount}
          note={openHereText(terms.open_amount)}
          render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} autoFocus />}
        />
        <FormField
          control={form.control}
          name="date"
          label={TEXTS.date}
          render={({ field, controlProps }) => <DateInput {...controlProps} {...field} />}
        />
      </div>
      <FormField
        control={form.control}
        name="account"
        label={ownAccountLabel(payable)}
        render={({ field, controlProps }) => (
          <AccountSelect
            {...controlProps}
            ref={field.ref}
            companyId={companyId}
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      <FormField
        control={form.control}
        name="otherAccount"
        label={otherAccountLabel(payable, terms.other_company_name)}
        render={({ field, controlProps }) => (
          <PickerSelect
            {...controlProps}
            ref={field.ref}
            variant="field"
            value={field.value}
            onSelect={field.onChange}
            onBlur={field.onBlur}
            groups={[
              {
                key: "accounts",
                label: null,
                items: terms.other_accounts.map((account) => ({ value: account.id, label: account.name })),
              },
            ]}
            isPending={false}
            isError={false}
            onRetry={onReread}
            emptyText={ACCOUNT_EMPTY_TEXT}
            placeholder={ACCOUNT_PLACEHOLDER}
            selectedName={terms.other_accounts.find((account) => account.id === field.value)?.name ?? null}
            loadingName={false}
          />
        )}
      />
      <Footer onCancel={onCancel} submit={TEXTS.submit} pending={TEXTS.pending} />
    </Form>
  );
}

function SettleLoader({
  title,
  companyId,
  register,
  onClose,
  onDone,
}: {
  title: TitleRef;
  companyId: string | undefined;
  register: ReturnType<typeof useSettleBothSides>;
  onClose: () => void;
  onDone: () => void;
}) {
  const query = useBothSidesTerms(title.id, companyId);
  const [given, setGiven] = useState<BothSidesTerms | null>(null);
  if (given === null && query.isSuccess && !query.isFetching) setGiven(query.data);
  if (given === null) {
    if (query.isError && !query.isFetching) {
      return <ErrorAlert message={TEXTS.loadError} onRetry={() => void query.refetch()} />;
    }
    return (
      <div role="status" aria-label={TEXTS.loading} className="flex flex-col gap-4">
        <Skeleton className="h-10" />
        <Skeleton className="h-10" />
        <Skeleton className="h-10" />
      </div>
    );
  }
  if (given.differs) return <InfoNotice messages={[TEXTS.differs]} />;
  if (given.open_amount <= 0) return <InfoNotice messages={[TEXTS.nothingOpen]} />;
  return (
    <SettleForm
      title={title}
      terms={given}
      current={query.data ?? given}
      register={register}
      companyId={companyId}
      onSaved={() => {
        onDone();
        onClose();
      }}
      onCancel={onClose}
      onReread={() => void query.refetch()}
    />
  );
}

export function SettleBothSidesDialog({
  title,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: { title: TitleRef } & DialogProps) {
  const register = useSettleBothSides();
  return (
    <FormDialog
      title={TEXTS.action}
      description={shortText(title.description)}
      pending={register.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <SettleLoader
        title={title}
        companyId={companyId}
        register={register}
        onClose={() => onOpenChange(false)}
        onDone={onDone}
      />
    </FormDialog>
  );
}

export function ReverseBothSidesDialog({
  settlement,
  version,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: { settlement: Settlement | null; version: number } & DialogProps) {
  const reverse = useReverseBothSides(companyId);
  const pair = settlement?.both_sides ?? null;
  return (
    <ConfirmDialog
      open={open && pair !== null}
      onOpenChange={onOpenChange}
      title={settlement ? bothSidesReverseTitle(formatCalendarDate(settlement.settled_on)) : ""}
      description={settlement && pair ? bothSidesReverseDescription(settlement.amount, pair.company_name) : ""}
      confirmLabel={TEXTS.reverseConfirm}
      pendingLabel={TEXTS.reversePending}
      codes={[
        "forbidden",
        "conflict",
        "installment_marked_for_reimbursement",
        "intercompany_settlement_side_purged",
        PERIOD_CLOSED,
      ]}
      reason={REVERSAL_REASON}
      onConfirm={async (reason) => {
        if (!pair) return;
        try {
          await reverse.mutateAsync({ id: pair.id, reason, version });
          notify.success(TEXTS.reversed);
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.info(TEXTS.gone);
        }
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
