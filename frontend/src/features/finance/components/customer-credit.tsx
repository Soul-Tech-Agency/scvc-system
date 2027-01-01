"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Info } from "lucide-react";
import { useMemo, useState } from "react";
import { useForm } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { ChoiceOption } from "@/components/shared/radio-field";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { RadioGroup } from "@/components/ui/radio-group";
import { useCan } from "@/lib/account/active-company-context";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";

import {
  useReturnCredit,
  useUndoCreditMove,
  useUseCredit,
  type CustomerCredit,
  type CustomerCreditMove,
} from "../api/customer-credits";
import type { TitleWithPaymentAccount } from "../api/titles";
import { useTitleDocuments } from "../documents/api/hooks";
import {
  REFUND_PROOF_CODES,
  REFUND_PROOF_TEXTS,
  useRefundConfirmation,
  useRefundProof,
} from "../documents/components/refund-proof";
import {
  CUSTOMER_CREDIT_TEXTS as TEXTS,
  creditName,
  creditTotalText,
  moveText,
  proofSentText,
  returnDescription,
  spendDescription,
  undoMoveDescription,
  undoMoveTexts,
} from "../lib/customer-credit-texts";
import { titleHref } from "../lib/paths";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import { shortText } from "../lib/text-limits";
import {
  returnCreditSchema,
  spendCreditSchema,
  type ReturnCreditInput,
  type ReturnCreditValues,
  type SpendCreditInput,
  type SpendCreditValues,
} from "../schemas/customer-credit-schema";
import { AccountSelect } from "./account-select";
import { Footer, FormDialog, SHARED_CODES } from "./card-entry-dialogs";
import { usePaymentLoad } from "./payment-load";

const ALERT_CODES = {
  ...SHARED_CODES,
  conflict: "alert",
  customer_credit_unavailable: "alert",
  customer_credit_exceeded: "amount",
} as const;

const USE_ERRORS: ApiErrorOptions<SpendCreditInput> = {
  codes: {
    ...ALERT_CODES,
    customer_credit_other_partner: "alert",
    customer_credit_bill_undone: "alert",
    settlement_exceeds_installment: "amount",
  },
};

const RETURN_ERRORS: ApiErrorOptions<ReturnCreditInput> = {
  codes: {
    ...ALERT_CODES,
    card_has_bills: "account",
    ...Object.fromEntries(REFUND_PROOF_CODES.map((code) => [code, "alert"] as const)),
  },
  fields: { returned_on: "date", account_id: "account" },
};

const OTHER_PROOF = "other";
const PROOF_TEXTS = { ...REFUND_PROOF_TEXTS, notReversed: TEXTS.notReturned, duplicate: TEXTS.duplicate };

type FormProps = { credit: CustomerCredit; companyId: string | undefined; onDone: () => void };

function UseCreditForm({
  credit,
  title,
  open,
  spend,
  onDone,
}: Omit<FormProps, "companyId"> & {
  title: TitleWithPaymentAccount;
  open: number;
  spend: ReturnType<typeof useUseCredit>;
}) {
  const schema = useMemo(() => spendCreditSchema(credit.balance, open), [credit.balance, open]);
  const form = useForm<SpendCreditInput, unknown, SpendCreditValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { amount: Math.min(credit.balance, open) },
  });
  const onSubmit = async ({ amount }: SpendCreditValues) => {
    await spend.mutateAsync({ title_id: title.id, version: title.version, amount });
    notify.success(TEXTS.used);
    onDone();
  };
  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={USE_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="amount"
        label={TEXTS.amount}
        render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} />}
      />
      <Footer onCancel={onDone} submit={TEXTS.useSubmit} pending={TEXTS.using} />
    </Form>
  );
}

function useAttachedProofs(credit: CustomerCredit) {
  const { data } = useTitleDocuments(credit.title_id);
  const undone = new Set(credit.moves.filter((move) => move.undone).flatMap((move) => move.document_ids));
  return (data?.settlements ?? [])
    .filter((block) => block.settlement_id === credit.settlement_id)
    .flatMap((block) => block.documents)
    .filter((document) => document.refund && !document.links.some((link) => link.proves_refund))
    .map((document) => ({
      value: document.id,
      label: document.original_name ?? document.file_name,
      description: `${proofSentText(document.current_version.uploaded_at)}${undone.has(document.id) ? ` ${TEXTS.undoneProof}` : ""}`,
    }));
}

