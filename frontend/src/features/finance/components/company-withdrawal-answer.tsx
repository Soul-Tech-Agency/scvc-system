"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";
import { useForm, useWatch } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { RadioField } from "@/components/shared/radio-field";
import { ApiError, isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";

import { useUpdateCompanyWithdrawal, type CompanyWithdrawal } from "../api/company-withdrawals";
import { companyWithdrawalKeys } from "../api/keys";
import { COMPANY_WITHDRAWAL_TEXTS, PURPOSE_OPTIONS, companyWithdrawalText } from "../lib/company-withdrawals";
import { isNotFound } from "../lib/page-errors";
import {
  companyWithdrawalAnswerSchema,
  type CompanyWithdrawalAnswer,
  type CompanyWithdrawalAnswerInput,
} from "../schemas/company-withdrawal-schema";
import { Footer, FormDialog } from "./card-entry-dialogs";
import { RefreshAlert } from "./detail-parts";
import { NotChargedReasonField } from "./not-charged-reason-field";

const OUTDATED_CODES = {
  conflict: "none",
  company_withdrawal_ended: "none",
  sale_not_pending: "none",
  title_has_settlements: "none",
} as const;

const API_ERRORS: ApiErrorOptions<CompanyWithdrawalAnswerInput> = {
  fields: { recipient_id: "recipient" },
  codes: OUTDATED_CODES,
  fallback: "alert",
};

export function CompanyWithdrawalAnswerForm({
  initial,
  send,
  onDone,
  onRefresh,
  footer,
}: {
  initial?: Pick<CompanyWithdrawal, "purpose" | "reason" | "recipient_id">;
  send: (answer: CompanyWithdrawalAnswer) => Promise<unknown>;
  onDone: () => void;
  onRefresh: () => void;
  footer: ReactNode;
}) {
  const [outdated, setOutdated] = useState<string | null>(null);
  const form = useForm<CompanyWithdrawalAnswerInput, unknown, CompanyWithdrawalAnswer>({
    resolver: zodResolver(companyWithdrawalAnswerSchema),
    mode: "onTouched",
    defaultValues: {
      purpose: initial?.purpose ?? "",
      reason: initial?.reason ?? "",
      recipient: initial?.recipient_id ?? null,
    },
  });
  const reason = useWatch({ control: form.control, name: "reason" });

  const onSubmit = async (answer: CompanyWithdrawalAnswer) => {
    setOutdated(null);
    try {
      await send(answer);
    } catch (error) {
      if (isApiError(error) && error.code in OUTDATED_CODES) setOutdated(error.message);
      if (!isNotFound(error)) throw error;
      if (answer.recipient_id === null) {
        onRefresh();
        return;
      }
      form.setValue("recipient", null);
      throw new ApiError({
        status: 422,
        code: "invalid",
        field: "recipient_id",
        message: COMPANY_WITHDRAWAL_TEXTS.recipientGone,
      });
    }
    onDone();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {outdated ? <RefreshAlert message={outdated} onRefresh={onRefresh} /> : null}
      <RadioField
        control={form.control}
        name="purpose"
        legend={COMPANY_WITHDRAWAL_TEXTS.purpose}
        options={PURPOSE_OPTIONS}
        className="grid grid-cols-2 gap-2"
      />
      <NotChargedReasonField
        control={form.control}
        name="reason"
        label={COMPANY_WITHDRAWAL_TEXTS.reason}
        helper=""
        value={reason}
        touched={false}
      />
      <FormField
        control={form.control}
        name="recipient"
        label={COMPANY_WITHDRAWAL_TEXTS.recipient}
        optional
        render={({ field, controlProps }) => (
          <PartnerCombobox
            {...controlProps}
            ref={field.ref}
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
            clearLabel={COMPANY_WITHDRAWAL_TEXTS.clearRecipient}
            createInNewTab
          />
        )}
      />
      {footer}
    </Form>
  );
}

export function CompanyWithdrawalAnswerDialog({
  withdrawal,
  open,
  onOpenChange,
}: {
  withdrawal: CompanyWithdrawal | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const queryClient = useQueryClient();
  const update = useUpdateCompanyWithdrawal();
  const close = () => onOpenChange(false);
  return (
    <FormDialog
      title={withdrawal?.status === "answered" ? COMPANY_WITHDRAWAL_TEXTS.correct : COMPANY_WITHDRAWAL_TEXTS.answer}
      description={withdrawal ? `${companyWithdrawalText(withdrawal)}.` : ""}
      pending={update.isPending}
      open={open && withdrawal !== null}
      onOpenChange={onOpenChange}
    >
      {withdrawal ? (
        <CompanyWithdrawalAnswerForm
          initial={withdrawal}
          send={(answer) => update.mutateAsync({ id: withdrawal.id, version: withdrawal.version, ...answer })}
          onDone={() => {
            notify.success(COMPANY_WITHDRAWAL_TEXTS.saved);
            close();
          }}
          onRefresh={() => {
            void queryClient.invalidateQueries({ queryKey: companyWithdrawalKeys.all });
            close();
          }}
          footer={
            <Footer onCancel={close} submit={COMPANY_WITHDRAWAL_TEXTS.save} pending={COMPANY_WITHDRAWAL_TEXTS.saving} />
          }
        />
      ) : null}
    </FormDialog>
  );
}
