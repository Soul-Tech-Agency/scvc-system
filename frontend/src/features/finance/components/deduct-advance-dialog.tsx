"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useId, useMemo, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { CLOSE_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { MoneyInput } from "@/components/shared/money-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { DialogFooter } from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKeys } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import {
  DEDUCT_ADVANCE_PATH,
  useDeductContractAdvance,
  type AdvanceOpenTitle,
  type BillAdvance,
} from "../api/contract-advances";
import { refreshAfterNotCharged, useReverseNotCharged } from "../api/not-charged";
import { titleQueryOptions, type TitleWithPaymentAccount } from "../api/titles";
import {
  ADVANCE_TEXTS,
  OWED_ON_BILL_TEXTS,
  UNLINK_REASON,
  billOfAdvanceText,
  deductionText,
  openBillText,
  otherDeductionsText,
  undoDeductionTitle,
  undoneInstallmentsText,
} from "../lib/contract-advances";
import { isTitleKind } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { titleHref } from "../lib/paths";
import { shortText } from "../lib/text-limits";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import {
  deductAdvanceSchema,
  type DeductAdvanceInput,
  type DeductAdvanceValues,
} from "../schemas/deduct-advance-schema";
import { FormDialog } from "./card-entry-dialogs";
import { EffectLine } from "./contract-advance-dialogs";
import { BlocksSkeleton, RefreshAlert } from "./detail-parts";
import { usePaymentLoad } from "./payment-load";

const API_ERRORS: ApiErrorOptions<DeductAdvanceInput> = {
  codes: {
    ...REGISTER_KEY_ERRORS,
    [PERIOD_CLOSED]: "alert",
    conflict: "none",
    contract_advance_bill_undone: "alert",
    contract_advance_other_bill: "alert",
    contract_advance_unavailable: "alert",
    forbidden: "alert",
    not_found: "alert",
    title_has_settlements: "alert",
    title_reversed: "alert",
  },
};

type Deduct = ReturnType<typeof useDeductContractAdvance>;

function BillDescription({ titleId, companyId }: { titleId: string; companyId: string | undefined }) {
  const { data } = useQuery(titleQueryOptions(titleId, companyId));
  return <>{data ? billOfAdvanceText(shortText(data.description), data.contract_advance) : ADVANCE_TEXTS.deductOf}</>;
}

function DeductForm({
  title,
  advance,
  companyId,
  deduct,
  onReady,
  onRefresh,
  onDone,
  onCancel,
}: {
  title: TitleWithPaymentAccount;
  advance: BillAdvance;
  companyId: string | undefined;
  deduct: Deduct;
  onReady: (focusAmount: () => void) => void;
  onRefresh: () => void;
  onDone: () => void;
  onCancel: () => void;
}) {
  const { renew } = useRegisterKeys(DEDUCT_ADVANCE_PATH)(title.id, companyId);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const [conflict, setConflict] = useState(false);
  const kind = isTitleKind(title.kind) ? title.kind : "payable";
  const open = title.open_amount;
  const schema = useMemo(() => deductAdvanceSchema(advance.balance, open), [advance.balance, open]);
  const form = useForm<DeductAdvanceInput, unknown, DeductAdvanceValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { amount: advance.available },
  });
  const typed = useWatch({ control: form.control, name: "amount" });
  const amount = typeof typed === "number" && typed > 0 && typed <= advance.available ? typed : null;

  const ready = useEffectEvent(() => onReady(() => form.setFocus("amount")));
  useEffect(() => {
    ready();
  }, []);

  const onSubmit = async (valid: DeductAdvanceValues) => {
    setConflict(false);
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await deduct.mutateAsync({
        titleId: title.id,
        openCompanyId: companyId,
        answerLost: answerLost.current,
        amount: valid.amount,
        version: title.version,
      }));
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && error.code === "conflict") setConflict(true);
      throw error;
    }
    outcome.saved(alreadySaved, ADVANCE_TEXTS.deductDone);
    if (!outcome.hasLeft()) onDone();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {conflict ? <RefreshAlert message={ADVANCE_TEXTS.deductConflict} onRefresh={onRefresh} /> : null}
      <EarlierRecordActions
        href={titleHref(title.id, kind)}
        label={ADVANCE_TEXTS.seeTitle}
        onRegisterAsNew={() => {
          renew();
          answerLost.current = false;
        }}
      />
      <LabeledValueList>
        <LabeledValue label={ADVANCE_TEXTS.deductBalance} value={<Money value={advance.balance} />} />
        <LabeledValue label={OWED_ON_BILL_TEXTS[kind].label} value={<Money value={open} />} />
      </LabeledValueList>
      {advance.tax_withheld > 0 ? <p className="text-sm text-muted-foreground">{ADVANCE_TEXTS.taxAside}</p> : null}
      <FormField
        control={form.control}
        name="amount"
        label={ADVANCE_TEXTS.deductAmount}
        render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} />}
      />
      <EffectLine text={amount === null ? "" : deductionText(advance, { amount, open, kind })} />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel}>
          {ADVANCE_TEXTS.notNow}
        </Button>
        <SubmitButton pendingLabel={ADVANCE_TEXTS.deducting}>{ADVANCE_TEXTS.deductConfirm}</SubmitButton>
      </DialogFooter>
    </Form>
  );
}