function ReturnCreditForm({
  credit,
  companyId,
  giveBack,
  onDone,
}: FormProps & { giveBack: ReturnType<typeof useReturnCredit> }) {
  const proof = useRefundProof(credit.settlement_id, companyId, PROOF_TEXTS);
  const attached = useAttachedProofs(credit).filter((option) => option.value !== proof.sent);
  const [choice, setChoice] = useState(OTHER_PROOF);
  const chosen = choice === OTHER_PROOF ? null : choice;
  const confirmation = useRefundConfirmation(chosen ? undefined : proof);
  const schema = useMemo(() => returnCreditSchema(credit.balance), [credit.balance]);
  const form = useForm<ReturnCreditInput, unknown, ReturnCreditValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { amount: credit.balance, date: todayInBrasilia(), account: null },
  });
  const onSubmit = async ({ amount, date, account }: ReturnCreditValues) => {
    await confirmation.reverse((flag) =>
      giveBack.mutateAsync({
        account_id: account,
        amount,
        returned_on: date,
        refund_document_id: chosen ?? proof.sentId() ?? "",
        ...flag,
      }),
    );
    notify.success(TEXTS.returnedDone);
    onDone();
  };
  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={RETURN_ERRORS} warnOnLeave={false} className="gap-4">
      <FormField
        control={form.control}
        name="account"
        label={TEXTS.account}
        render={({ field, controlProps }) => (
          <AccountSelect
            {...controlProps}
            ref={field.ref}
            kind={["bank", "cash"]}
            companyId={companyId}
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
        <FormField
          control={form.control}
          name="amount"
          label={TEXTS.amount}
          render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} />}
        />
        <FormField
          control={form.control}
          name="date"
          label={TEXTS.date}
          render={({ field, controlProps }) => <DateInput {...controlProps} {...field} />}
        />
      </div>
      {attached.length > 0 ? (
        <RadioGroup
          aria-label={TEXTS.proofs}
          value={choice}
          onValueChange={(value) => {
            confirmation.reset();
            setChoice(value);
          }}
          className="gap-2"
        >
          {[...attached, { value: OTHER_PROOF, label: TEXTS.otherProof }].map((option) => (
            <ChoiceOption key={option.value} option={option} />
          ))}
        </RadioGroup>
      ) : null}
      {chosen ? null : proof.field}
      <Footer onCancel={onDone} submit={TEXTS.returnSubmit} pending={TEXTS.returning} />
    </Form>
  );
}

function CreditActions({
  credit,
  title,
  companyId,
}: {
  credit: CustomerCredit;
  title: TitleWithPaymentAccount;
  companyId: string | undefined;
}) {
  const [dialog, setDialog] = useState<"use" | "return" | null>(null);
  const spend = useUseCredit(credit.id, companyId);
  const giveBack = useReturnCredit(credit.id, companyId);
  const open = title.installments.reduce((sum, installment) => sum + installment.open, 0);
  const close = () => setDialog(null);
  return (
    <>
      {credit.can_use || credit.can_return ? (
        <div className="flex flex-wrap gap-2 pt-1">
          {credit.can_use ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="max-md:min-h-11"
              aria-label={`${TEXTS.use} o ${creditName(credit)}`}
              onClick={() => setDialog("use")}
            >
              {TEXTS.use}
            </Button>
          ) : null}
          {credit.can_return ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              className="max-md:min-h-11"
              aria-label={`${TEXTS.giveBack} o ${creditName(credit)}`}
              onClick={() => setDialog("return")}
            >
              {TEXTS.giveBack}
            </Button>
          ) : null}
        </div>
      ) : null}
      <FormDialog
        title={TEXTS.useTitle}
        description={spendDescription(credit.balance, open)}
        pending={spend.isPending}
        open={dialog === "use"}
        onOpenChange={close}
      >
        <UseCreditForm credit={credit} title={title} open={open} spend={spend} onDone={close} />
      </FormDialog>
      <FormDialog
        title={TEXTS.returnTitle}
        description={returnDescription(credit.balance)}
        pending={giveBack.isPending}
        open={dialog === "return"}
        onOpenChange={close}
      >
        <ReturnCreditForm credit={credit} companyId={companyId} giveBack={giveBack} onDone={close} />
      </FormDialog>
    </>
  );
}

