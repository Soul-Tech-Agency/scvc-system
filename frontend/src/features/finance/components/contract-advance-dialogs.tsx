"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient, type QueryClient } from "@tanstack/react-query";
import { CircleAlert } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CLOSE_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { DialogFooter } from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, isLostAnswer, useRegisterKey } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { payableFrom, useAccounts } from "../api/accounts";
import {
  REGISTER_ADVANCE_PATH,
  useRegisterContractAdvance,
  useReverseContractAdvance,
  type ContractAdvance,
} from "../api/contract-advances";
import { contractQueryOptions, type Contract } from "../api/contracts";
import { contractKeys, financeAccountKeys } from "../api/keys";
import {
  ADVANCE_ABOVE_TEXTS,
  ADVANCE_KIND_TEXTS,
  ADVANCE_TEXTS,
  UNLINK_REASON,
  hasSacksWithoutPrice,
  reverseAdvanceDescription,
  reverseAdvanceTitle,
  unlinkAdvanceDescription,
  unlinkAdvanceTitle,
} from "../lib/contract-advances";
import { contractTitle, kindOfContract } from "../lib/contracts";
import { isNotFound } from "../lib/page-errors";
import { contractPath } from "../lib/paths";
import { EXPLAINED_REVERSAL_REASON } from "../lib/reversal-reason";
import { usePoliteText } from "../lib/use-polite-text";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import {
  contractAdvanceSchema,
  type ContractAdvanceInput,
  type ContractAdvanceValues,
} from "../schemas/contract-advance-schema";
import { INTERCOMPANY_TEXTS } from "../shared-accounts/texts";
import { AccountSelect } from "./account-select";
import { Footer, FormDialog } from "./card-entry-dialogs";
import { RefreshAlert } from "./detail-parts";
import { useOverContractConfirm } from "./over-contract-confirm";

export const PAYING_KINDS = ["bank", "cash"];

const API_ERRORS: ApiErrorOptions<ContractAdvanceInput> = {
  codes: {
    ...REGISTER_KEY_ERRORS,
    [PERIOD_CLOSED]: "date",
    account_not_offered: "account",
    advance_above_contract: "none",
    card_has_bills: "account",
    conflict: "none",
    contract_advance_unavailable: "alert",
    contract_closed: "none",
    forbidden: "alert",
    not_found: "none",
  },
  fields: { account_id: "account", paid_on: "date" },
};

