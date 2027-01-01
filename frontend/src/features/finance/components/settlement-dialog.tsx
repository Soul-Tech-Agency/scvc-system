"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Building2, ChevronRight, CircleAlert, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useEffectEvent, useId, useMemo, useRef, useState, type FormEvent } from "react";
import { useForm, useFormState, useWatch } from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ErrorAlert } from "@/components/shared/error-state";
import { Form } from "@/components/shared/form";
import { DISCARD_CHANGES } from "@/components/shared/form-actions";
import { FieldLabelText, FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { WarningNote } from "@/components/shared/warning-note";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { useCan } from "@/lib/account/active-company-context";
import { ApiError, isApiError } from "@/lib/api/api-error";
import {
  REGISTER_KEY_ERRORS,
  isEarlierRecordError,
  isFirstAnswerLost,
  isLostAnswer,
  useRegisterKeys,
} from "@/lib/api/register-key";
import { isReleased } from "@/lib/api/upload-release";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { useFileUpload } from "@/lib/use-file-upload";
import { useInitialFocus } from "@/lib/use-initial-focus";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { useReturnFocus } from "@/lib/use-return-focus";
import { cn } from "@/lib/utils";

import { payableFrom, useAccounts } from "../api/accounts";
import { useCards } from "../api/cards";
import { cardKeys, financeAccountKeys, titleKeys } from "../api/keys";
import {
  REGISTER_SETTLEMENT_PATH,
  refreshAfterSettlement,
  useRegisterSettlement,
  useRemoveSettlement,
  type Settlement,
} from "../api/settlements";
import { titleQueryOptions, type Installment, type PaymentLoad, type Title } from "../api/titles";
import { CARD_TEXTS, receivedOnCardText, reverseCreditText, reversePurchaseText } from "../lib/card-texts";
import { paidWithOf, useSentPayment } from "../lib/use-paid-with";
import { ADVANCE_TEXTS, advanceToDeductText } from "../lib/contract-advances";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import {
  ACCOUNTS_NO_PERMISSION,
  payeeLabel,
  TITLE_KIND_TEXTS,
  isIntercompanyOrigin,
  isTitleKind,
  type TitleKind,
} from "../lib/labels";
import { isNotFound } from "../lib/page-errors";
import { pendingReimbursementOf } from "../lib/paid-by-other";
import { toReimburseText } from "../lib/paid-by-other-texts";
import { titleHref } from "../lib/paths";
import { useCanDeductAdvance } from "../lib/use-can-deduct-advance";
import { usePoliteText } from "../lib/use-polite-text";
import { EXPLAINED_REVERSAL_REASON, REVERSAL_REASON } from "../lib/reversal-reason";
import { REDO_TEXTS, keepProofsLabel, redoNotice, redoTitle } from "../lib/settlement-redo";
import {
  cardInstallmentsOf,
  settlementFormSchema,
  settlementNet,
  type SettlementFormInput,
  type SettlementFormValues,
} from "../schemas/settlement-schema";
import { classifyAttachError } from "../documents/lib/attach-errors";
import { documentInfoOf, settlementInfoOf } from "../documents/lib/info";
import { refreshAfterDocumentChange, useLinkDocument, useTitleDocuments } from "../documents/api/hooks";
import {
  RECEIPT_TEXTS,
  ReceiptPart,
  ReceiptRetryView,
  ReceiptUploadRow,
  uploadReceipt,
  useReceiptDraft,
  receiptSignature,
  type ReceiptFailure,
} from "../documents/components/receipt-part";
import {
  MONEY_STATEMENTS,
  MoneyChoice,
  REFUND_CHOICE_TEXTS,
  REFUND_PROOF_CODES,
  useRefundConfirmation,
  useRefundProof,
  type MoneyOutcome,
} from "../documents/components/refund-proof";
import {
  OFFERED_KEY,
  useIntercompanyPayment,
  useOfferedAccounts,
  useRegisterIntercompanyPayment,
  type OfferedAccount,
} from "../shared-accounts/api/shared-accounts";
import {
  INTERCOMPANY_TEXTS,
  intercompanyCardNotice,
  intercompanyDescriptionLine,
  intercompanyDone,
  intercompanyNotice,
  intercompanyNet,
  offeredAccountName,
} from "../shared-accounts/texts";
import { intercompanySettlementOf } from "../shared-accounts/intercompany";
import { SettleBothSidesDialog } from "../shared-accounts/components/both-sides-dialogs";
import { ReverseIntercompanyDialog } from "../shared-accounts/components/reverse-intercompany-dialog";
import { BOTH_SIDES_TEXTS } from "../shared-accounts/texts";
import { PERIOD_CLOSED } from "../period-close/lib/errors";
import { REVERSE_TEXTS, expenseCardReverseDescription, expenseReverseDescription, expenseReverseTitle } from "../shared-accounts/texts";
import { shortText } from "../lib/text-limits";
import { AccountSelect } from "./account-select";
import { CardPurchasePreview } from "./card-purchase-preview";
import { CommissionPicker, markedPayments, type CommissionMarks } from "./commission-picker";
import { DeductAdvanceDialog } from "./deduct-advance-dialog";
import { InfoNotice, RefreshAlert } from "./detail-parts";
import { usePaymentLoad } from "./payment-load";

export const CREDIT_TEXTS = {
  legend: "O que fazer com o dinheiro",
  giveBack: "Devolver o dinheiro",
  keep: "Deixar como crédito do cliente",
  kept: "Baixa estornada. O valor ficou como crédito do cliente.",
} as const;

export const SETTLEMENT_TEXTS = {
  submit: "Dar baixa",
  pending: "Dando baixa…",
  installment: "Parcela",
  extras: "Juros, multa ou desconto",
  interest: "Juros e multa",
  discount: "Desconto",
  reason: "Motivo dos juros ou do desconto",
  date: "Data da baixa",
  done: "Baixa registrada.",
  conflict: "Esta conta foi alterada por outra pessoa. Atualize e tente de novo.",
  reverseConfirm: "Estornar baixa",
  reversePending: "Estornando…",
  reversed: "Baixa estornada.",
  gone: "Essa baixa não existe mais.",
  seeTitle: { payable: "Ver a conta a pagar", receivable: "Ver a conta a receber" },
  afterReverseOfUndone:
    "A operação desta conta foi desfeita: quando não houver mais baixa, a conta fica estornada, sem nada em aberto.",
  reverseOffsetConfirm: "Estornar compensação",
  offsetReversed: "Compensação estornada.",
  offsetGone: "Essa compensação não existe mais.",
};

export const DIRECTION_TEXTS: Readonly<
  Record<TitleKind, { account: string; amount: string; net: string; direction: "in" | "out" }>
> = {
  payable: { account: CARD_TEXTS.payWith, amount: "Valor pago", net: "Sai da conta", direction: "out" },
  receivable: {
    account: "Receber na conta",
    amount: "Valor recebido",
    net: "Entra na conta",
    direction: "in",
  },
};

const API_ERRORS: ApiErrorOptions<SettlementFormInput> = {
  codes: {
    settlement_exceeds_installment: "amount",
    conflict: "none",
    not_found: "none",
    forbidden: "alert",
    network: "alert",
    account_not_offered: "account",
    card_account_changed: "account",
    card_has_bills: "account",
    card_before_start: "date",
    intercompany_payable_only: "alert",
    intercompany_title_own_account: "alert",
    settlement_one_side_only: "alert",
    card_unavailable_in_other_company: "alert",
    [PERIOD_CLOSED]: "alert",
    ...REGISTER_KEY_ERRORS,
  },
  fields: {
    amount: "amount",
    settled_on: "date",
    interest: "interest",
    discount: "discount",
    adjustment_reason: "reason",
    account_id: "account",
    card_id: "account",
    installments: "cardInstallments",
    installment_number: "installment",
  },
};

export type SettlementTitle = Pick<
  Title,
  "id" | "kind" | "origin" | "origin_id" | "description" | "partner_id" | "partner_name" | "version" | "installments"
>;

export function kindOf(title: Pick<Title, "kind">): TitleKind {
  return isTitleKind(title.kind) ? title.kind : "payable";
}

export function openInstallments(title: Pick<Title, "installments">): Installment[] {
  return title.installments.filter((installment) => installment.open > 0);
}

export function installmentLine(installment: Installment, count?: number): string {
  const head = count === undefined ? `${installment.number}` : `Parcela ${installment.number} de ${count}`;
  return `${head} · vence ${formatCalendarDate(installment.due_on)} · falta ${formatMoney(installment.open)}`;
}

function stopOuterSubmit(event: FormEvent) {
  event.stopPropagation();
}

export function NetLine({
  label,
  accountName,
  net,
  suffix = "",
  invalid = false,
}: {
  label: string;
  accountName: string | null;
  net: number;
  suffix?: string;
  invalid?: boolean;
}) {
  const text = `${label}${accountName ? ` ${accountName}` : ""}: ${formatMoney(net)}${suffix}`;
  const polite = usePoliteText(text);
  const wrong = net <= 0 || invalid;
  return (
    <>
      <p className={cn("flex items-start gap-1.5 text-sm tabular-nums", wrong && "text-destructive")}>
        {wrong ? <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" /> : null}
        <span>{text}</span>
      </p>
      <p role="status" className="sr-only">
        {polite}
      </p>
    </>
  );
}

function SettlementForm({
  register,
  registerIntercompany,
  title: given,
  startOn,
  again,
  onDone,
  onCancel,
  companyId,
  canShowReceipt,
  onReceiptFailed,
  onBusy,
  onTyped,
}: {
  register: ReturnType<typeof useRegisterSettlement>;
  registerIntercompany: ReturnType<typeof useRegisterIntercompanyPayment>;
  title: SettlementTitle;
  startOn: number | null;
  again: Settlement | null;
  onDone: () => void;
  onCancel: () => void;
  companyId: string | undefined;
  canShowReceipt: boolean;
  onReceiptFailed: (failure: ReceiptFailure) => void;
  onBusy: (busy: boolean) => void;
  onTyped: (typed: boolean) => void;
}) {
  const upload = useFileUpload("finance_document", companyId);
  const keyOf = useRegisterKeys(REGISTER_SETTLEMENT_PATH);
  const outcome = useRegisterOutcome();
  const [title, setTitle] = useState(given);
  const [showReceipt] = useState(canShowReceipt);
  const receipt = useReceiptDraft(upload.companyId);
  const [sending, setSending] = useState(false);
  const queryClient = useQueryClient();
  const sentPayment = useSentPayment();
  const sentCard = sentPayment.card;
  const kind = kindOf(title);
  const allowOffered = kind === "payable" && !isIntercompanyOrigin(title.origin);
  const texts = DIRECTION_TEXTS[kind];
  const canReadAccounts = useCan("account:read");
  const accounts = useAccounts(undefined, { enabled: canReadAccounts, companyId: upload.companyId });
  const cards = useCards({ enabled: canReadAccounts, companyId: upload.companyId });
  const everyCard = cards.data?.data;
  const cardRows = (everyCard ?? []).filter((card) => kind === "payable" || card.credit === null || CREDIT_CARDS_OFFERED);
  const withCards = cardRows.length > 0;
  const open = openInstallments(title);
  const first = open.find((installment) => installment.number === startOn) ?? open[0] ?? null;
  const owedOf = useMemo(() => {
    const byNumber = new Map(title.installments.map((installment) => [installment.number, installment.open]));
    return (number: number) => byNumber.get(number) ?? null;
  }, [title.installments]);
  const canUseShared = useCan("shared_account:use");
  const mayUseOffered = allowOffered && canReadAccounts && canUseShared;
  const offeredRows = useOfferedAccounts({ enabled: mayUseOffered, companyId: upload.companyId });
  const offers = offeredRows.data;
  const [sentOffer, setSentOffer] = useState<OfferedAccount | null>(null);
  const offerOf = useCallback(
    (choice: string | null | undefined) =>
      mayUseOffered && choice
        ? ((offers ?? []).find((each) => each.account_id === choice && (CREDIT_CARDS_OFFERED || !each.credit_card)) ??
          (sentOffer?.account_id === choice ? sentOffer : undefined))
        : undefined,
    [mayUseOffered, offers, sentOffer],
  );
  const isCreditChoice = useCallback(
    (choice: string) =>
      kind === "payable" &&
      (offerOf(choice)?.credit_card === true ||
        (everyCard?.find((card) => card.id === choice) ?? (sentCard?.id === choice ? sentCard : null))?.credit != null),
    [kind, offerOf, everyCard, sentCard],
  );
  const schema = useMemo(
    () =>
      settlementFormSchema({
        owedOf,
        direction: texts.direction,
        withCards,
        isCreditCard: isCreditChoice,
        asksReason: (choice) => !offerOf(choice ?? undefined),
      }),
    [owedOf, texts.direction, withCards, isCreditChoice, offerOf],
  );
  const oldDocuments = useTitleDocuments(title.id, {
    enabled: showReceipt && again !== null && (settlementInfoOf(again).documents_count ?? 0) > 0,
  });
  const oldProofs = oldDocuments.data?.settlements.find((each) => each.settlement_id === again?.id)?.documents.filter((document) => !document.refund) ?? [];
  const [keepProofs, setKeepProofs] = useState(true);
  const keepProofsId = useId();
  const link = useLinkDocument();
  const [today] = useState(() => todayInBrasilia());
  const form = useForm<SettlementFormInput, unknown, SettlementFormValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: {
      installment: first ? String(first.number) : null,
      account: again?.card?.id ?? again?.account_id ?? null,
      amount: again?.amount ?? first?.open ?? null,
      date: again?.settled_on ?? today,
      interest: again?.interest ?? 0,
      discount: again?.discount ?? 0,
      cardInstallments: "1",
      reason: again?.adjustment_reason ?? "",
    },
  });
  const values = useWatch({ control: form.control });
  const { errors, isSubmitting, dirtyFields } = useFormState({ control: form.control });
  const [typedAmount, setTypedAmount] = useState(again !== null);
  const answerLost = useRef(false);
  const accountTouched = useRef(again !== null);
  const [conflict, setConflict] = useState(false);
  const canReadCommissions = useCan("commission:read");
  const [marks, setMarks] = useState<CommissionMarks>({});
  const [extrasOpen, setExtrasOpen] = useState(false);
  const { rows: list, count: accountCount, only } = payableFrom(accounts.data);
  const onlyAccount = !cards.isPending && cardRows.length === 0 ? only : null;
  const chosen = open.find((installment) => String(installment.number) === values.installment) ?? null;
  const reimbursement = chosen ? pendingReimbursementOf(chosen) : null;
  const amount = typeof values.amount === "number" ? values.amount : null;
  const interest = typeof values.interest === "number" ? values.interest : 0;
  const discount = typeof values.discount === "number" ? values.discount : 0;
  const net = settlementNet(amount ?? 0, interest, discount);
  const offeredChoice = offerOf(values.account);
  const offeredCard = offeredChoice?.credit_card ? offeredChoice : null;
  const offeredNoticeId = useId();
  const cardChoice =
    cardRows.find((card) => card.id === values.account) ?? (sentCard?.id === values.account ? sentCard : null);
  const credit = cardChoice?.credit ?? null;
  const cardInstallments = cardInstallmentsOf(values.cardInstallments);
  const account = list.find((each) => each.id === values.account) ?? null;
  const offeredSettled = !mayUseOffered || (!offeredRows.isPending && !offeredRows.isFetching);
  const staleAccount =
    Boolean(values.account) && accounts.data !== undefined && account === null && !cardChoice && !cards.isPending && !offeredChoice && offeredSettled;
  const showExtras =
    extrasOpen || interest > 0 || discount > 0 || Boolean(errors.interest) || Boolean(errors.discount) || Boolean(errors.reason);
  const missing = chosen && amount !== null && amount > 0 && amount < chosen.open ? chosen.open - amount : null;
  const pickInstallment = open.length > 1 && startOn === null;

  useEffect(() => {
    if (accountTouched.current || onlyAccount === null) return;
    accountTouched.current = true;
    if (form.getValues("account") === null) form.setValue("account", onlyAccount);
  }, [onlyAccount, form]);

  useInitialFocus(!canReadAccounts || (accountCount !== null && !cards.isPending), () =>
    form.setFocus(canReadAccounts && (accountCount ?? 0) + cardRows.length > 1 ? "account" : "amount"),
  );

  useEffect(() => {
    if (staleAccount) form.setValue("account", null);
  }, [staleAccount, form]);

  const brokerageId =
    canReadCommissions && title.origin === "brokerage" && !offeredChoice ? title.origin_id : null;
  const marked = brokerageId ? markedPayments(marks) : [];
  const typed = Object.keys(dirtyFields).length > 0 || receipt.file !== null || marked.length > 0;

  useEffect(() => {
    onTyped(typed);
  }, [typed, onTyped]);

  const changeMarks = (next: CommissionMarks) => {
    setMarks(next);
    setTypedAmount(true);
    const total = markedPayments(next).reduce((sum, mark) => sum + mark.amount, 0);
    if (Object.keys(next).length > 0) {
      form.setValue("amount", total || null, { shouldValidate: form.formState.isSubmitted });
    }
  };

  const changeInstallment = (next: string) => {
    form.setValue("installment", next, { shouldDirty: true, shouldValidate: form.formState.isSubmitted });
    const installment = open.find((each) => String(each.number) === next);
    if (installment && !typedAmount) form.setValue("amount", installment.open);
  };

  const readTitle = () =>
    queryClient
      .fetchQuery({ ...titleQueryOptions(title.id, upload.companyId), staleTime: 0 })
      .then(setTitle)
      .catch(() => undefined);

  const refresh = async () => {
    setConflict(false);
    await Promise.all([
      queryClient.invalidateQueries({ queryKey: titleKeys.all }),
      queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
      queryClient.invalidateQueries({ queryKey: cardKeys.all }),
      readTitle(),
    ]);
  };

  const keepOrRead = (error: ApiError) => {
    if (isFirstAnswerLost(error)) answerLost.current = true;
    if (isEarlierRecordError(error.code)) void refresh();
  };

  const placeNotFound = async (error: ApiError) => {
    const titleStillThere = await queryClient
      .fetchQuery({ ...titleQueryOptions(title.id, upload.companyId), staleTime: 0 })
      .then(() => true)
      .catch((reason: unknown) => !isNotFound(reason));
    if (titleStillThere) return;
    notify.error(error.message);
    void refresh();
    onCancel();
    throw error;
  };

  const submitIntercompany = async (valid: SettlementFormValues, offer: OfferedAccount) => {
    let alreadySaved: boolean;
    try {
      ({ alreadySaved } = await registerIntercompany.mutateAsync({
        companyId: upload.companyId,
        answerLost: answerLost.current,
        title_id: title.id,
        installment_number: valid.installment,
        account_id: valid.account,
        amount: valid.amount,
        interest: valid.interest,
        discount: valid.discount,
        settled_on: valid.date,
        ...(valid.cardInstallments === undefined ? {} : { installments: valid.cardInstallments }),
        version: title.version,
      }));
      setSentOffer(null);
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      if (isApiError(error)) {
        if (isLostAnswer(error)) setSentOffer(offer);
        if (error.code === "account_not_offered" || isNotFound(error)) setSentOffer(null);
        keepOrRead(error);
        if (error.code === "conflict") setConflict(true);
        if (error.code === "settlement_exceeds_installment") {
          void queryClient.invalidateQueries({ queryKey: titleKeys.all });
          void readTitle();
        }
        if (isNotFound(error)) await placeNotFound(error);
        if (error.code === "account_not_offered" || isNotFound(error)) {
          form.setValue("account", null);
          void queryClient.invalidateQueries({ queryKey: OFFERED_KEY });
          void queryClient.invalidateQueries({ queryKey: titleKeys.all });
          throw new ApiError({
            status: 422,
            code: "account_not_offered",
            message: INTERCOMPANY_TEXTS.notAvailable,
          });
        }
      }
      throw error;
    }
    outcome.saved(alreadySaved, intercompanyDone(offer.company_name));
    if (!outcome.hasLeft()) onDone();
  };

  const attachOldProofs = async (settlementId: string) => {
    if (!keepProofs) return;
    try {
      for (const document of oldProofs) {
        await link.mutateAsync({
          id: document.id,
          links: [{ target: "settlement", id: settlementId }],
          companyId: upload.companyId,
        });
      }
    } catch {
      notify.error(REDO_TEXTS.proofsFailed);
    }
  };

  const onSubmit = async (valid: SettlementFormValues) => {
    setConflict(false);
    if (!offeredChoice && !cardChoice && !list.some((each) => each.id === valid.account)) {
      form.setValue("account", null);
      throw new ApiError({
        status: 422,
        code: "account_not_offered",
        message: INTERCOMPANY_TEXTS.notAvailable,
      });
    }
    if (offeredChoice) {
      await submitIntercompany(valid, offeredChoice);
      return;
    }
    const withReceipt = showReceipt && receipt.file !== null;
    if (withReceipt && !receipt.validate()) return;
    let registered: Settlement;
    let alreadySaved: boolean;
    const paid = sentPayment.of(valid.account, paidWithOf(valid.account, cardChoice, valid.cardInstallments));
    try {
      ({ settlement: registered, alreadySaved } = await register.mutateAsync({
        companyId: upload.companyId,
        answerLost: answerLost.current,
        title_id: title.id,
        installment_number: valid.installment,
        ...paid,
        ...(valid.reason ? { adjustment_reason: valid.reason } : {}),
        ...(marked.length > 0 ? { commissions: marked } : {}),
        amount: valid.amount,
        interest: valid.interest,
        discount: valid.discount,
        settled_on: valid.date,
        version: title.version,
      }));
      sentPayment.forget();
    } catch (error) {
      if (outcome.refusedAfterLeaving(error)) return;
      sentPayment.refused(error, valid.account, paid, cardChoice);
      if (isApiError(error)) {
        keepOrRead(error);
        if (error.code === "conflict") setConflict(true);
        if (error.code === "settlement_exceeds_installment") {
          void queryClient.invalidateQueries({ queryKey: titleKeys.all });
          void readTitle();
        }
        if (error.code === "card_account_changed") form.setValue("account", null);
        if (error.code === "settlement_one_side_only") void queryClient.invalidateQueries({ queryKey: titleKeys.all });
        if (isNotFound(error)) {
          await placeNotFound(error);
          form.setValue("account", null);
          void queryClient.invalidateQueries({ queryKey: cardKeys.all });
          void queryClient.invalidateQueries({ queryKey: financeAccountKeys.all });
          throw new ApiError({
            status: 422,
            code: "account_not_offered",
            message: INTERCOMPANY_TEXTS.notAvailable,
          });
        }
      }
      throw error;
    }
    await attachOldProofs(registered.id);
    if (!withReceipt || alreadySaved) outcome.saved(alreadySaved, SETTLEMENT_TEXTS.done);
    if (withReceipt) {
      const snapshot = {
        file: receipt.file,
        capturedAt: receipt.capturedAt,
        sha256: receipt.sha256,
        type: receipt.type,
        values: receipt.values,
      };
      const { signal } = upload.start(snapshot.file?.size ?? 0);
      setSending(true);
      onBusy(true);
      try {
        await uploadReceipt(registered.id, snapshot, receipt.ring.keyFor(receiptSignature(snapshot, "false")), {
          signal,
          companyId: upload.companyId,
          onUpload: upload.onUpload,
        });
        await refreshAfterDocumentChange(queryClient);
      } catch (error) {
        if (outcome.hasLeft()) {
          outcome.saved(false, RECEIPT_TEXTS.withoutReceipt);
          return;
        }
        onReceiptFailed({
          companyId: upload.companyId,
          settlementId: registered.id,
          titleId: registered.title_id,
          snapshot,
          ring: receipt.ring,
          failure: classifyAttachError(error),
        });
        return;
      } finally {
        setSending(false);
        onBusy(false);
      }
      outcome.saved(false, RECEIPT_TEXTS.done);
    }
    if (!outcome.hasLeft()) onDone();
  };

  const blocked = !canReadAccounts;

  return (
    <>
      {upload.view && receipt.file ? <ReceiptUploadRow file={receipt.file} upload={upload} /> : null}
      <div hidden={upload.view !== null}>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {conflict ? <RefreshAlert message={SETTLEMENT_TEXTS.conflict} onRefresh={() => void refresh()} /> : null}
          <EarlierRecordActions
            href={titleHref(title.id, kind)}
            label={SETTLEMENT_TEXTS.seeTitle[kind]}
            onRegisterAsNew={() => {
              keyOf(title.id, upload.companyId).renew();
              sentPayment.forget();
              setSentOffer(null);
              if (
                (cardChoice && !cardRows.some((card) => card.id === cardChoice.id)) ||
                (offeredChoice && !offers?.some((each) => each.account_id === offeredChoice.account_id))
              ) {
                form.setValue("account", null);
              }
              answerLost.current = false;
            }}
          />
          <InfoNotice messages={[...(again ? [redoNotice(again)] : []), ...(blocked ? [ACCOUNTS_NO_PERMISSION] : [])]} />
          {pickInstallment ? (
            <FormField
              control={form.control}
              name="installment"
              label={SETTLEMENT_TEXTS.installment}
              render={({ field, controlProps }) => (
                <Select value={field.value ?? ""} onValueChange={changeInstallment}>
                  <SelectTrigger
                    {...controlProps}
                    ref={field.ref}
                    className="w-full max-md:h-11 max-sm:min-h-11 max-sm:text-left max-sm:whitespace-normal max-sm:data-[size=default]:h-auto max-sm:*:data-[slot=select-value]:line-clamp-none"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent position="popper" align="start">
                    {open.map((installment) => (
                      <SelectItem key={installment.number} value={String(installment.number)}>
                        {installmentLine(installment)}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              )}
            />
          ) : chosen ? (
            <p className="text-sm tabular-nums">{installmentLine(chosen, title.installments.length)}</p>
          ) : null}
          {reimbursement ? (
            <p className="text-sm font-medium wrap-anywhere">{toReimburseText(reimbursement.partner_name)}</p>
          ) : null}
          <FormField
            control={form.control}
            name="account"
            label={texts.account}
            render={({ field, controlProps }) => (
              <AccountSelect
                {...controlProps}
                aria-describedby={
                  offeredCard
                    ? [controlProps["aria-describedby"], offeredNoticeId].filter(Boolean).join(" ")
                    : controlProps["aria-describedby"]
                }
                ref={field.ref}
                offered={allowOffered}
                cards
                creditCards={CREDIT_CARDS_OFFERED}
                savedCard={
                  cardChoice ??
                  (offeredChoice
                    ? {
                        id: offeredChoice.account_id,
                        name: offeredAccountName(offeredChoice.account_name, offeredChoice.company_name),
                      }
                    : null)
                }
                companyId={upload.companyId}
                value={field.value}
                onChange={(next) => {
                  accountTouched.current = true;
                  if (next === null || !isCreditChoice(next)) form.setValue("cardInstallments", "1");
                  field.onChange(next);
                }}
                onBlur={field.onBlur}
              />
            )}
          />
          {(credit && kind === "payable") || offeredCard ? (
            <FormField
              control={form.control}
              name="cardInstallments"
              label={CARD_TEXTS.installments}
              render={({ field, controlProps }) => (
                <Input
                  {...controlProps}
                  {...field}
                  value={field.value ?? ""}
                  inputMode="numeric"
                  autoComplete="off"
                  className="tabular-nums sm:max-w-32"
                />
              )}
            />
          ) : null}
          {offeredChoice ? (
            <div className="flex flex-col gap-2">
              <Alert id={offeredNoticeId} variant="info" role="note">
                <Building2 aria-hidden="true" />
                <AlertTitle>{offeredCard ? INTERCOMPANY_TEXTS.cardNoticeTitle : INTERCOMPANY_TEXTS.noticeTitle}</AlertTitle>
                <AlertDescription>
                  {(offeredCard ? intercompanyCardNotice : intercompanyNotice)(
                    offeredChoice.account_name,
                    offeredChoice.company_name,
                    formatMoney(net),
                  )}
                </AlertDescription>
              </Alert>
              <p className="text-sm text-muted-foreground wrap-anywhere">
                {intercompanyDescriptionLine(offeredChoice.company_name, title.description)}
              </p>
            </div>
          ) : null}
          {brokerageId ? <CommissionPicker brokerageId={brokerageId} marks={marks} onChange={changeMarks} /> : null}
          <div className="grid grid-cols-1 gap-4 *:min-w-0 sm:grid-cols-2">
            <FormField
              control={form.control}
              name="amount"
              label={texts.amount}
              description={missing !== null ? `Falta ${formatMoney(missing)} nesta parcela.` : undefined}
              render={({ field, controlProps }) => (
                <MoneyInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  readOnly={marked.length > 0}
                  onChange={(next) => {
                    setTypedAmount(true);
                    field.onChange(next);
                  }}
                  onBlur={field.onBlur}
                />
              )}
            />
            <FormField
              control={form.control}
              name="date"
              label={SETTLEMENT_TEXTS.date}
              render={({ field, controlProps }) => (
                <DateInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={field.onChange}
                  onBlur={field.onBlur}
                />
              )}
            />
          </div>
          <Collapsible open={showExtras} onOpenChange={setExtrasOpen} className="flex flex-col gap-1">
            <CollapsibleTrigger asChild>
              <Button
                type="button"
                variant="ghost"
                className="group -ml-2.5 h-auto min-h-11 self-start py-2 text-left whitespace-normal md:min-h-10"
              >
                <ChevronRight
                  aria-hidden="true"
                  data-icon="inline-start"
                  className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none"
                />
                <span className="min-w-0">
                  <FieldLabelText label={SETTLEMENT_TEXTS.extras} optional />
                </span>
              </Button>
            </CollapsibleTrigger>
            <CollapsibleContent className="grid grid-cols-1 gap-4 pt-2 *:min-w-0 sm:grid-cols-2">
              <FormField
                control={form.control}
                name="interest"
                label={SETTLEMENT_TEXTS.interest}
                render={({ field, controlProps }) => (
                  <MoneyInput
                    {...controlProps}
                    aria-required={undefined}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                  />
                )}
              />
              <FormField
                control={form.control}
                name="discount"
                label={SETTLEMENT_TEXTS.discount}
                render={({ field, controlProps }) => (
                  <MoneyInput
                    {...controlProps}
                    aria-required={undefined}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                  />
                )}
              />
              {(interest > 0 || discount > 0) && !offeredChoice ? (
                <FormField
                  control={form.control}
                  name="reason"
                  label={SETTLEMENT_TEXTS.reason}
                  className="sm:col-span-2"
                  render={({ field, controlProps }) => (
                    <Input {...controlProps} {...field} value={field.value ?? ""} autoComplete="off" />
                  )}
                />
              ) : null}
            </CollapsibleContent>
          </Collapsible>
          {oldProofs.length > 0 && !offeredChoice ? (
            <div className="flex items-start gap-2">
              <Checkbox
                id={keepProofsId}
                checked={keepProofs}
                disabled={isSubmitting}
                onCheckedChange={(checked) => setKeepProofs(checked === true)}
                className="mt-1"
              />
              <Label htmlFor={keepProofsId}>{keepProofsLabel(oldProofs.length)}</Label>
            </div>
          ) : null}
          {showReceipt && !offeredChoice ? <ReceiptPart draft={receipt} disabled={isSubmitting} /> : null}
          {credit && cardChoice && kind === "receivable" ? (
            <InfoNotice messages={[receivedOnCardText(cardChoice.name)]} />
          ) : credit && cardChoice && cardInstallments !== null && values.date && net > 0 ? (
            <CardPurchasePreview
              cardId={cardChoice.id}
              available={credit.available}
              amount={net}
              settledOn={values.date}
              installments={cardInstallments}
              companyId={upload.companyId}
            />
          ) : null}
          <NetLine
            label={
              offeredCard
                ? INTERCOMPANY_TEXTS.cardPurchase
                : credit
                  ? kind === "payable"
                    ? CARD_TEXTS.purchase
                    : CARD_TEXTS.received
                  : texts.net
            }
            accountName={credit ? (cardChoice?.name ?? null) : offeredChoice ? intercompanyNet(offeredChoice.account_name, offeredChoice.company_name) : (cardChoice?.bank_account_name ?? account?.name ?? null)}
            net={net}
            suffix={offeredCard && cardInstallments !== null && cardInstallments > 1 ? `, em ${cardInstallments} parcelas` : ""}
          />
          <DialogFooter>
            <Button type="button" variant="outline" onClick={onCancel} disabled={sending}>
              {CANCEL_LABEL}
            </Button>
            <SubmitButton pendingLabel={sending ? RECEIPT_TEXTS.sending : SETTLEMENT_TEXTS.pending} disabled={blocked || receipt.preparing}>
              {SETTLEMENT_TEXTS.submit}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </div>
    </>
  );
}

export type SettlementDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: SettlementTitle | null;
  companyId?: string;
  installmentNumber?: number | null;
  again?: Settlement | null;
  onSettled?: () => void;
  onCloseAutoFocus?: (event: Event) => void;
};

export function buyerNotPaidText(cents: number): string {
  return `O comprador ainda não pagou: ${formatMoney(cents)} em aberto nas vendas do contrato. A comissão pode ser paga mesmo assim.`;
}

const LOAD_ORIGINS: readonly string[] = ["purchase", "sale", "sale_allocation", "fixation"];

export function settlementDialogTitle(title: Pick<Title, "description">): string {
  return `Dar baixa em ${shortText(title.description)}`;
}

export function SettlementDialog({
  open,
  onOpenChange,
  title,
  companyId,
  installmentNumber = null,
  again = null,
  onSettled,
  onCloseAutoFocus,
}: SettlementDialogProps) {
  const openingOther = useRef(false);
  const returnFocus = useReturnFocus((event) => {
    if (openingOther.current) {
      openingOther.current = false;
      event.preventDefault();
      return;
    }
    onCloseAutoFocus?.(event);
  });
  const canDeduct = useCanDeductAdvance();
  const [deducting, setDeducting] = useState<string | null>(null);
  const [settlingBoth, setSettlingBoth] = useState<SettlementTitle | null>(null);
  const [typed, setTyped] = useState(false);
  const [discarding, setDiscarding] = useState(false);
  const discarded = useRef(false);
  const register = useRegisterSettlement();
  const registerIntercompany = useRegisterIntercompanyPayment();
  const pending = register.isPending || registerIntercompany.isPending;
  const kind = title ? kindOf(title) : "payable";
  const [failure, setFailure] = useState<ReceiptFailure | null>(null);
  const [busy, setBusy] = useState(false);
  const sendingInParts = busy && isReleased("finance_document");
  if (failure && (!open || title?.id !== failure.titleId)) setFailure(null);
  const canAttach = useCan("settlement:create");
  const mayHaveAdvance = canDeduct && title !== null && LOAD_ORIGINS.includes(title.origin);
  const betweenCompanies = title !== null && isIntercompanyOrigin(title.origin);
  const bill = useQuery({
    ...titleQueryOptions(title?.id ?? "", companyId),
    enabled: open && (title?.origin === "brokerage" || mayHaveAdvance || betweenCompanies),
  });
  const oneSide = betweenCompanies ? bill.data?.one_side_settlement : null;
  const owedByBuyers = bill.data?.contract_sales_open_amount ?? 0;
  const advance = mayHaveAdvance ? bill.data?.contract_advance : null;
  const canShowReceipt = canAttach && title !== null && !documentInfoOf(title).documents_restricted;

  const giveUp = () => {
    setFailure(null);
    notify.success(RECEIPT_TEXTS.withoutReceipt);
    onOpenChange(false);
    onSettled?.();
  };

  const openDeduction = () => {
    if (!title) return;
    openingOther.current = true;
    setDeducting(title.id);
    onOpenChange(false);
  };

  const openBothSides = () => {
    openingOther.current = true;
    setSettlingBoth(title);
    onOpenChange(false);
  };

  const discardDialog = (
    <ConfirmDialog
      open={discarding}
      onOpenChange={setDiscarding}
      title={DISCARD_CHANGES.title}
      description={DISCARD_CHANGES.description}
      confirmLabel={DISCARD_CHANGES.confirm}
      cancelLabel={DISCARD_CHANGES.cancel}
      onConfirm={() => {
        discarded.current = true;
        if (betweenCompanies) openBothSides();
        else openDeduction();
      }}
      onCloseAutoFocus={(event) => {
        if (!discarded.current) return;
        discarded.current = false;
        event.preventDefault();
      }}
    />
  );

  const changeOpen = (next: boolean) => {
    if ((pending || busy) && !next) return;
    if (failure && !next) {
      giveUp();
      return;
    }
    onOpenChange(next);
  };

  return (
    <>
    <Dialog open={open && title !== null} onOpenChange={changeOpen}>
      <DialogContent
        className="grid-cols-[minmax(0,1fr)] sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={stopOuterSubmit}
      >
        {title && failure ? (
          <>
            <DialogHeader>
              <DialogTitle>{RECEIPT_TEXTS.registered}</DialogTitle>
              <DialogDescription className="wrap-anywhere">{settlementDialogTitle(title)}</DialogDescription>
            </DialogHeader>
            <ReceiptRetryView
              failure={failure}
              onSuccess={() => {
                setFailure(null);
                onOpenChange(false);
                onSettled?.();
              }}
              onGiveUp={giveUp}
              onBusy={setBusy}
            />
          </>
        ) : title ? (
          <>
            <DialogHeader>
              <DialogTitle className="wrap-anywhere">
                {sendingInParts ? RECEIPT_TEXTS.registered : settlementDialogTitle(title)}
              </DialogTitle>
              <DialogDescription className="wrap-anywhere">
                {sendingInParts ? settlementDialogTitle(title) : `${payeeLabel(title)} · ${TITLE_KIND_TEXTS[kind].single}`}
              </DialogDescription>
            </DialogHeader>
            {title.origin === "brokerage" && owedByBuyers > 0 ? (
              <p role="status">
                <WarningNote>{buyerNotPaidText(owedByBuyers)}</WarningNote>
              </p>
            ) : null}
            {advance && advance.available > 0 ? (
              <Alert variant="warning" role="status">
                <TriangleAlert aria-hidden="true" />
                <AlertDescription className="flex flex-col items-start gap-3">
                  <p>{advanceToDeductText(advance)}</p>
                  <Button
                    type="button"
                    variant="outline"
                    className="text-foreground"
                    disabled={pending || busy}
                    onClick={() => (typed ? setDiscarding(true) : openDeduction())}
                  >
                    {ADVANCE_TEXTS.deduct}
                  </Button>
                </AlertDescription>
                {discardDialog}
              </Alert>
            ) : null}
            {oneSide === "refused" ? (
              <Alert variant="info" role="status">
                <Building2 aria-hidden="true" />
                <AlertDescription className="flex flex-col items-start gap-3">
                  <p>{BOTH_SIDES_TEXTS.useBoth}</p>
                  <Button
                    type="button"
                    className="h-auto min-h-9 whitespace-normal max-md:min-h-11"
                    disabled={pending || busy}
                    onClick={() => (typed ? setDiscarding(true) : openBothSides())}
                  >
                    {BOTH_SIDES_TEXTS.action}
                  </Button>
                </AlertDescription>
                {discardDialog}
              </Alert>
            ) : null}
            {oneSide === "alone" ? (
              <p role="status">
                <WarningNote>{BOTH_SIDES_TEXTS.alone}</WarningNote>
              </p>
            ) : null}
            <SettlementForm
              key={`${title.id}-${installmentNumber ?? "next"}`}
              register={register}
              registerIntercompany={registerIntercompany}
              title={title}
              startOn={installmentNumber}
              again={again}
              onDone={() => {
                onOpenChange(false);
                onSettled?.();
              }}
              onCancel={() => onOpenChange(false)}
              companyId={companyId}
              canShowReceipt={canShowReceipt}
              onReceiptFailed={setFailure}
              onBusy={setBusy}
              onTyped={setTyped}
            />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
    {canDeduct ? (
      <DeductAdvanceDialog
        titleId={deducting}
        companyId={companyId}
        onClose={() => setDeducting(null)}
        onDeducted={onSettled}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    ) : null}
    {settlingBoth ? (
      <SettleBothSidesDialog
        title={settlingBoth}
        companyId={companyId}
        open
        onOpenChange={(next) => {
          if (!next) setSettlingBoth(null);
        }}
        onDone={() => onSettled?.()}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    ) : null}
    </>
  );
}

export function reverseSettlementTitle(settlement: Pick<Settlement, "settled_on" | "offset">): string {
  const what = settlement.offset ? "a compensação" : "a baixa";
  return `Estornar ${what} de ${formatCalendarDate(settlement.settled_on)}?`;
}

export function reverseOffsetDescription(settlement: Pick<Settlement, "amount">): string {
  return `A compensação é desfeita dos dois lados: a conta a receber da venda e a conta a pagar dos insumos voltam a ficar em aberto em ${formatMoney(settlement.amount)}. Nenhuma conta bancária muda. A compensação continua no registro de alterações.`;
}

function reopens(settlement: Pick<Settlement, "installment_number">): string {
  return `A parcela ${settlement.installment_number} volta a ficar em aberto.`;
}

export function reverseSettlementDescription(
  settlement: Pick<Settlement, "account_name" | "installment_number" | "card">,
  undone: boolean,
  receivable = false,
): string {
  const account = settlement.account_name ? `da conta ${settlement.account_name}` : "de uma conta removida";
  const sentence = settlement.card?.kind === "credit"
    ? (receivable ? reverseCreditText : reversePurchaseText)(settlement.card.name, settlement.installment_number)
    : `A baixa é desfeita e o lançamento dela sai ${account}. ${reopens(settlement)} A baixa continua no registro de alterações.`;
  return undone ? sentence.replace(reopens(settlement), SETTLEMENT_TEXTS.afterReverseOfUndone) : sentence;
}

export function keepAsCreditDescription(settlement: Settlement, undone: boolean): string {
  return `A baixa é desfeita, e o valor de ${formatMoney(settlement.net)} fica como crédito do cliente. O dinheiro continua na conta em que entrou. ${undone ? SETTLEMENT_TEXTS.afterReverseOfUndone : reopens(settlement)}`;
}

export function ReverseSettlementDialog({
  settlement,
  receivable = false,
  again = false,
  loads,
  companyId,
  open,
  onOpenChange: changeOpen,
  undone,
  onReversed,
  onRefresh,
  onCloseAutoFocus,
}: {
  settlement: (Settlement & { refund_proof_required?: boolean | null; can_keep_as_credit?: boolean | null }) | null;
  receivable?: boolean;
  again?: boolean;
  loads?: readonly PaymentLoad[];
  companyId?: string;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  undone: boolean;
  onReversed: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveSettlement(companyId);
  const proof = useRefundProof(settlement?.refund_proof_required ? settlement.id : null, companyId);
  const confirmation = useRefundConfirmation(proof);
  const load = usePaymentLoad(again ? undefined : loads);
  const [money, setMoney] = useState<MoneyOutcome>("given_back");
  const offersCredit = settlement?.can_keep_as_credit === true && settlement.card?.kind !== "credit" && !again;
  const asksProof = proof.field !== null;
  const keeps = offersCredit && money === "kept";
  const statement = asksProof ? MONEY_STATEMENTS[money] : undefined;
  const onOpenChange = (next: boolean) => {
    if (!next) {
      confirmation.reset();
      setMoney("given_back");
      load.reset();
    }
    changeOpen(next);
  };
  const offset = settlement?.offset != null;
  const intercompany = settlement ? intercompanySettlementOf(settlement) : null;
  const canReadPayment = useCan("settlement:read") && CREDIT_CARDS_OFFERED;
  const payment = useIntercompanyPayment(intercompany?.payment_id ?? null, { enabled: open && canReadPayment, companyId });
  const queryClient = useQueryClient();
  const gone = open && canReadPayment && !payment.isFetching && isNotFound(payment.error);
  const leave = useEffectEvent(() => {
    notify.info(REVERSE_TEXTS.expenseGone);
    confirmation.reset();
    changeOpen(false);
    onRefresh();
    void refreshAfterSettlement(queryClient);
  });
  useEffect(() => {
    if (gone) leave();
  }, [gone]);
  if (settlement && intercompany) {
    const unread = canReadPayment && !payment.data;
    const failed = unread && payment.isError && !payment.isFetching;
    const describe = payment.data?.credit_card ? expenseCardReverseDescription : expenseReverseDescription;
    return (
      <ReverseIntercompanyDialog
        side="expense"
        paymentId={intercompany.payment_id}
        companyId={companyId}
        company={intercompany.company_name}
        title={expenseReverseTitle(formatCalendarDate(settlement.settled_on))}
        description={
          failed
            ? ""
            : unread
              ? REVERSE_TEXTS.loading
              : describe(intercompany.account_name, intercompany.company_name, settlement.installment_number)
        }
        notice={failed ? <ErrorAlert message={REVERSE_TEXTS.loadError} onRetry={() => void payment.refetch()} /> : null}
        confirmDisabled={unread}
        proof={proof}
        open={open}
        onOpenChange={onOpenChange}
        onReversed={onReversed}
        onRefresh={onRefresh}
        onCloseAutoFocus={onCloseAutoFocus}
      />
    );
  }
  return (
    <ConfirmDialog
      open={open && settlement !== null}
      onOpenChange={onOpenChange}
      title={settlement ? (again ? redoTitle : reverseSettlementTitle)(settlement) : ""}
      description={
        !settlement
          ? ""
          : offersCredit
            ? <span aria-live="polite">{keeps ? keepAsCreditDescription(settlement, undone) : reverseSettlementDescription(settlement, undone, receivable)}</span>
            : offset
              ? reverseOffsetDescription(settlement)
              : `${reverseSettlementDescription(settlement, undone && !again, receivable)}${again ? ` ${REDO_TEXTS.next}` : ""}`
      }
      confirmLabel={
        again ? REDO_TEXTS.confirm : offset ? SETTLEMENT_TEXTS.reverseOffsetConfirm : SETTLEMENT_TEXTS.reverseConfirm
      }
      pendingLabel={SETTLEMENT_TEXTS.reversePending}
      codes={["conflict", "card_bill_has_payment", "card_purchase_has_refund", "installment_marked_for_reimbursement", "customer_credit_not_allowed", "customer_credit_unavailable", "correction_of_undone_operation", "invalid", PERIOD_CLOSED, ...REFUND_PROOF_CODES]}
      notice={
        <>
          {load.field}
          {offersCredit || asksProof ? (
            <MoneyChoice
              legend={offersCredit ? CREDIT_TEXTS.legend : REFUND_CHOICE_TEXTS.legend}
              options={[
                { value: "given_back", label: asksProof ? REFUND_CHOICE_TEXTS.givenBack : CREDIT_TEXTS.giveBack },
                ...(offersCredit ? [{ value: "kept" as const, label: CREDIT_TEXTS.keep }] : []),
                ...(asksProof
                  ? [
                      { value: "mistake" as const, label: REFUND_CHOICE_TEXTS.mistake },
                      { value: "wrong_data" as const, label: REFUND_CHOICE_TEXTS.wrongData },
                    ]
                  : []),
              ]}
              value={keeps || statement ? money : "given_back"}
              onChange={setMoney}
            >
              {keeps || statement ? null : proof.field}
            </MoneyChoice>
          ) : null}
        </>
      }
      confirmDisabled={load.missing || (!keeps && !statement && proof.preparing)}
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
            Atualizar
          </Button>
        ),
      }}
      reason={statement ? EXPLAINED_REVERSAL_REASON : REVERSAL_REASON}
      onConfirm={async (reason) => {
        if (!settlement) return;
        try {
          if (keeps) await remove.mutateAsync({ id: settlement.id, reason, to_correct: false, keep_as_credit: true, ...load.body });
          else if (statement) await remove.mutateAsync({ id: settlement.id, reason, to_correct: again, ...statement, ...load.body });
          else await confirmation.reverse((flag) => remove.mutateAsync({ id: settlement.id, reason, to_correct: again, ...load.body, ...flag }));
        } catch (error) {
          if (!isNotFound(error)) throw error;
          notify.info(offset ? SETTLEMENT_TEXTS.offsetGone : SETTLEMENT_TEXTS.gone);
          onRefresh();
          return;
        }
        notify.success(keeps ? CREDIT_TEXTS.kept : offset ? SETTLEMENT_TEXTS.offsetReversed : SETTLEMENT_TEXTS.reversed);
        onReversed();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
