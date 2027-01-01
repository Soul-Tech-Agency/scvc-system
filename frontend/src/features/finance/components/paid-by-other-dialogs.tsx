"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useRef, useState } from "react";
import { useForm, useWatch } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { RadioField } from "@/components/shared/radio-field";
import { WarningNote } from "@/components/shared/warning-note";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import { isFirstAnswerLost, useRegisterKeys } from "@/lib/api/register-key";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useRegisterOutcome } from "@/lib/use-register-outcome";

import { financeKeys } from "../api/keys";
import {
  CARD_LABELS_PATH,
  PAID_BY_OTHER_PATH,
  useCardLabels,
  useRegisterCardLabel,
  useRegisterPaidByOther,
  useUndoPaidByOther,
} from "../api/paid-by-other";
import { titleQueryOptions, type TitleWithPaymentAccount } from "../api/titles";
import { ACCOUNTS_NO_PERMISSION, payeeLabel } from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { NOT_REIMBURSED_ORIGINS, installmentsForOther } from "../lib/paid-by-other";
import { PAID_BY_OTHER_TEXTS, undoPaymentEffect, undoPaymentTitle } from "../lib/paid-by-other-texts";
import { titleHref } from "../lib/paths";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import { paidByOtherSchema, type PaidByOtherInput, type PaidByOtherValues } from "../schemas/paid-by-other-schema";
import { shortText } from "../lib/text-limits";
import { Footer, FormDialog, SHARED_CODES, type DialogProps } from "./card-entry-dialogs";
import { InfoNotice, RefreshAlert } from "./detail-parts";
import { PickerSelect } from "./picker-select";
import { buyerNotPaidText, installmentLine } from "./settlement-dialog";

const API_ERRORS: ApiErrorOptions<PaidByOtherInput> = {
  codes: {
    ...SHARED_CODES,
    conflict: "none",
    paid_by_other_title: "alert",
    installment_settled: "alert",
    title_has_settlements: "alert",
    reimbursement_origin_excluded: "answer",
    card_label_name_in_use: "newLabel",
  },
  fields: {
    installment_number: "installment",
    paid_on: "paidOn",
    label_id: "label",
    partner_id: "person",
    name: "newLabel",
  },
};

type FormProps = {
  title: TitleWithPaymentAccount;
  companyId: string | undefined;
  register: ReturnType<typeof useRegisterPaidByOther>;
  registerLabel: ReturnType<typeof useRegisterCardLabel>;
  onSaved: () => void;
  onCancel: () => void;
};