function CloseFooter({ onClose }: { onClose: () => void }) {
  return (
    <DialogFooter>
      <Button type="button" variant="outline" autoFocus onClick={onClose}>
        {CLOSE_LABEL}
      </Button>
    </DialogFooter>
  );
}

function DeductBody({
  titleId,
  companyId,
  deduct,
  onReady,
  onDone,
  onCancel,
}: {
  titleId: string;
  companyId: string | undefined;
  deduct: Deduct;
  onReady: (focusAmount: () => void) => void;
  onDone: () => void;
  onCancel: () => void;
}) {
  const bill = useQuery({ ...titleQueryOptions(titleId, companyId), staleTime: 0 });
  const [read, setRead] = useState<TitleWithPaymentAccount | null>(null);
  if (read === null && bill.isSuccess && bill.isFetchedAfterMount && !bill.isFetching) setRead(bill.data);

  if (read === null) {
    if (bill.isError && !bill.isFetching) {
      return (
        <>
          <ErrorAlert message={ADVANCE_TEXTS.deductLoadError} onRetry={() => void bill.refetch()} />
          <CloseFooter onClose={onCancel} />
        </>
      );
    }
    return (
      <>
        <BlocksSkeleton blocks={2} />
        <DialogFooter>
          <Button type="button" variant="outline" onClick={onCancel}>
            {ADVANCE_TEXTS.notNow}
          </Button>
          <Button type="button" disabled>
            {ADVANCE_TEXTS.deductConfirm}
          </Button>
        </DialogFooter>
      </>
    );
  }
  const advance = read.contract_advance;
  if (!advance || advance.available <= 0) {
    return (
      <>
        <p role="status">{ADVANCE_TEXTS.nothingToDeduct}</p>
        <CloseFooter onClose={onCancel} />
      </>
    );
  }
  return (
    <DeductForm
      title={read}
      advance={advance}
      companyId={companyId}
      deduct={deduct}
      onReady={onReady}
      onRefresh={() => {
        void bill.refetch();
        setRead(null);
      }}
      onDone={onDone}
      onCancel={onCancel}
    />
  );
}

