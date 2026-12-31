"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { Button } from "@/components/ui/button";
import { ApiError, errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKey } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { payableFrom, useAccounts } from "../api/accounts";
import {
  RETURN_ADVANCE_PATH,
  useGiveBackContractAdvance,
  useReverseAdvanceReturn,
  type ContractAdvanceMove,
  type ContractAdvances,
} from "../api/contract-advances";
import { contractQueryOptions, type Contract } from "../api/contracts";
import { contractKeys, financeAccountKeys } from "../api/keys";
import {
  ADVANCE_KIND_TEXTS,
  ADVANCE_TEXTS,
  balanceText,
  oldestToReturn,
  returnLeavesText,
  reverseReturnDescription,
  reverseReturnTitle,
  severalToReturnText,
} from "../lib/contract-advances";
import { contractTitle, kindOfContract, otherKind } from "../lib/contracts";
import { isNotFound } from "../lib/page-errors";
import { contractPath } from "../lib/paths";
import { EXPLAINED_REVERSAL_REASON } from "../lib/reversal-reason";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import {
  returnAdvanceSchema,
  type ReturnAdvanceInput,
  type ReturnAdvanceValues,
} from "../schemas/return-advance-schema";
import { INTERCOMPANY_TEXTS } from "../shared-accounts/texts";
import { AccountSelect } from "./account-select";
import { Footer, FormDialog } from "./card-entry-dialogs";
import { EffectLine, PAYING_KINDS, RefusedByContract, isContractGone } from "./contract-advance-dialogs";
import { RefreshAlert } from "./detail-parts";

const API_ERRORS: ApiErrorOptions<ReturnAdvanceInput> = {
  codes: {
    ...REGISTER_KEY_ERRORS,
    [PERIOD_CLOSED]: "date",
    account_not_offered: "account",
    conflict: "none",
    contract_advance_unavailable: "alert",
    forbidden: "alert",
    not_found: "none",
  },
  fields: { account_id: "account", returned_on: "date" },
};