function PaidByOtherForm({ title: given, companyId, register, registerLabel, onSaved, onCancel }: FormProps) {
  const queryClient = useQueryClient();
  const [title, setTitle] = useState(given);
  const installments = installmentsForOther(title);
  const keyOf = useRegisterKeys(PAID_BY_OTHER_PATH);
  const labelKeyOf = useRegisterKeys(CARD_LABELS_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const [conflict, setConflict] = useState(false);
  const canReadLabels = useCan("account:read");
  const canCreateLabel = useCan("account:create");
  const labels = useCardLabels({ enabled: canReadLabels && CREDIT_CARDS_OFFERED, companyId });
  const rows = labels.data?.data ?? [];
  const [today] = useState(() => todayInBrasilia());
  const schema = useMemo(() => paidByOtherSchema(today), [today]);
  const form = useForm<PaidByOtherInput, unknown, PaidByOtherValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: {
      installment: installments.length === 1 ? String(installments[0].number) : "",
      paidOn: today,
      answer: CREDIT_CARDS_OFFERED ? "" : "yes",
      label: null,
      newLabel: null,
      person: null,
    },
  });
  const values = useWatch({ control: form.control });
  const excluded = NOT_REIMBURSED_ORIGINS.includes(title.origin);

  const readAgain = () => queryClient.invalidateQueries({ queryKey: financeKeys.all });

  const refresh = async () => {
    try {
      const fresh = await queryClient.fetchQuery({ ...titleQueryOptions(title.id, companyId), staleTime: 0 });
      const owed = installmentsForOther(fresh);
      setConflict(false);
      if (owed.length === 0) {
        notify.info(PAID_BY_OTHER_TEXTS.nothingOwed);
        void readAgain();
        onCancel();
        return;
      }
      setTitle(fresh);
      if (!owed.some(({ number }) => String(number) === form.getValues("installment"))) {
        form.setValue("installment", owed.length === 1 ? String(owed[0].number) : "");
      }
      void readAgain();
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const labelOf = async (valid: PaidByOtherValues) => {
    if (valid.newLabel === null) return valid.label;
    const { label } = await registerLabel.mutateAsync({
      id: "",
      keyForm: title.id,
      companyId,
      answerLost: true,
      body: { name: valid.newLabel },
    });
    form.setValue("newLabel", null);
    form.setValue("label", label.id);
    return label.id;
  };

  const onSubmit = async (valid: PaidByOtherValues) => {
    setConflict(false);
    const reimburse = valid.answer === "yes";
    try {
      const labelId = reimburse ? null : await labelOf(valid);
      const { alreadySaved } = await register.mutateAsync({
        id: title.id,
        keyForm: title.id,
        companyId,
        answerLost: answerLost.current,
        body: {
          version: title.version,
          installment_number: Number(valid.installment),
          paid_on: valid.paidOn,
          reimburse,
          ...(reimburse ? { partner_id: valid.person } : { label_id: labelId }),
        },
      });
      outcome.saved(alreadySaved, reimburse ? PAID_BY_OTHER_TEXTS.toReimburse : PAID_BY_OTHER_TEXTS.paid);
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (isApiError(error) && error.code === "conflict") setConflict(true);
      if (isNotFound(error)) {
        form.setValue("label", null);
        void readAgain();
      }
      throw error;
    }
    if (!outcome.hasLeft()) onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {title.origin === "brokerage" && (title.contract_sales_open_amount ?? 0) > 0 ? (
        <p role="status">
          <WarningNote>{buyerNotPaidText(title.contract_sales_open_amount ?? 0)}</WarningNote>
        </p>
      ) : null}
      {conflict ? <RefreshAlert message={PAID_BY_OTHER_TEXTS.conflict} onRefresh={() => void refresh()} /> : null}
      <EarlierRecordActions
        href={titleHref(title.id, "payable")}
        label={PAID_BY_OTHER_TEXTS.seeTitle}
        onRegisterAsNew={() => {
          keyOf(title.id, companyId).renew();
          labelKeyOf(title.id, companyId).renew();
          answerLost.current = false;
        }}
      />
      {title.installments.length > 1 ? (
        <FormField
          control={form.control}
          name="installment"
          label={PAID_BY_OTHER_TEXTS.installment}
          render={({ field, controlProps }) => (
            <Select value={field.value} onValueChange={field.onChange}>
              <SelectTrigger
                {...controlProps}
                ref={field.ref}
                className="w-full max-md:h-11 max-sm:min-h-11 max-sm:text-left max-sm:whitespace-normal max-sm:data-[size=default]:h-auto max-sm:*:data-[slot=select-value]:line-clamp-none"
              >
                <SelectValue placeholder="Escolha a parcela" />
              </SelectTrigger>
              <SelectContent position="popper" align="start">
                {installments.map((installment) => (
                  <SelectItem key={installment.number} value={String(installment.number)}>
                    {installmentLine(installment)}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        />
      ) : installments[0] ? (
        <p className="text-sm tabular-nums">{installmentLine(installments[0], 1)}</p>
      ) : null}
      <FormField
        control={form.control}
        name="paidOn"
        label={PAID_BY_OTHER_TEXTS.paidOn}
        render={({ field, controlProps }) => <DateInput {...controlProps} {...field} />}
      />
      {CREDIT_CARDS_OFFERED ? (
        <RadioField
          control={form.control}
          name="answer"
          legend={PAID_BY_OTHER_TEXTS.question}
          options={[
            { value: "no", label: PAID_BY_OTHER_TEXTS.no, description: PAID_BY_OTHER_TEXTS.noEffect },
            {
              value: "yes",
              label: PAID_BY_OTHER_TEXTS.yes,
              description: excluded ? PAID_BY_OTHER_TEXTS.yesExcluded : PAID_BY_OTHER_TEXTS.yesEffect,
              disabled: excluded,
            },
          ]}
        />
      ) : (
        <p className="text-sm">{PAID_BY_OTHER_TEXTS.yesEffect}</p>
      )}
      {values.answer === "no" ? (
        <>
          <InfoNotice messages={canReadLabels ? [] : [ACCOUNTS_NO_PERMISSION]} />
          {values.newLabel === null ? (
            <FormField
              control={form.control}
              name="label"
              label={PAID_BY_OTHER_TEXTS.label}
              description={PAID_BY_OTHER_TEXTS.labelHelp}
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
                      key: "labels",
                      label: null,
                      items: rows.map((label) => ({ value: label.id, label: label.name })),
                    },
                  ]}
                  isPending={canReadLabels && labels.isPending}
                  isError={labels.isError}
                  onRetry={() => void labels.refetch()}
                  emptyText={PAID_BY_OTHER_TEXTS.noLabels}
                  placeholder={PAID_BY_OTHER_TEXTS.chooseLabel}
                  selectedName={rows.find((label) => label.id === field.value)?.name ?? null}
                  loadingName={false}
                  disabled={!canReadLabels}
                  action={
                    canCreateLabel
                      ? {
                          label: PAID_BY_OTHER_TEXTS.newLabel,
                          onChoose: () => {
                            form.clearErrors("label");
                            form.setValue("newLabel", "");
                          },
                        }
                      : null
                  }
                />
              )}
            />
          ) : (
            <div className="flex flex-col items-start gap-2 *:w-full">
              <FormField
                control={form.control}
                name="newLabel"
                label={PAID_BY_OTHER_TEXTS.newLabelName}
                description={`${PAID_BY_OTHER_TEXTS.labelHelp} ${PAID_BY_OTHER_TEXTS.labelNameHelp}`}
                render={({ field, controlProps }) => (
                  <Input {...controlProps} {...field} value={field.value ?? ""} autoComplete="off" autoFocus />
                )}
              />
              {rows.length > 0 ? (
                <Button
                  type="button"
                  variant="outline"
                  className="sm:w-auto"
                  onClick={() => {
                    form.clearErrors("newLabel");
                    form.setValue("newLabel", null);
                  }}
                >
                  {PAID_BY_OTHER_TEXTS.chooseSaved}
                </Button>
              ) : null}
            </div>
          )}
        </>
      ) : null}
      {values.answer === "yes" ? (
        <FormField
          control={form.control}
          name="person"
          label={PAID_BY_OTHER_TEXTS.who}
          render={({ field, controlProps }) => (
            <PartnerCombobox
              {...controlProps}
              ref={field.ref}
              companyId={companyId}
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
            />
          )}
        />
      ) : null}
      <Footer onCancel={onCancel} submit={PAID_BY_OTHER_TEXTS.submit} pending={PAID_BY_OTHER_TEXTS.pending} />
    </Form>
  );
}

export function PaidByOtherDialog({
  title,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: { title: TitleWithPaymentAccount } & DialogProps) {
  const register = useRegisterPaidByOther();
  const registerLabel = useRegisterCardLabel();
  return (
    <FormDialog
      title={PAID_BY_OTHER_TEXTS.action}
      description={`${payeeLabel(title)} · ${shortText(title.description)}`}
      pending={register.isPending || registerLabel.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={onCloseAutoFocus}
    >
      <PaidByOtherForm
        title={title}
        companyId={companyId}
        register={register}
        registerLabel={registerLabel}
        onSaved={() => {
          onOpenChange(false);
          onDone();
        }}
        onCancel={() => onOpenChange(false)}
      />
    </FormDialog>
  );
}

export type UndoTarget = { number: number; payment: { label: string; amount: number } | null };

export function UndoPaidByOtherDialog({
  target,
  titleId,
  companyId,
  open,
  onOpenChange,
  onDone,
  onCloseAutoFocus,
}: { target: UndoTarget | null; titleId: string } & DialogProps) {
  const undo = useUndoPaidByOther(companyId);
  const payment = target?.payment ?? null;
  return (
    <ConfirmDialog
      open={open && target !== null}
      onOpenChange={onOpenChange}
      title={payment ? undoPaymentTitle(payment.label) : `${PAID_BY_OTHER_TEXTS.undoReimbursement}?`}
      description={
        payment
          ? undoPaymentEffect(payment.amount, target?.number ?? 0)
          : PAID_BY_OTHER_TEXTS.undoReimbursementEffect
      }
      confirmLabel={payment ? PAID_BY_OTHER_TEXTS.undoPayment : PAID_BY_OTHER_TEXTS.undoReimbursement}
      pendingLabel={PAID_BY_OTHER_TEXTS.undoing}
      codes={["conflict", "reimbursement_has_payment", PERIOD_CLOSED]}
      onConfirm={async () => {
        if (!target) return;
        try {
          await undo.mutateAsync({ titleId, number: target.number });
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.info(PAID_BY_OTHER_TEXTS.gone);
          return;
        }
        notify.success(payment ? PAID_BY_OTHER_TEXTS.paymentUndone : PAID_BY_OTHER_TEXTS.reimbursementUndone);
        onDone();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