function BillSelect({
  bills,
  value,
  disabled,
  onChange,
}: {
  bills: readonly AdvanceOpenTitle[];
  value: string;
  disabled: boolean;
  onChange: (titleId: string) => void;
}) {
  const id = useId();
  return (
    <div className="flex flex-col gap-2">
      <Label htmlFor={id}>{ADVANCE_TEXTS.billToDeduct}</Label>
      <Select value={value} onValueChange={onChange} disabled={disabled}>
        <SelectTrigger
          id={id}
          className="w-full max-md:h-11 max-sm:min-h-11 max-sm:text-left max-sm:whitespace-normal max-sm:data-[size=default]:h-auto max-sm:*:data-[slot=select-value]:line-clamp-none"
        >
          <SelectValue />
        </SelectTrigger>
        <SelectContent position="popper" align="start">
          {bills.map((bill) => (
            <SelectItem key={bill.title_id} value={bill.title_id}>
              {openBillText(bill)}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    </div>
  );
}

export function DeductAdvanceDialog({
  titleId: firstTitleId,
  companyId,
  choice,
  byItself = false,
  onClose: close,
  onDeducted,
  onCloseAutoFocus,
}: {
  titleId: string | null;
  companyId?: string;
  choice?: { description: string; bills: readonly AdvanceOpenTitle[] };
  byItself?: boolean;
  onClose: () => void;
  onDeducted?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const deduct = useDeductContractAdvance();
  const [chosen, setChosen] = useState<string | null>(null);
  const choosing = useRef(false);
  const titleRef = useRef<HTMLHeadingElement>(null);
  const titleId = firstTitleId && (chosen ?? firstTitleId);
  const choices = choice && choice.bills.length > 1 ? choice : null;
  const onClose = () => {
    choosing.current = false;
    setChosen(null);
    close();
  };
  const onReady = (focusAmount: () => void) => {
    const leftOnTheChoice = choosing.current;
    choosing.current = false;
    if (byItself) titleRef.current?.focus();
    else if (!leftOnTheChoice) focusAmount();
  };
  return (
    <FormDialog
      title={ADVANCE_TEXTS.deduct}
      description={
        choices ? choices.description : titleId ? <BillDescription titleId={titleId} companyId={companyId} /> : null
      }
      pending={deduct.isPending}
      titleRef={byItself ? titleRef : undefined}
      open={titleId !== null}
      onOpenChange={onClose}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      {titleId && choices ? (
        <BillSelect
          bills={choices.bills}
          value={titleId}
          disabled={deduct.isPending}
          onChange={(next) => {
            choosing.current = true;
            setChosen(next);
          }}
        />
      ) : null}
      {titleId ? (
        <DeductBody
          key={titleId}
          titleId={titleId}
          companyId={companyId}
          deduct={deduct}
          onReady={onReady}
          onDone={() => {
            onDeducted?.();
            onClose();
          }}
          onCancel={onClose}
        />
      ) : null}
    </FormDialog>
  );
}

export type DeductionToUndo = {
  offsetId: string;
  titleId: string;
  amount: number;
  installments: number;
  others: number;
  asksLoad?: boolean;
};

export function UndoDeductionDialog({
  target,
  companyId,
  open,
  onOpenChange,
  onUndone,
  onCloseAutoFocus,
}: {
  target: DeductionToUndo | null;
  companyId?: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onUndone: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const queryClient = useQueryClient();
  const undo = useReverseNotCharged(companyId);
  const asksLoad = target?.asksLoad === true;
  const bill = useQuery({ ...titleQueryOptions(target?.titleId ?? "", companyId), enabled: open && asksLoad });
  const load = usePaymentLoad(asksLoad ? bill.data?.payment_loads : undefined);
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={(next) => {
        if (!next) load.reset();
        onOpenChange(next);
      }}
      title={target ? undoDeductionTitle(target.amount) : ""}
      description={
        <>
          <span className="block">{ADVANCE_TEXTS.undoDeductionText}</span>
          {target && target.installments > 1 ? (
            <span className="mt-2 block">{undoneInstallmentsText(target.installments)}</span>
          ) : null}
          {target && target.others > 0 ? (
            <span className="mt-2 block">{otherDeductionsText(target.others)}</span>
          ) : null}
        </>
      }
      confirmLabel={ADVANCE_TEXTS.undoDeduction}
      pendingLabel={ADVANCE_TEXTS.undoingDeduction}
      notice={load.field}
      confirmDisabled={load.missing || (asksLoad && bill.isPending)}
      reason={UNLINK_REASON}
      codes={["conflict", "installment_marked_for_reimbursement", "invalid", PERIOD_CLOSED]}
      codeHints={{ [PERIOD_CLOSED]: ADVANCE_TEXTS.onlyOwnerReopens }}
      onConfirm={async (reason) => {
        if (!target) return;
        try {
          const { version } = await queryClient.fetchQuery({
            ...titleQueryOptions(target.titleId, companyId),
            staleTime: 0,
          });
          await undo.mutateAsync({ offsetId: target.offsetId, title_id: target.titleId, reason, version, ...load.body });
          notify.success(ADVANCE_TEXTS.deductionUndone);
        } catch (error) {
          void refreshAfterNotCharged(queryClient);
          if (!isNotFound(error)) throw error;
          notify.info(ADVANCE_TEXTS.alreadyUndone);
        }
        onUndone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
