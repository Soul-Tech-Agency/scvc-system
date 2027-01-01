"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { useForm, useFormState, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";

import {
  BROKER_DEBIT_CHANGED,
  refreshBrokerDebits,
  useConfirmBrokerDebit,
  useDeclineBrokerDebit,
  type BrokerDebit,
} from "../api/broker-debits";
import { BROKER_DEBIT_TEXTS, brokerOf } from "../lib/broker-debits";
import {
  confirmDebitSchema,
  declineDebitSchema,
  type ConfirmDebitFields,
  type DeclineDebitFields,
} from "../schemas/broker-debit-schema";
import { Footer, FormDialog } from "./card-entry-dialogs";
import { RefreshAlert } from "./detail-parts";
import { NotChargedReasonField } from "./not-charged-reason-field";

export type BrokerDebitDecision = { debit: BrokerDebit; action: "confirm" | "decline" };

type FormProps = { debit: BrokerDebit; onClose: () => void; onDecided: () => void };

const DECISION_ERRORS = { codes: { [BROKER_DEBIT_CHANGED]: "none" }, fallback: "alert" } as const;

function ChangedAlert({ message, onClose }: { message: string; onClose: () => void }) {
  const alertRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    alertRef.current?.focus();
  }, []);
  return <RefreshAlert alertRef={alertRef} message={message} onRefresh={onClose} />;
}

function useDecide(done: string, onDecided: () => void) {
  const queryClient = useQueryClient();
  const [changed, setChanged] = useState<string | null>(null);
  const decide = async (sent: Promise<unknown>) => {
    try {
      await sent;
    } catch (error) {
      if (isApiError(error) && error.code === BROKER_DEBIT_CHANGED) setChanged(error.message);
      void refreshBrokerDebits(queryClient);
      throw error;
    }
    notify.success(done);
    onDecided();
  };
  return { changed, decide };
}

function ConfirmForm({
  debit,
  confirm,
  onClose,
  onDecided,
}: FormProps & { confirm: ReturnType<typeof useConfirmBrokerDebit> }) {
  const [today] = useState(() => todayInBrasilia());
  const { changed, decide } = useDecide(BROKER_DEBIT_TEXTS.confirmed, onDecided);
  const form = useForm<ConfirmDebitFields>({
    resolver: zodResolver(confirmDebitSchema),
    mode: "onTouched",
    defaultValues: { due_on: today },
  });
  return (
    <Form
      form={form}
      onSubmit={({ due_on }) => decide(confirm.mutateAsync({ id: debit.id, version: debit.version, due_on }))}
      apiErrors={DECISION_ERRORS}
      warnOnLeave={false}
      className="gap-4"
    >
      {changed ? <ChangedAlert message={changed} onClose={onClose} /> : null}
      <FormField
        control={form.control}
        name="due_on"
        label={BROKER_DEBIT_TEXTS.due}
        render={({ field, controlProps }) => (
          <DateInput {...controlProps} {...field} min={today} className="sm:max-w-60" />
        )}
      />
      <Footer
        onCancel={onClose}
        submit={BROKER_DEBIT_TEXTS.confirmSubmit}
        pending={BROKER_DEBIT_TEXTS.confirming}
        disabled={changed !== null}
      />
    </Form>
  );
}

function DeclineForm({
  debit,
  decline,
  onClose,
  onDecided,
}: FormProps & { decline: ReturnType<typeof useDeclineBrokerDebit> }) {
  const { changed, decide } = useDecide(BROKER_DEBIT_TEXTS.declined, onDecided);
  const form = useForm<DeclineDebitFields>({
    resolver: zodResolver(declineDebitSchema),
    defaultValues: { reason: "" },
  });
  const reason = useWatch({ control: form.control, name: "reason" });
  const { touchedFields } = useFormState({ control: form.control, name: "reason" });
  return (
    <Form
      form={form}
      onSubmit={(values) => decide(decline.mutateAsync({ id: debit.id, version: debit.version, reason: values.reason }))}
      apiErrors={DECISION_ERRORS}
      warnOnLeave={false}
      className="gap-4"
    >
      {changed ? <ChangedAlert message={changed} onClose={onClose} /> : null}
      <NotChargedReasonField
        control={form.control}
        name="reason"
        label={BROKER_DEBIT_TEXTS.reason}
        helper={BROKER_DEBIT_TEXTS.reasonHelper}
        value={reason}
        touched={Boolean(touchedFields.reason)}
      />
      <Footer
        onCancel={onClose}
        submit={BROKER_DEBIT_TEXTS.decline}
        pending={BROKER_DEBIT_TEXTS.declining}
        disabled={changed !== null}
      />
    </Form>
  );
}

export function BrokerDebitDialog({
  decision: { debit, action },
  open,
  onOpenChange,
}: {
  decision: BrokerDebitDecision;
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const confirm = useConfirmBrokerDebit();
  const decline = useDeclineBrokerDebit();
  const decidedRef = useRef(false);
  const amount = formatMoney(debit.amount);
  const close = () => onOpenChange(false);
  const decided = () => {
    decidedRef.current = true;
    close();
  };
  const texts =
    action === "confirm"
      ? {
          title: BROKER_DEBIT_TEXTS.confirmTitle,
          effect: `${brokerOf(debit)} passa a dever ${amount}. Cria uma conta a receber na categoria de devolução de comissão.`,
          after: BROKER_DEBIT_TEXTS.confirmAfter,
        }
      : {
          title: BROKER_DEBIT_TEXTS.declineTitle,
          effect: `${brokerOf(debit)} fica com ${amount}.`,
          after: BROKER_DEBIT_TEXTS.declineAfter,
        };
  return (
    <FormDialog
      title={texts.title}
      description={
        <>
          {texts.effect} <span className="mt-2 block">{texts.after}</span>
        </>
      }
      pending={confirm.isPending || decline.isPending}
      open={open}
      onOpenChange={onOpenChange}
      onCloseAutoFocus={(event) => {
        if (!decidedRef.current) return;
        decidedRef.current = false;
        event.preventDefault();
        focusPageHeading();
      }}
    >
      {action === "confirm" ? (
        <ConfirmForm key={debit.id} debit={debit} confirm={confirm} onClose={close} onDecided={decided} />
      ) : (
        <DeclineForm key={debit.id} debit={debit} decline={decline} onClose={close} onDecided={decided} />
      )}
    </FormDialog>
  );
}
