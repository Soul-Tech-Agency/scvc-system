"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useRef, useState } from "react";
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
import { isApiError } from "@/lib/api/api-error";
import { REGISTER_KEY_ERRORS, isFirstAnswerLost, useRegisterKeys } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { DEDUCT_ADVANCE_PATH, useDeductContractAdvance, type BillAdvance } from "../api/contract-advances";
import { refreshAfterNotCharged, useReverseNotCharged } from "../api/not-charged";
import { titleQueryOptions, type TitleWithPaymentAccount } from "../api/titles";
import {
  ADVANCE_TEXTS,
  OWED_ON_BILL_TEXTS,
  UNLINK_REASON,
  billOfAdvanceText,
  deductionText,
  undoDeductionTitle,
} from "../lib/contract-advances";
import { isTitleKind } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { titleHref } from "../lib/paths";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import {
  deductAdvanceSchema,
  type DeductAdvanceInput,
  type DeductAdvanceValues,
} from "../schemas/deduct-advance-schema";
import { FormDialog } from "./card-entry-dialogs";
import { EffectLine } from "./contract-advance-dialogs";
import { BlocksSkeleton, RefreshAlert } from "./detail-parts";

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
  return <>{data ? billOfAdvanceText(data.description, data.contract_advance) : ADVANCE_TEXTS.deductOf}</>;
}

function DeductForm({
  title,
  advance,
  companyId,
  deduct,
  onRefresh,
  onDone,
  onCancel,
}: {
  title: TitleWithPaymentAccount;
  advance: BillAdvance;
  companyId: string | undefined;
  deduct: Deduct;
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

  useEffect(() => {
    form.setFocus("amount");
  }, [form]);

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
  onDone,
  onCancel,
}: {
  titleId: string;
  companyId: string | undefined;
  deduct: Deduct;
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
      onRefresh={() => {
        void bill.refetch();
        setRead(null);
      }}
      onDone={onDone}
      onCancel={onCancel}
    />
  );
}

export function DeductAdvanceDialog({
  titleId,
  companyId,
  onClose,
  onDeducted,
  onCloseAutoFocus,
}: {
  titleId: string | null;
  companyId?: string;
  onClose: () => void;
  onDeducted?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const deduct = useDeductContractAdvance();
  return (
    <FormDialog
      title={ADVANCE_TEXTS.deduct}
      description={titleId ? <BillDescription titleId={titleId} companyId={companyId} /> : null}
      pending={deduct.isPending}
      open={titleId !== null}
      onOpenChange={onClose}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      {titleId ? (
        <DeductBody
          key={titleId}
          titleId={titleId}
          companyId={companyId}
          deduct={deduct}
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

export type DeductionToUndo = { offsetId: string; titleId: string; amount: number };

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
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={target ? undoDeductionTitle(target.amount) : ""}
      description={ADVANCE_TEXTS.undoDeductionText}
      confirmLabel={ADVANCE_TEXTS.undoDeduction}
      pendingLabel={ADVANCE_TEXTS.undoingDeduction}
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
          await undo.mutateAsync({ offsetId: target.offsetId, title_id: target.titleId, reason, version });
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