function ReturnForm({
  giveBack,
  contract,
  advances: given,
  onDone,
  onCancel,
}: {
  giveBack: ReturnType<typeof useGiveBackContractAdvance>;
  contract: Contract;
  advances: ContractAdvances;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const { renew: renewKey } = useRegisterKey(RETURN_ADVANCE_PATH, contract.id);
  const outcome = useRegisterOutcome();
  const texts = ADVANCE_KIND_TEXTS[otherKind(kindOfContract(contract.kind))];
  const answerLost = useRef(false);
  const accountTouched = useRef(false);
  const [advances, setAdvances] = useState(given);
  const [conflict, setConflict] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  const { balance } = advances;
  const oldest = oldestToReturn(advances);
  const several = oldest !== null && oldest.balance < balance;
  const schema = useMemo(() => returnAdvanceSchema(advances.balance, oldestToReturn(advances)), [advances]);
  const form = useForm<ReturnAdvanceInput, unknown, ReturnAdvanceValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { amount: oldest?.balance ?? null, date: todayInBrasilia(), account: null },
  });
  const values = useWatch({ control: form.control });
  const { rows, count } = payableFrom(useAccounts().data);
  const payers = rows.filter((account) => PAYING_KINDS.includes(account.kind));
  const onlyAccount = count === rows.length && payers.length === 1 ? payers[0].id : null;
  const account = payers.find((each) => each.id === values.account);
  const amount = typeof values.amount === "number" ? values.amount : 0;

  useEffect(() => {
    if (accountTouched.current || onlyAccount === null) return;
    accountTouched.current = true;
    if (form.getValues("account") === null) form.setValue("account", onlyAccount);
  }, [onlyAccount, form]);

  const refresh = async () => {
    try {
      const fresh = await queryClient.fetchQuery({ ...contractQueryOptions(contract.id), staleTime: 0 });
      if (fresh.advances) setAdvances(fresh.advances);
      setConflict(false);
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const onSubmit = async (valid: ReturnAdvanceValues) => {
    setConflict(false);
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await giveBack.mutateAsync({
        contractId: contract.id,
        answerLost: answerLost.current,
        account_id: valid.account,
        amount: valid.amount,
        returned_on: valid.date,
      }));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isApiError(error)) throw error;
      if (error.code === "conflict") setConflict(true);
      if (isNotFound(error)) {
        if (await isContractGone(queryClient, contract.id)) {
          setRefused(error.message);
          void queryClient.invalidateQueries({ queryKey: contractKeys.all });
        } else {
          accountTouched.current = true;
          form.setValue("account", null);
          void queryClient.invalidateQueries({ queryKey: financeAccountKeys.all });
          throw new ApiError({ status: 422, code: "account_not_offered", message: INTERCOMPANY_TEXTS.notAvailable });
        }
      }
      throw error;
    }
    outcome.saved(alreadySaved, ADVANCE_TEXTS.givenBack);
    if (!outcome.hasLeft()) onDone();
  };

  if (refused !== null) return <RefusedByContract message={refused} onClose={onCancel} />;

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? <RefreshAlert message={ADVANCE_TEXTS.balanceChanged} onRefresh={() => void refresh()} /> : null}
      <EarlierRecordActions
        href={contractPath(contract.id)}
        label={ADVANCE_TEXTS.seeContract}
        onRegisterAsNew={() => {
          renewKey();
          answerLost.current = false;
        }}
      />
      <div className="flex flex-col gap-1 text-sm tabular-nums">
        <p className="font-medium">{balanceText(balance)}</p>
        {several ? <p className="text-muted-foreground">{severalToReturnText(oldest)}</p> : null}
      </div>
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        <FormField
          control={form.control}
          name="amount"
          label={ADVANCE_TEXTS.returnAmount}
          render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} />}
        />
        <FormField
          control={form.control}
          name="date"
          label={ADVANCE_TEXTS.date}
          render={({ field, controlProps }) => <DateInput {...controlProps} {...field} />}
        />
      </div>
      <FormField
        control={form.control}
        name="account"
        label={texts.account}
        render={({ field, controlProps }) => (
          <AccountSelect
            {...controlProps}
            ref={field.ref}
            kind={PAYING_KINDS}
            value={field.value}
            onChange={(next) => {
              accountTouched.current = true;
              field.onChange(next);
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      <EffectLine
        text={
          account && oldest && amount > 0 && amount <= oldest.balance
            ? `${texts.effect} ${account.name}: ${formatMoney(amount)}. ${returnLeavesText(balance - amount)}`
            : ""
        }
      />
      <Footer onCancel={onCancel} submit={ADVANCE_TEXTS.giveBack} pending={ADVANCE_TEXTS.givingBack} />
    </Form>
  );
}

export function ReturnAdvanceDialog({
  contract,
  open,
  onOpenChange,
  onReturned,
  onCloseAutoFocus,
}: {
  contract: Contract;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onReturned: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const giveBack = useGiveBackContractAdvance();
  if (!contract.advances) return null;
  return (
    <FormDialog
      title={ADVANCE_TEXTS.giveBack}
      description={contractTitle(contract)}
      pending={giveBack.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <ReturnForm
        giveBack={giveBack}
        contract={contract}
        advances={contract.advances}
        onDone={() => {
          onReturned();
          onOpenChange(false);
        }}
        onCancel={() => onOpenChange(false)}
      />
    </FormDialog>
  );
}

export function ReverseReturnDialog({
  target,
  open,
  onOpenChange,
  onReversed,
  onRefresh,
  onCloseAutoFocus,
}: {
  target: ContractAdvanceMove | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onReversed: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const reverse = useReverseAdvanceReturn();
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? reverseReturnTitle(target) : ""}
      description={target ? reverseReturnDescription(target) : ""}
      confirmLabel={ADVANCE_TEXTS.reverseReturn}
      pendingLabel={ADVANCE_TEXTS.reversing}
      reason={EXPLAINED_REVERSAL_REASON}
      codes={["conflict", "invalid", PERIOD_CLOSED]}
      codeHints={{
        conflict: (
          <Button
            type="button"
            variant="outline"
            className="mt-2 text-foreground"
            onClick={() => {
              onOpenChange(false);
              onRefresh();
            }}
          >
            {ADVANCE_TEXTS.refresh}
          </Button>
        ),
      }}
      onConfirm={async (reason) => {
        if (!target) return;
        try {
          await reverse.mutateAsync({ id: target.id, reason });
          notify.success(ADVANCE_TEXTS.returnReversed);
        } catch (error) {
          const gone = isNotFound(error) || (isApiError(error) && error.code === "contract_advance_return_reversed");
          if (!gone) throw error;
          notify.info(ADVANCE_TEXTS.returnAlreadyReversed);
        }
        onReversed();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