function CreditMove({
  move,
  onUndo,
}: {
  move: CustomerCreditMove;
  onUndo: (() => void) | null;
}) {
  const { undone } = move;
  const texts = undoMoveTexts(move);
  return (
    <li className="wrap-anywhere whitespace-pre-line">
      {moveText(move)}
      {move.title_id ? (
        <>
          {" na conta a receber "}
          <TextLink href={titleHref(move.title_id, "receivable")}>{shortText(move.title_description ?? "Ver a conta")}</TextLink>
        </>
      ) : null}
      {move.created_by_name ? ` por ${move.created_by_name}` : null}
      {undone
        ? `. ${texts.mark} em ${formatCalendarDate(todayInBrasilia(new Date(undone.at)))}${undone.by_name ? ` por ${undone.by_name}` : ""}.${undone.reason ? ` Motivo: ${undone.reason}` : ""}`
        : null}
      {!undone && onUndo ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="ml-2 max-md:min-h-11"
          aria-label={`${texts.submit} ${moveText(move)}`}
          onClick={onUndo}
        >
          {texts.submit}
        </Button>
      ) : null}
    </li>
  );
}

export function CustomerCreditNotice({
  title,
  companyId,
}: {
  title: TitleWithPaymentAccount;
  companyId: string | undefined;
}) {
  const canUndo = useCan("settlement:delete");
  const undo = useUndoCreditMove(companyId);
  const [undoing, setUndoing] = useState<{ creditId: string; move: CustomerCreditMove } | null>(null);
  const [undoOpen, setUndoOpen] = useState(false);
  const load = usePaymentLoad(undoing?.move.title_id === title.id ? title.payment_loads : undefined);
  const undoTexts = undoMoveTexts(undoing?.move);
  const credits = title.customer_credits ?? [];
  if (credits.length === 0) return null;
  const total = credits.reduce((sum, credit) => sum + credit.balance, 0);
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1">
        <p>{total > 0 ? creditTotalText(total) : TEXTS.nothingLeft}</p>
        <ul className="flex flex-col gap-3">
          {credits.map((credit) => (
            <li key={credit.id} className="wrap-anywhere whitespace-pre-line">
              {`${formatMoney(credit.amount)}, recebido em ${formatCalendarDate(credit.settled_on)}, da conta a receber `}
              <TextLink href={titleHref(credit.title_id, "receivable")}>{shortText(credit.title_description)}</TextLink>
              {`. ${credit.created_by_name ? `Deixado como crédito por ${credit.created_by_name}. ` : ""}${credit.reason ? `Motivo: ${credit.reason}` : ""}`}
              {credit.balance !== credit.amount ? <p>{`Resta ${formatMoney(credit.balance)}.`}</p> : null}
              {credit.moves.length > 0 ? (
                <ul className="flex list-disc flex-col gap-1 pl-5">
                  {credit.moves.map((move) => (
                    <CreditMove
                      key={move.id}
                      move={move}
                      onUndo={
                        canUndo
                          ? () => {
                              setUndoing({ creditId: credit.id, move });
                              setUndoOpen(true);
                            }
                          : null
                      }
                    />
                  ))}
                </ul>
              ) : null}
              <CreditActions credit={credit} title={title} companyId={companyId} />
            </li>
          ))}
        </ul>
        <ConfirmDialog
          open={undoOpen}
          onOpenChange={(open) => {
            if (!open) load.reset();
            setUndoOpen(open);
          }}
          title={undoTexts.title}
          description={undoing ? undoMoveDescription(undoing.move) : ""}
          confirmLabel={undoTexts.submit}
          pendingLabel={undoTexts.pending}
          notice={load.field}
          confirmDisabled={load.missing}
          reason={TEXTS.undoReason}
          codes={["conflict", "invalid", "not_found", "customer_credit_move_undone", PERIOD_CLOSED]}
          onConfirm={async (reason) => {
            if (!undoing) return;
            await undo.mutateAsync({ creditId: undoing.creditId, moveId: undoing.move.id, reason, ...load.body });
            notify.success(undoTexts.done);
          }}
        />
      </AlertDescription>
    </Alert>
  );
}