export function EffectLine({ text }: { text: string }) {
  const polite = usePoliteText(text);
  return (
    <>
      {text ? <p className="text-sm tabular-nums wrap-anywhere">{text}</p> : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

export function isContractGone(queryClient: QueryClient, contractId: string): Promise<boolean> {
  return queryClient
    .fetchQuery({ ...contractQueryOptions(contractId), staleTime: 0 })
    .then(() => false)
    .catch((reason: unknown) => isNotFound(reason));
}

export function RefusedByContract({ message, onClose }: { message: string; onClose: () => void }) {
  return (
    <>
      <Alert variant="destructive" role="alert">
        <CircleAlert aria-hidden="true" />
        <AlertDescription>{message}</AlertDescription>
      </Alert>
      <DialogFooter>
        <Button type="button" variant="outline" autoFocus onClick={onClose}>
          {CLOSE_LABEL}
        </Button>
      </DialogFooter>
    </>
  );
}

function AdvanceForm({
  register,
  contract,
  onDone,
  onCancel,
}: {
  register: ReturnType<typeof useRegisterContractAdvance>;
  contract: Contract;
  onDone: () => void;
  onCancel: () => void;
}) {
  const queryClient = useQueryClient();
  const { renew: renewKey } = useRegisterKey(REGISTER_ADVANCE_PATH, contract.id);
  const outcome = useRegisterOutcome();
  const above = useOverContractConfirm(ADVANCE_ABOVE_TEXTS);
  const texts = ADVANCE_KIND_TEXTS[kindOfContract(contract.kind)];
  const answerLost = useRef(false);
  const confirmed = useRef<string | null>(null);
  const accountTouched = useRef(false);
  const [conflict, setConflict] = useState<string | null>(null);
  const [refused, setRefused] = useState<string | null>(null);
  const form = useForm<ContractAdvanceInput, unknown, ContractAdvanceValues>({
    resolver: zodResolver(contractAdvanceSchema),
    mode: "onTouched",
    defaultValues: { amount: null, date: todayInBrasilia(), account: null, notes: "" },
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

  const refresh = () => {
    setConflict(null);
    void queryClient.invalidateQueries({ queryKey: contractKeys.all });
  };

  const onSubmit = async (valid: ContractAdvanceValues) => {
    setConflict(null);
    const typed = JSON.stringify(valid);
    const send = () =>
      register.mutateAsync({
        contractId: contract.id,
        answerLost: answerLost.current,
        account_id: valid.account,
        amount: valid.amount,
        paid_on: valid.date,
        ...(valid.notes ? { notes: valid.notes } : {}),
        ...(confirmed.current === typed ? { confirm_above_contract: true } : {}),
      });
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await send().catch(async (refusal: unknown) => {
        if (!isApiError(refusal) || refusal.code !== "advance_above_contract" || outcome.hasLeft()) throw refusal;
        if (!(await above.ask(refusal.message))) throw refusal;
        confirmed.current = typed;
        return send();
      }));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isLostAnswer(error)) confirmed.current = null;
      if (!isApiError(error)) throw error;
      if (error.code === "conflict") setConflict(error.message);
      if (error.code === "contract_closed" || (isNotFound(error) && (await isContractGone(queryClient, contract.id)))) {
        setRefused(error.message);
        void queryClient.invalidateQueries({ queryKey: contractKeys.all });
      } else if (isNotFound(error)) {
        accountTouched.current = true;
        form.setValue("account", null);
        void queryClient.invalidateQueries({ queryKey: financeAccountKeys.all });
        throw new ApiError({ status: 422, code: "account_not_offered", message: INTERCOMPANY_TEXTS.notAvailable });
      }
      throw error;
    }
    outcome.saved(alreadySaved, ADVANCE_TEXTS.registered);
    if (!outcome.hasLeft()) onDone();
  };

  if (refused !== null) return <RefusedByContract message={refused} onClose={onCancel} />;

  return (
    <>
      <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
        {conflict !== null ? <RefreshAlert message={conflict} onRefresh={refresh} /> : null}
        <EarlierRecordActions
          href={contractPath(contract.id)}
          label={ADVANCE_TEXTS.seeContract}
          onRegisterAsNew={() => {
            renewKey();
            answerLost.current = false;
          }}
        />
        <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
          <FormField
            control={form.control}
            name="amount"
            label={ADVANCE_TEXTS.amount}
            note={hasSacksWithoutPrice(contract) ? ADVANCE_TEXTS.noPrice : undefined}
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
        <FormField
          control={form.control}
          name="notes"
          label={ADVANCE_TEXTS.notes}
          optional
          render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={2} />}
        />
        <EffectLine text={account && amount > 0 ? `${texts.effect} ${account.name}: ${formatMoney(amount)}` : ""} />
        <Footer onCancel={onCancel} submit={ADVANCE_TEXTS.register} pending={ADVANCE_TEXTS.registering} />
      </Form>
      {above.dialog}
    </>
  );
}

export function RegisterAdvanceDialog({
  contract,
  open,
  onOpenChange,
  onRegistered,
  onCloseAutoFocus,
}: {
  contract: Contract;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRegistered: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const register = useRegisterContractAdvance();
  return (
    <FormDialog
      title={ADVANCE_TEXTS.register}
      description={contractTitle(contract)}
      pending={register.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <AdvanceForm
        register={register}
        contract={contract}
        onDone={() => {
          onRegistered();
          onOpenChange(false);
        }}
        onCancel={() => onOpenChange(false)}
      />
    </FormDialog>
  );
}

export function ReverseAdvanceDialog({
  target,
  open,
  onOpenChange,
  onReversed,
  onRefresh,
  onCloseAutoFocus,
}: {
  target: ContractAdvance | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onReversed: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const reverse = useReverseContractAdvance();
  const linked = target?.linked ?? false;
  const titleOf = linked ? unlinkAdvanceTitle : reverseAdvanceTitle;
  const descriptionOf = linked ? unlinkAdvanceDescription : reverseAdvanceDescription;
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? titleOf(target) : ""}
      description={target ? descriptionOf(target) : ""}
      confirmLabel={linked ? ADVANCE_TEXTS.unlink : ADVANCE_TEXTS.reverseConfirm}
      pendingLabel={linked ? ADVANCE_TEXTS.unlinking : ADVANCE_TEXTS.reversing}
      reason={linked ? UNLINK_REASON : EXPLAINED_REVERSAL_REASON}
      codes={["conflict", "contract_advance_in_use", "invalid", PERIOD_CLOSED]}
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
          notify.success(linked ? ADVANCE_TEXTS.unlinked : ADVANCE_TEXTS.reversed);
        } catch (error) {
          const gone = isNotFound(error) || (isApiError(error) && error.code === "contract_advance_reversed");
          if (!gone) throw error;
          notify.info(linked ? ADVANCE_TEXTS.alreadyUnlinked : ADVANCE_TEXTS.alreadyReversed);
        }
        onReversed();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
